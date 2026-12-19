use crate::model::{
    AppSettings, McpRuntimeKind, McpServerEntry, McpSourceKind, McpTransport, McpUpdateAction,
    McpUpdateKind, McpUpdateStatus, Scope, SkillSourceRecord, SkillUpdateKind, SkillUpdateStatus,
    StoreMcpItem, StoreSkillItem, WorkspaceSnapshot, WorkspaceUpdateReport,
};
use crate::registry::http::{
    build_http_client, github_get_json, resolve_subprocess_proxy, url_encode_component,
};
use crate::registry::{curated_skills, fetch_official_mcp_latest};
use crate::store::AppPaths;
use crate::updater::provenance::{
    detect_local_git_skill, infer_mcp_source, load_sources, mcp_source_key, save_sources,
    skill_source_key,
};
use chrono::{Duration, Utc};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

/// 判断启动时是否满足自动静默检查条件（启用开关 + 超过冷却时间）
pub fn should_run_auto_check(paths: &AppPaths, settings: &AppSettings) -> bool {
    if !settings.auto_check_updates {
        return false;
    }
    let Ok(reg) = load_sources(paths) else {
        return true;
    };
    let Some(last) = reg.last_auto_check_at else {
        return true;
    };
    let cooldown = Duration::hours(settings.update_check_cooldown_hours.max(1) as i64);
    Utc::now() - last >= cooldown
}

#[derive(Debug, Deserialize)]
struct GithubCommitEntry {
    sha: String,
    #[serde(default)]
    commit: Option<GithubCommitBody>,
}

#[derive(Debug, Deserialize)]
struct GithubCommitBody {
    #[serde(default)]
    message: String,
}

#[derive(Debug, Deserialize)]
struct NpmLatestResp {
    version: String,
}

#[derive(Debug, Deserialize)]
struct PypiResp {
    info: PypiInfo,
}

#[derive(Debug, Deserialize)]
struct PypiInfo {
    version: String,
}

#[derive(Debug, Clone)]
enum RemoteGitCheckResult {
    Commit {
        sha: String,
        message: Option<String>,
    },
    Failed(String),
}

async fn check_github_subpath_latest_commit(
    client: &reqwest::Client,
    settings: &AppSettings,
    owner: &str,
    repo: &str,
    branch: Option<&str>,
    subpath: Option<&str>,
) -> RemoteGitCheckResult {
    let mut url = format!("https://api.github.com/repos/{owner}/{repo}/commits?per_page=1");
    if let Some(br) = branch.filter(|s| !s.trim().is_empty()) {
        url.push_str("&sha=");
        url.push_str(&url_encode_component(br));
    }
    if let Some(sp) = subpath
        .map(|s| s.trim_matches('/'))
        .filter(|s| !s.is_empty() && *s != ".")
    {
        url.push_str("&path=");
        url.push_str(&url_encode_component(sp));
    }
    match github_get_json::<Vec<GithubCommitEntry>>(client, settings, &url).await {
        Ok(list) => {
            if let Some(first) = list.into_iter().next() {
                let msg = first
                    .commit
                    .map(|c| c.message.lines().next().unwrap_or("").trim().to_string())
                    .filter(|s| !s.is_empty());
                RemoteGitCheckResult::Commit {
                    sha: first.sha,
                    message: msg,
                }
            } else {
                RemoteGitCheckResult::Failed("远端仓库未返回匹配路径的提交记录".to_string())
            }
        }
        Err(e) => RemoteGitCheckResult::Failed(e.to_string()),
    }
}

async fn check_generic_git_ls_remote(
    git_url: &str,
    branch: Option<&str>,
    settings: &AppSettings,
) -> RemoteGitCheckResult {
    let mut cmd = Command::new("git");
    if let Some(proxy) = resolve_subprocess_proxy(settings) {
        cmd.env("HTTPS_PROXY", &proxy).env("HTTP_PROXY", &proxy);
    }
    cmd.arg("ls-remote").arg(git_url);
    if let Some(br) = branch.filter(|s| !s.trim().is_empty()) {
        cmd.arg(format!("refs/heads/{br}"));
    } else {
        cmd.arg("HEAD");
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = match tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output()).await {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => return RemoteGitCheckResult::Failed(format!("git ls-remote 失败: {e}")),
        Err(_) => return RemoteGitCheckResult::Failed("git ls-remote 超时 (15s)".to_string()),
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return RemoteGitCheckResult::Failed(format!("git ls-remote 失败: {}", stderr.trim()));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Some(first_line) = stdout.lines().next() {
        if let Some(sha) = first_line.split_whitespace().next() {
            if !sha.is_empty() {
                return RemoteGitCheckResult::Commit {
                    sha: sha.to_string(),
                    message: None,
                };
            }
        }
    }
    RemoteGitCheckResult::Failed("git ls-remote 未返回有效 HEAD SHA".to_string())
}

async fn fetch_npm_latest_version(
    client: &reqwest::Client,
    package_name: &str,
) -> std::result::Result<String, String> {
    let url = format!(
        "https://registry.npmjs.org/{}/latest",
        url_encode_component(package_name)
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("npm HTTP {} ({package_name})", resp.status()));
    }
    let parsed: NpmLatestResp = resp.json().await.map_err(|e| e.to_string())?;
    Ok(parsed.version)
}

async fn fetch_pypi_latest_version(
    client: &reqwest::Client,
    package_name: &str,
) -> std::result::Result<String, String> {
    let url = format!(
        "https://pypi.org/pypi/{}/json",
        url_encode_component(package_name)
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("PyPI HTTP {} ({package_name})", resp.status()));
    }
    let parsed: PypiResp = resp.json().await.map_err(|e| e.to_string())?;
    Ok(parsed.info.version)
}

/// 标准化版本号比较（去除前导 v）
pub(crate) fn versions_equal(a: &str, b: &str) -> bool {
    a.trim().trim_start_matches('v') == b.trim().trim_start_matches('v')
}

/// 异步并发执行当前工作区全部 Skills 与 MCP 的去重更新检查（并发度上限 10，避免串行等待）
pub async fn check_workspace_updates(
    paths: &AppPaths,
    settings: &AppSettings,
    snapshot: &WorkspaceSnapshot,
    mark_auto_check: bool,
) -> WorkspaceUpdateReport {
    let now = Utc::now();
    let scope = snapshot.scope.clone().unwrap_or(Scope::Global);
    let scope_id = scope.stable_id();
    let mut report = WorkspaceUpdateReport {
        checked_at: Some(now),
        ..Default::default()
    };

    let client = match build_http_client(settings, 12) {
        Ok(c) => c,
        Err(e) => {
            report.warnings.push(format!("初始化网络客户端失败: {e}"));
            return report;
        }
    };

    let mut sources_reg = load_sources(paths).unwrap_or_default();

    // 预构建精选商店按 dir_name 索引，用于存量 Skill 的“疑似商店源建议”匹配（绝不自动覆盖）
    let curated_by_dir: HashMap<String, StoreSkillItem> = curated_skills()
        .into_iter()
        .map(|s| (s.dir_name.to_ascii_lowercase(), s))
        .collect();

    // === 阶段 1：本地零网络预处理并收集全部去重后的远端检查任务 ===
    type SkillCacheKey = (String, Option<String>, Option<String>);
    enum SkillPlan<'a> {
        Tracked {
            skill: &'a crate::model::SkillEntry,
            rec: SkillSourceRecord,
            cache_key: SkillCacheKey,
            locally_modified: bool,
        },
        LocalGit {
            skill: &'a crate::model::SkillEntry,
            remote_url: String,
            local_commit: Option<String>,
            cache_key: SkillCacheKey,
        },
        Suggested {
            skill: &'a crate::model::SkillEntry,
            item: StoreSkillItem,
        },
        Untracked {
            skill: &'a crate::model::SkillEntry,
        },
    }

    enum RemoteSkillJob {
        Github {
            owner: String,
            repo: String,
            branch: Option<String>,
            subpath: Option<String>,
        },
        GenericGit {
            git_url: String,
            branch: Option<String>,
        },
    }

    let mut skill_plans: Vec<SkillPlan<'_>> = Vec::with_capacity(snapshot.skills.len());
    let mut unique_skill_jobs: HashMap<SkillCacheKey, RemoteSkillJob> = HashMap::new();

    for skill in &snapshot.skills {
        if skill.origin.is_read_only() {
            continue;
        }
        let s_key = skill_source_key(&scope, &skill.agent_id, &skill.dir_name);

        if let Some(rec) = sources_reg.skills.get(&s_key).cloned() {
            let locally_modified = !rec.installed_content_hash.is_empty()
                && !skill.content_hash.is_empty()
                && skill.content_hash != rec.installed_content_hash;
            let cache_key = (
                rec.git_url.clone(),
                rec.branch.clone(),
                rec.subpath.clone(),
            );
            unique_skill_jobs.entry(cache_key.clone()).or_insert_with(|| {
                if let Some((owner, repo)) = &rec.github_owner_repo {
                    RemoteSkillJob::Github {
                        owner: owner.clone(),
                        repo: repo.clone(),
                        branch: rec.branch.clone(),
                        subpath: rec.subpath.clone(),
                    }
                } else {
                    RemoteSkillJob::GenericGit {
                        git_url: rec.git_url.clone(),
                        branch: rec.branch.clone(),
                    }
                }
            });
            skill_plans.push(SkillPlan::Tracked {
                skill,
                rec,
                cache_key,
                locally_modified,
            });
        } else if let Some((remote_url, branch, local_commit)) = detect_local_git_skill(&skill.path)
        {
            let cache_key = (remote_url.clone(), branch.clone(), None);
            unique_skill_jobs
                .entry(cache_key.clone())
                .or_insert_with(|| RemoteSkillJob::GenericGit {
                    git_url: remote_url.clone(),
                    branch: branch.clone(),
                });
            skill_plans.push(SkillPlan::LocalGit {
                skill,
                remote_url,
                local_commit,
                cache_key,
            });
        } else if let Some(suggested) = curated_by_dir.get(&skill.canonical_key()) {
            skill_plans.push(SkillPlan::Suggested {
                skill,
                item: suggested.clone(),
            });
        } else {
            skill_plans.push(SkillPlan::Untracked { skill });
        }
    }

    struct McpPlan<'a> {
        srv: &'a McpServerEntry,
        source_kind: Option<McpSourceKind>,
        installed_ver: Option<String>,
        installed_url: Option<String>,
        local_git: Option<(String, Option<String>, Option<String>)>,
    }

    let mut mcp_plans: Vec<McpPlan<'_>> = Vec::with_capacity(snapshot.mcp_servers.len());
    let mut unique_official: HashSet<String> = HashSet::new();
    let mut unique_npm: HashSet<String> = HashSet::new();
    let mut unique_pypi: HashSet<String> = HashSet::new();

    for srv in &snapshot.mcp_servers {
        let m_key = mcp_source_key(&scope, &srv.agent_id, &srv.name);
        let (source_kind, installed_ver, installed_url) =
            if let Some(rec) = sources_reg.mcps.get(&m_key) {
                let live_ver = infer_mcp_source(srv).and_then(|(_, v)| v);
                (
                    Some(rec.source.clone()),
                    live_ver.or_else(|| rec.installed_version.clone()),
                    rec.installed_url.clone().or_else(|| extract_remote_url(srv)),
                )
            } else if let Some((inferred_kind, inferred_ver)) = infer_mcp_source(srv) {
                (Some(inferred_kind), inferred_ver, extract_remote_url(srv))
            } else {
                (None, None, extract_remote_url(srv))
            };

        let mut local_git = None;
        match &source_kind {
            Some(McpSourceKind::OfficialRegistry { registry_name, .. })
            | Some(McpSourceKind::RemoteRegistry { registry_name }) => {
                unique_official.insert(registry_name.clone());
            }
            Some(McpSourceKind::NpmPackage { package_name }) => {
                unique_npm.insert(package_name.clone());
            }
            Some(McpSourceKind::PypiPackage { package_name }) => {
                unique_pypi.insert(package_name.clone());
            }
            Some(McpSourceKind::LocalGit { repo_path }) => {
                if let Some((remote, branch, local_sha)) = detect_local_git_skill(repo_path) {
                    let cache_key = (remote.clone(), branch.clone(), None);
                    unique_skill_jobs
                        .entry(cache_key)
                        .or_insert_with(|| RemoteSkillJob::GenericGit {
                            git_url: remote.clone(),
                            branch: branch.clone(),
                        });
                    local_git = Some((remote, branch, local_sha));
                }
            }
            _ => {}
        }

        mcp_plans.push(McpPlan {
            srv,
            source_kind,
            installed_ver,
            installed_url,
            local_git,
        });
    }

    // === 阶段 2：有界高并发批量执行全部去重后的远端检查（Skills + MCP 并行） ===
    enum RemoteTaskOutput {
        Skill(SkillCacheKey, RemoteGitCheckResult),
        Official(
            String,
            Box<std::result::Result<Option<crate::model::StoreMcpItem>, String>>,
        ),
        Npm(String, std::result::Result<String, String>),
        Pypi(String, std::result::Result<String, String>),
    }

    let sem = Arc::new(Semaphore::new(10));
    let settings_arc = Arc::new(settings.clone());
    let mut join_set: JoinSet<RemoteTaskOutput> = JoinSet::new();

    for (cache_key, job) in unique_skill_jobs {
        let sem = sem.clone();
        let client = client.clone();
        let settings = settings_arc.clone();
        join_set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let res = match job {
                RemoteSkillJob::Github {
                    owner,
                    repo,
                    branch,
                    subpath,
                } => {
                    check_github_subpath_latest_commit(
                        &client,
                        &settings,
                        &owner,
                        &repo,
                        branch.as_deref(),
                        subpath.as_deref(),
                    )
                    .await
                }
                RemoteSkillJob::GenericGit { git_url, branch } => {
                    check_generic_git_ls_remote(&git_url, branch.as_deref(), &settings).await
                }
            };
            RemoteTaskOutput::Skill(cache_key, res)
        });
    }

    for reg_name in unique_official {
        let sem = sem.clone();
        let client = client.clone();
        join_set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let res = fetch_official_mcp_latest(&client, &reg_name)
                .await
                .map_err(|e| e.to_string());
            RemoteTaskOutput::Official(reg_name, Box::new(res))
        });
    }

    for pkg in unique_npm {
        let sem = sem.clone();
        let client = client.clone();
        join_set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let res = fetch_npm_latest_version(&client, &pkg).await;
            RemoteTaskOutput::Npm(pkg, res)
        });
    }

    for pkg in unique_pypi {
        let sem = sem.clone();
        let client = client.clone();
        join_set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let res = fetch_pypi_latest_version(&client, &pkg).await;
            RemoteTaskOutput::Pypi(pkg, res)
        });
    }

    let mut skill_remote_cache: HashMap<SkillCacheKey, RemoteGitCheckResult> = HashMap::new();
    let mut official_cache: HashMap<
        String,
        std::result::Result<Option<crate::model::StoreMcpItem>, String>,
    > = HashMap::new();
    let mut npm_cache: HashMap<String, std::result::Result<String, String>> = HashMap::new();
    let mut pypi_cache: HashMap<String, std::result::Result<String, String>> = HashMap::new();

    while let Some(res) = join_set.join_next().await {
        let Ok(item) = res else { continue };
        match item {
            RemoteTaskOutput::Skill(k, v) => {
                skill_remote_cache.insert(k, v);
            }
            RemoteTaskOutput::Official(k, v) => {
                official_cache.insert(k, *v);
            }
            RemoteTaskOutput::Npm(k, v) => {
                npm_cache.insert(k, v);
            }
            RemoteTaskOutput::Pypi(k, v) => {
                pypi_cache.insert(k, v);
            }
        }
    }

    // === 阶段 3：毫秒级内存拼装 Skills 与 MCP 更新状态 ===
    for plan in skill_plans {
        match plan {
            SkillPlan::Tracked {
                skill,
                rec,
                cache_key,
                locally_modified,
            } => {
                let map_key = (skill.agent_id.clone(), skill.canonical_key());
                let check_res = skill_remote_cache
                    .get(&cache_key)
                    .cloned()
                    .unwrap_or_else(|| RemoteGitCheckResult::Failed("检查任务未返回结果".into()));
                let source_label = rec
                    .github_owner_repo
                    .as_ref()
                    .map(|(o, r)| match &rec.subpath {
                        Some(sp) if !sp.is_empty() => format!("{o}/{r} ({sp})"),
                        _ => format!("{o}/{r}"),
                    })
                    .or_else(|| Some(rec.git_url.clone()));

                let status = match check_res {
                    RemoteGitCheckResult::Commit { sha, message } => {
                        let is_same = rec
                            .installed_commit
                            .as_deref()
                            .is_some_and(|cur| cur == sha);
                        SkillUpdateStatus {
                            scope_id: scope_id.clone(),
                            agent_id: skill.agent_id.clone(),
                            dir_name: skill.dir_name.clone(),
                            kind: if is_same {
                                SkillUpdateKind::UpToDate
                            } else {
                                SkillUpdateKind::UpdateAvailable
                            },
                            locally_modified,
                            current_commit: rec.installed_commit.clone(),
                            latest_commit: Some(sha),
                            latest_message: message,
                            source_label,
                            checked_at: now,
                        }
                    }
                    RemoteGitCheckResult::Failed(err) => SkillUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: skill.agent_id.clone(),
                        dir_name: skill.dir_name.clone(),
                        kind: SkillUpdateKind::CheckFailed(err),
                        locally_modified,
                        current_commit: rec.installed_commit.clone(),
                        latest_commit: None,
                        latest_message: None,
                        source_label,
                        checked_at: now,
                    },
                };
                report.skills.insert(map_key, status);
            }
            SkillPlan::LocalGit {
                skill,
                remote_url,
                local_commit,
                cache_key,
            } => {
                let map_key = (skill.agent_id.clone(), skill.canonical_key());
                let check_res = skill_remote_cache
                    .get(&cache_key)
                    .cloned()
                    .unwrap_or_else(|| RemoteGitCheckResult::Failed("检查任务未返回结果".into()));
                let status = match check_res {
                    RemoteGitCheckResult::Commit { sha, message } => {
                        let is_same = local_commit.as_deref().is_some_and(|cur| cur == sha);
                        SkillUpdateStatus {
                            scope_id: scope_id.clone(),
                            agent_id: skill.agent_id.clone(),
                            dir_name: skill.dir_name.clone(),
                            kind: if is_same {
                                SkillUpdateKind::UpToDate
                            } else {
                                SkillUpdateKind::LocalGitAhead
                            },
                            locally_modified: false,
                            current_commit: local_commit,
                            latest_commit: Some(sha),
                            latest_message: message,
                            source_label: Some(remote_url),
                            checked_at: now,
                        }
                    }
                    RemoteGitCheckResult::Failed(err) => SkillUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: skill.agent_id.clone(),
                        dir_name: skill.dir_name.clone(),
                        kind: SkillUpdateKind::CheckFailed(err),
                        locally_modified: false,
                        current_commit: local_commit,
                        latest_commit: None,
                        latest_message: None,
                        source_label: Some(remote_url),
                        checked_at: now,
                    },
                };
                report.skills.insert(map_key, status);
            }
            SkillPlan::Suggested { skill, item } => {
                let map_key = (skill.agent_id.clone(), skill.canonical_key());
                let repo = item.repo.clone();
                report.skills.insert(
                    map_key,
                    SkillUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: skill.agent_id.clone(),
                        dir_name: skill.dir_name.clone(),
                        kind: SkillUpdateKind::SuggestedStoreMatch {
                            item: Box::new(item),
                        },
                        locally_modified: false,
                        current_commit: None,
                        latest_commit: None,
                        latest_message: None,
                        source_label: Some(repo),
                        checked_at: now,
                    },
                );
            }
            SkillPlan::Untracked { skill } => {
                let map_key = (skill.agent_id.clone(), skill.canonical_key());
                report.skills.insert(
                    map_key,
                    SkillUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: skill.agent_id.clone(),
                        dir_name: skill.dir_name.clone(),
                        kind: SkillUpdateKind::Untracked,
                        locally_modified: false,
                        current_commit: None,
                        latest_commit: None,
                        latest_message: None,
                        source_label: None,
                        checked_at: now,
                    },
                );
            }
        }
    }

    for plan in mcp_plans {
        let srv = plan.srv;
        let map_key = (srv.agent_id.clone(), srv.canonical_key());
        let source_kind = plan.source_kind;
        let installed_ver = plan.installed_ver;
        let installed_url = plan.installed_url;

        let status = match source_kind {
            None => McpUpdateStatus {
                scope_id: scope_id.clone(),
                agent_id: srv.agent_id.clone(),
                server_name: srv.name.clone(),
                kind: McpUpdateKind::Untracked,
                current_version: None,
                latest_version: None,
                new_remote_url: None,
                source_label: None,
                inferred_source: None,
                summary: None,
                checked_at: now,
            },
            Some(McpSourceKind::OfficialRegistry {
                ref registry_name,
                package_runtime,
                ref package_identifier,
            }) => {
                let fetched = official_cache
                    .get(registry_name)
                    .cloned()
                    .unwrap_or_else(|| Err("检查任务未返回结果".into()));
                match fetched {
                    Ok(Some(latest_item)) => {
                        let latest_pkg_ver = latest_item
                            .install_options
                            .iter()
                            .find(|opt| {
                                package_runtime.is_none_or(|rt| opt.runtime == rt)
                                    && package_identifier
                                        .as_deref()
                                        .is_none_or(|pid| opt.package_identifier.as_deref() == Some(pid))
                            })
                            .and_then(|opt| opt.package_version.clone())
                            .or_else(|| {
                                (!latest_item.version.is_empty()).then(|| latest_item.version.clone())
                            });

                        let kind = match (&installed_ver, &latest_pkg_ver) {
                            (Some(cur), Some(lat)) if versions_equal(cur, lat) => {
                                McpUpdateKind::UpToDate
                            }
                            (Some(_), Some(_)) => McpUpdateKind::UpdateAvailable {
                                action: McpUpdateAction::UpgradePinnedVersion,
                            },
                            (None, Some(_)) => McpUpdateKind::UpdateAvailable {
                                action: McpUpdateAction::FloatingLatest,
                            },
                            _ => McpUpdateKind::UpToDate,
                        };
                        McpUpdateStatus {
                            scope_id: scope_id.clone(),
                            agent_id: srv.agent_id.clone(),
                            server_name: srv.name.clone(),
                            kind,
                            current_version: installed_ver,
                            latest_version: latest_pkg_ver,
                            new_remote_url: None,
                            source_label: Some(format!("Registry: {registry_name}")),
                            inferred_source: source_kind,
                            summary: Some(latest_item.description),
                            checked_at: now,
                        }
                    }
                    Ok(None) => McpUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        kind: McpUpdateKind::CheckFailed(format!(
                            "官方 Registry 未找到 {registry_name}"
                        )),
                        current_version: installed_ver,
                        latest_version: None,
                        new_remote_url: None,
                        source_label: Some(format!("Registry: {registry_name}")),
                        inferred_source: source_kind,
                        summary: None,
                        checked_at: now,
                    },
                    Err(e) => McpUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        kind: McpUpdateKind::CheckFailed(e),
                        current_version: installed_ver,
                        latest_version: None,
                        new_remote_url: None,
                        source_label: Some(format!("Registry: {registry_name}")),
                        inferred_source: source_kind,
                        summary: None,
                        checked_at: now,
                    },
                }
            }
            Some(McpSourceKind::RemoteRegistry { ref registry_name }) => {
                let fetched = official_cache
                    .get(registry_name)
                    .cloned()
                    .unwrap_or_else(|| Err("检查任务未返回结果".into()));
                match fetched {
                    Ok(Some(latest_item)) => {
                        let latest_url = latest_item.install_options.iter().find_map(|opt| {
                            match &opt.base_transport {
                                McpTransport::Http { url, .. }
                                | McpTransport::Sse { url, .. } => Some(url.clone()),
                                _ => None,
                            }
                        });
                        let url_changed = match (&installed_url, &latest_url) {
                            (Some(cur), Some(lat)) => cur != lat,
                            _ => false,
                        };
                        let ver_changed = match (&installed_ver, latest_item.version.as_str()) {
                            (Some(cur), lat) if !lat.is_empty() => !versions_equal(cur, lat),
                            _ => false,
                        };
                        let kind = if url_changed || ver_changed {
                            McpUpdateKind::UpdateAvailable {
                                action: McpUpdateAction::RemoteConfigChanged,
                            }
                        } else {
                            McpUpdateKind::UpToDate
                        };
                        let summary = if url_changed {
                            Some(format!(
                                "远端 Endpoint 变更: {} -> {}",
                                installed_url.as_deref().unwrap_or("?"),
                                latest_url.as_deref().unwrap_or("?")
                            ))
                        } else {
                            Some(latest_item.description)
                        };
                        McpUpdateStatus {
                            scope_id: scope_id.clone(),
                            agent_id: srv.agent_id.clone(),
                            server_name: srv.name.clone(),
                            kind,
                            current_version: installed_ver,
                            latest_version: (!latest_item.version.is_empty())
                                .then_some(latest_item.version),
                            new_remote_url: latest_url,
                            source_label: Some(format!("Remote Registry: {registry_name}")),
                            inferred_source: source_kind,
                            summary,
                            checked_at: now,
                        }
                    }
                    Ok(None) => McpUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        kind: McpUpdateKind::UpToDate,
                        current_version: installed_ver,
                        latest_version: None,
                        new_remote_url: None,
                        source_label: Some(format!("Remote Registry: {registry_name}")),
                        inferred_source: source_kind,
                        summary: None,
                        checked_at: now,
                    },
                    Err(e) => McpUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        kind: McpUpdateKind::CheckFailed(e),
                        current_version: installed_ver,
                        latest_version: None,
                        new_remote_url: None,
                        source_label: Some(format!("Remote Registry: {registry_name}")),
                        inferred_source: source_kind,
                        summary: None,
                        checked_at: now,
                    },
                }
            }
            Some(McpSourceKind::NpmPackage { ref package_name }) => {
                let fetched = npm_cache
                    .get(package_name)
                    .cloned()
                    .unwrap_or_else(|| Err("检查任务未返回结果".into()));
                build_pkg_update_status(
                    &scope_id,
                    srv,
                    source_kind.clone(),
                    format!("npm: {package_name}"),
                    installed_ver,
                    fetched,
                    now,
                )
            }
            Some(McpSourceKind::PypiPackage { ref package_name }) => {
                let fetched = pypi_cache
                    .get(package_name)
                    .cloned()
                    .unwrap_or_else(|| Err("检查任务未返回结果".into()));
                build_pkg_update_status(
                    &scope_id,
                    srv,
                    source_kind.clone(),
                    format!("PyPI: {package_name}"),
                    installed_ver,
                    fetched,
                    now,
                )
            }
            Some(McpSourceKind::DockerImage { ref image }) => McpUpdateStatus {
                scope_id: scope_id.clone(),
                agent_id: srv.agent_id.clone(),
                server_name: srv.name.clone(),
                kind: if installed_ver.is_none() {
                    McpUpdateKind::UpdateAvailable {
                        action: McpUpdateAction::FloatingLatest,
                    }
                } else {
                    McpUpdateKind::UpToDate
                },
                current_version: installed_ver,
                latest_version: None,
                new_remote_url: None,
                source_label: Some(format!("Docker: {image}")),
                inferred_source: source_kind,
                summary: Some("浮动 Docker 镜像支持一键刷新拉取最新版".into()),
                checked_at: now,
            },
            Some(McpSourceKind::LocalGit { ref repo_path }) => {
                if let Some((remote, branch, local_sha)) = plan.local_git {
                    let cache_key = (remote, branch, None);
                    let res = skill_remote_cache
                        .get(&cache_key)
                        .cloned()
                        .unwrap_or_else(|| RemoteGitCheckResult::Failed("检查任务未返回结果".into()));
                    match res {
                        RemoteGitCheckResult::Commit { sha, .. } => {
                            let same = local_sha.as_deref().is_some_and(|c| c == sha);
                            McpUpdateStatus {
                                scope_id: scope_id.clone(),
                                agent_id: srv.agent_id.clone(),
                                server_name: srv.name.clone(),
                                kind: if same {
                                    McpUpdateKind::UpToDate
                                } else {
                                    McpUpdateKind::UpdateAvailable {
                                        action: McpUpdateAction::LocalGitHintOnly,
                                    }
                                },
                                current_version: local_sha.map(|s| s.chars().take(8).collect()),
                                latest_version: Some(sha.chars().take(8).collect()),
                                new_remote_url: None,
                                source_label: Some(format!("Local Git: {}", repo_path.display())),
                                inferred_source: source_kind,
                                summary: Some(
                                    "本地 Git MCP 远端有新提交，请打开目录手动拉取并重新构建"
                                        .into(),
                                ),
                                checked_at: now,
                            }
                        }
                        RemoteGitCheckResult::Failed(e) => McpUpdateStatus {
                            scope_id: scope_id.clone(),
                            agent_id: srv.agent_id.clone(),
                            server_name: srv.name.clone(),
                            kind: McpUpdateKind::CheckFailed(e),
                            current_version: None,
                            latest_version: None,
                            new_remote_url: None,
                            source_label: Some(format!("Local Git: {}", repo_path.display())),
                            inferred_source: source_kind,
                            summary: None,
                            checked_at: now,
                        },
                    }
                } else {
                    McpUpdateStatus {
                        scope_id: scope_id.clone(),
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        kind: McpUpdateKind::Untracked,
                        current_version: None,
                        latest_version: None,
                        new_remote_url: None,
                        source_label: None,
                        inferred_source: source_kind,
                        summary: None,
                        checked_at: now,
                    }
                }
            }
        };

        report.mcps.insert(map_key, status);
    }

    if mark_auto_check {
        sources_reg.last_auto_check_at = Some(now);
        let _ = save_sources(paths, &sources_reg);
    }

    report
}

fn extract_remote_url(srv: &McpServerEntry) -> Option<String> {
    match &srv.transport {
        McpTransport::Http { url, .. } | McpTransport::Sse { url, .. } => Some(url.clone()),
        McpTransport::Stdio { .. } => None,
    }
}

fn build_pkg_update_status(
    scope_id: &str,
    srv: &McpServerEntry,
    source_kind: Option<McpSourceKind>,
    source_label: String,
    installed_ver: Option<String>,
    fetched: std::result::Result<String, String>,
    now: chrono::DateTime<Utc>,
) -> McpUpdateStatus {
    match fetched {
        Ok(latest_ver) => {
            let kind = match &installed_ver {
                Some(cur) if versions_equal(cur, &latest_ver) => McpUpdateKind::UpToDate,
                Some(_) => McpUpdateKind::UpdateAvailable {
                    action: McpUpdateAction::UpgradePinnedVersion,
                },
                None => McpUpdateKind::UpdateAvailable {
                    action: McpUpdateAction::FloatingLatest,
                },
            };
            let summary = match &installed_ver {
                Some(cur) => Some(format!("{cur} → {latest_ver}")),
                None => Some(format!("未锁版本（最新 {latest_ver}）")),
            };
            McpUpdateStatus {
                scope_id: scope_id.to_string(),
                agent_id: srv.agent_id.clone(),
                server_name: srv.name.clone(),
                kind,
                current_version: installed_ver,
                latest_version: Some(latest_ver),
                new_remote_url: None,
                source_label: Some(source_label),
                inferred_source: source_kind,
                summary,
                checked_at: now,
            }
        }
        Err(e) => McpUpdateStatus {
            scope_id: scope_id.to_string(),
            agent_id: srv.agent_id.clone(),
            server_name: srv.name.clone(),
            kind: McpUpdateKind::CheckFailed(e),
            current_version: installed_ver,
            latest_version: None,
            new_remote_url: None,
            source_label: Some(source_label),
            inferred_source: source_kind,
            summary: None,
            checked_at: now,
        },
    }
}

/// 从商店条目推导 MCP 更新源兜底信息（供商店内直接触发单条 MCP 更新检查使用）
fn infer_source_from_store_hint(
    srv: &McpServerEntry,
    store_hint: &StoreMcpItem,
) -> Option<McpSourceKind> {
    if let Some(reg_name) = &store_hint.official_registry_name {
        return match &srv.transport {
            McpTransport::Http { .. } | McpTransport::Sse { .. } => {
                Some(McpSourceKind::RemoteRegistry {
                    registry_name: reg_name.clone(),
                })
            }
            McpTransport::Stdio { .. } => {
                let opt = store_hint
                    .install_options
                    .iter()
                    .find(|o| matches!(o.base_transport, McpTransport::Stdio { .. }));
                Some(McpSourceKind::OfficialRegistry {
                    registry_name: reg_name.clone(),
                    package_runtime: opt.map(|o| o.runtime),
                    package_identifier: opt.and_then(|o| o.package_identifier.clone()),
                })
            }
        };
    }

    for opt in &store_hint.install_options {
        match (opt.runtime, &opt.package_identifier) {
            (McpRuntimeKind::Npm, Some(pkg)) => {
                return Some(McpSourceKind::NpmPackage {
                    package_name: pkg.clone(),
                });
            }
            (McpRuntimeKind::Pypi, Some(pkg)) => {
                return Some(McpSourceKind::PypiPackage {
                    package_name: pkg.clone(),
                });
            }
            (McpRuntimeKind::Oci, Some(img)) => {
                return Some(McpSourceKind::DockerImage { image: img.clone() });
            }
            _ => {}
        }
    }
    None
}

/// 针对单个已安装 MCP 执行实时远端版本检查（用于商店卡片/抽屉点击「更新」时即时拉取最新版）
pub async fn check_single_mcp_update(
    paths: &AppPaths,
    settings: &AppSettings,
    scope: &Scope,
    srv: &McpServerEntry,
    store_hint: Option<&StoreMcpItem>,
) -> McpUpdateStatus {
    let now = Utc::now();
    let scope_id = scope.stable_id();
    let sources_reg = load_sources(paths).unwrap_or_default();
    let m_key = mcp_source_key(scope, &srv.agent_id, &srv.name);

    let (source_kind, installed_ver, installed_url) = if let Some(rec) = sources_reg.mcps.get(&m_key) {
        let live_ver = infer_mcp_source(srv).and_then(|(_, v)| v);
        (
            Some(rec.source.clone()),
            live_ver.or_else(|| rec.installed_version.clone()),
            rec.installed_url.clone().or_else(|| extract_remote_url(srv)),
        )
    } else if let Some((inferred_kind, inferred_ver)) = infer_mcp_source(srv) {
        (Some(inferred_kind), inferred_ver, extract_remote_url(srv))
    } else if let Some(hint) = store_hint {
        (
            infer_source_from_store_hint(srv, hint),
            None,
            extract_remote_url(srv),
        )
    } else {
        (None, None, extract_remote_url(srv))
    };

    let client = match build_http_client(settings, 15) {
        Ok(c) => c,
        Err(e) => {
            return McpUpdateStatus {
                scope_id,
                agent_id: srv.agent_id.clone(),
                server_name: srv.name.clone(),
                kind: McpUpdateKind::CheckFailed(e.to_string()),
                current_version: installed_ver,
                latest_version: None,
                new_remote_url: None,
                source_label: None,
                inferred_source: source_kind,
                summary: None,
                checked_at: now,
            };
        }
    };

    match source_kind {
        None => McpUpdateStatus {
            scope_id,
            agent_id: srv.agent_id.clone(),
            server_name: srv.name.clone(),
            kind: McpUpdateKind::Untracked,
            current_version: None,
            latest_version: None,
            new_remote_url: None,
            source_label: None,
            inferred_source: None,
            summary: None,
            checked_at: now,
        },
        Some(McpSourceKind::OfficialRegistry {
            ref registry_name,
            package_runtime,
            ref package_identifier,
        }) => match fetch_official_mcp_latest(&client, registry_name).await {
            Ok(Some(latest_item)) => {
                let latest_pkg_ver = latest_item
                    .install_options
                    .iter()
                    .find(|opt| {
                        package_runtime.is_none_or(|rt| opt.runtime == rt)
                            && package_identifier
                                .as_deref()
                                .is_none_or(|pid| opt.package_identifier.as_deref() == Some(pid))
                    })
                    .and_then(|opt| opt.package_version.clone())
                    .or_else(|| {
                        (!latest_item.version.is_empty()).then(|| latest_item.version.clone())
                    });
                let kind = match (&installed_ver, &latest_pkg_ver) {
                    (Some(cur), Some(lat)) if versions_equal(cur, lat) => McpUpdateKind::UpToDate,
                    (Some(_), Some(_)) => McpUpdateKind::UpdateAvailable {
                        action: McpUpdateAction::UpgradePinnedVersion,
                    },
                    (None, Some(_)) => McpUpdateKind::UpdateAvailable {
                        action: McpUpdateAction::FloatingLatest,
                    },
                    _ => McpUpdateKind::UpToDate,
                };
                McpUpdateStatus {
                    scope_id,
                    agent_id: srv.agent_id.clone(),
                    server_name: srv.name.clone(),
                    kind,
                    current_version: installed_ver,
                    latest_version: latest_pkg_ver,
                    new_remote_url: None,
                    source_label: Some(format!("Registry: {registry_name}")),
                    inferred_source: source_kind,
                    summary: Some(latest_item.description),
                    checked_at: now,
                }
            }
            Ok(None) => McpUpdateStatus {
                scope_id,
                agent_id: srv.agent_id.clone(),
                server_name: srv.name.clone(),
                kind: McpUpdateKind::CheckFailed(format!("官方 Registry 未找到 {registry_name}")),
                current_version: installed_ver,
                latest_version: None,
                new_remote_url: None,
                source_label: Some(format!("Registry: {registry_name}")),
                inferred_source: source_kind,
                summary: None,
                checked_at: now,
            },
            Err(e) => McpUpdateStatus {
                scope_id,
                agent_id: srv.agent_id.clone(),
                server_name: srv.name.clone(),
                kind: McpUpdateKind::CheckFailed(e.to_string()),
                current_version: installed_ver,
                latest_version: None,
                new_remote_url: None,
                source_label: Some(format!("Registry: {registry_name}")),
                inferred_source: source_kind,
                summary: None,
                checked_at: now,
            },
        },
        Some(McpSourceKind::RemoteRegistry { ref registry_name }) => {
            match fetch_official_mcp_latest(&client, registry_name).await {
                Ok(Some(latest_item)) => {
                    let latest_url = latest_item.install_options.iter().find_map(|opt| match &opt.base_transport {
                        McpTransport::Http { url, .. } | McpTransport::Sse { url, .. } => Some(url.clone()),
                        _ => None,
                    });
                    let url_changed = match (&installed_url, &latest_url) {
                        (Some(cur), Some(lat)) => cur != lat,
                        _ => false,
                    };
                    let ver_changed = match (&installed_ver, latest_item.version.as_str()) {
                        (Some(cur), lat) if !lat.is_empty() => !versions_equal(cur, lat),
                        _ => false,
                    };
                    let kind = if url_changed || ver_changed {
                        McpUpdateKind::UpdateAvailable {
                            action: McpUpdateAction::RemoteConfigChanged,
                        }
                    } else {
                        McpUpdateKind::UpToDate
                    };
                    McpUpdateStatus {
                        scope_id,
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        kind,
                        current_version: installed_ver,
                        latest_version: (!latest_item.version.is_empty())
                            .then_some(latest_item.version),
                        new_remote_url: latest_url,
                        source_label: Some(format!("Remote Registry: {registry_name}")),
                        inferred_source: source_kind,
                        summary: Some(latest_item.description),
                        checked_at: now,
                    }
                }
                Ok(None) => McpUpdateStatus {
                    scope_id,
                    agent_id: srv.agent_id.clone(),
                    server_name: srv.name.clone(),
                    kind: McpUpdateKind::UpToDate,
                    current_version: installed_ver,
                    latest_version: None,
                    new_remote_url: None,
                    source_label: Some(format!("Remote Registry: {registry_name}")),
                    inferred_source: source_kind,
                    summary: None,
                    checked_at: now,
                },
                Err(e) => McpUpdateStatus {
                    scope_id,
                    agent_id: srv.agent_id.clone(),
                    server_name: srv.name.clone(),
                    kind: McpUpdateKind::CheckFailed(e.to_string()),
                    current_version: installed_ver,
                    latest_version: None,
                    new_remote_url: None,
                    source_label: Some(format!("Remote Registry: {registry_name}")),
                    inferred_source: source_kind,
                    summary: None,
                    checked_at: now,
                },
            }
        }
        Some(McpSourceKind::NpmPackage { ref package_name }) => {
            let fetched = fetch_npm_latest_version(&client, package_name).await;
            build_pkg_update_status(
                &scope_id,
                srv,
                source_kind.clone(),
                format!("npm: {package_name}"),
                installed_ver,
                fetched,
                now,
            )
        }
        Some(McpSourceKind::PypiPackage { ref package_name }) => {
            let fetched = fetch_pypi_latest_version(&client, package_name).await;
            build_pkg_update_status(
                &scope_id,
                srv,
                source_kind.clone(),
                format!("PyPI: {package_name}"),
                installed_ver,
                fetched,
                now,
            )
        }
        Some(McpSourceKind::DockerImage { ref image }) => McpUpdateStatus {
            scope_id,
            agent_id: srv.agent_id.clone(),
            server_name: srv.name.clone(),
            kind: if installed_ver.is_none() {
                McpUpdateKind::UpdateAvailable {
                    action: McpUpdateAction::FloatingLatest,
                }
            } else {
                McpUpdateKind::UpToDate
            },
            current_version: installed_ver,
            latest_version: None,
            new_remote_url: None,
            source_label: Some(format!("Docker: {image}")),
            inferred_source: source_kind,
            summary: Some("浮动 Docker 镜像支持一键刷新拉取最新版".into()),
            checked_at: now,
        },
        Some(McpSourceKind::LocalGit { ref repo_path }) => {
            if let Some((remote, branch, local_sha)) = detect_local_git_skill(repo_path) {
                match check_generic_git_ls_remote(&remote, branch.as_deref(), settings).await {
                    RemoteGitCheckResult::Commit { sha, .. } => {
                        let same = local_sha.as_deref().is_some_and(|c| c == sha);
                        McpUpdateStatus {
                            scope_id,
                            agent_id: srv.agent_id.clone(),
                            server_name: srv.name.clone(),
                            kind: if same {
                                McpUpdateKind::UpToDate
                            } else {
                                McpUpdateKind::UpdateAvailable {
                                    action: McpUpdateAction::LocalGitHintOnly,
                                }
                            },
                            current_version: local_sha.map(|s| s.chars().take(8).collect()),
                            latest_version: Some(sha.chars().take(8).collect()),
                            new_remote_url: None,
                            source_label: Some(format!("Local Git: {}", repo_path.display())),
                            inferred_source: source_kind,
                            summary: Some(
                                "本地 Git MCP 远端有新提交，请打开目录手动拉取并重新构建".into(),
                            ),
                            checked_at: now,
                        }
                    }
                    RemoteGitCheckResult::Failed(e) => McpUpdateStatus {
                        scope_id,
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        kind: McpUpdateKind::CheckFailed(e),
                        current_version: None,
                        latest_version: None,
                        new_remote_url: None,
                        source_label: Some(format!("Local Git: {}", repo_path.display())),
                        inferred_source: source_kind,
                        summary: None,
                        checked_at: now,
                    },
                }
            } else {
                McpUpdateStatus {
                    scope_id,
                    agent_id: srv.agent_id.clone(),
                    server_name: srv.name.clone(),
                    kind: McpUpdateKind::Untracked,
                    current_version: None,
                    latest_version: None,
                    new_remote_url: None,
                    source_label: None,
                    inferred_source: source_kind,
                    summary: None,
                    checked_at: now,
                }
            }
        }
    }
}
