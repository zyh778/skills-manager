use crate::error::{CoreError, Result};
use crate::mcp::upsert_mcp_server;
use crate::model::{
    AgentProfile, AppSettings, McpRuntimeKind, McpServerEntry, McpSourceKind, McpSourceRecord,
    McpTransport, McpUpdateStatus, Scope, SkillEntry, SkillSourceRecord,
};
use crate::registry::http::{build_http_client, resolve_subprocess_proxy};
use crate::safety::{replace_dir_atomically, BackupManager};
use crate::skills::installer::{
    discover_skill_candidates_in_dir, fetch_repo_for_updates, parse_git_spec, ParsedGitSpec,
};
use crate::skills::scanner::{compute_skill_dir_stats, compute_skill_scan_hash};
use crate::store::AppPaths;
use crate::updater::provenance::{
    detect_local_git_skill, infer_mcp_source, load_sources, record_mcp_source, save_sources,
    skill_source_key, split_docker_image_tag, split_npm_package_version,
    split_pypi_package_version,
};
use chrono::Utc;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

/// 单个待升级 Skill 目标描述
#[derive(Debug, Clone)]
pub struct SkillUpdateTarget {
    pub scope: Scope,
    pub agent: AgentProfile,
    pub skill: SkillEntry,
    /// 可选预设远端提交 SHA（来自更新检查结果，避免 Archive 回退缺失 SHA）
    pub known_latest_commit: Option<String>,
}

/// 批量去重升级 Skills 的执行汇总
#[derive(Debug, Clone, Default)]
pub struct SkillUpdateBatchOutcome {
    pub updated: usize,
    pub unchanged: usize,
    pub errors: Vec<String>,
    /// 已同步至最新（含写入或校验内容一致）的 `(agent_id, canonical_key, latest_commit)`，供界面即时刷新角标
    pub synced_keys: Vec<(String, String, Option<String>)>,
}

struct RepoTargetItem {
    target: SkillUpdateTarget,
    old_rec: Option<SkillSourceRecord>,
    git_url: String,
    branch: Option<String>,
    subpath: Option<String>,
}

/// 批量升级 Skills：按仓库 `(clone_url, branch)` 去重并高并发拉取（GitHub 走极速内存流式 ZIP 选择性解压），
/// 同仓库多个子目录 Skill 仅下载一次，O(1) 计算内容指纹并单次原子落盘 `sources.json`。
pub async fn apply_skill_updates(
    paths: &AppPaths,
    settings: &AppSettings,
    targets: &[SkillUpdateTarget],
) -> SkillUpdateBatchOutcome {
    let mut outcome = SkillUpdateBatchOutcome::default();
    if targets.is_empty() {
        return outcome;
    }

    let mut reg = load_sources(paths).unwrap_or_default();

    // 1. 按仓库级 `(clone_url, branch)` 分组去重（同仓库不同 subpath 合并为一次拉取）
    type RepoKey = (String, Option<String>);
    struct RepoGroup {
        spec: ParsedGitSpec,
        known_commit: Option<String>,
        items: Vec<RepoTargetItem>,
    }

    let mut groups: BTreeMap<RepoKey, RepoGroup> = BTreeMap::new();

    for target in targets {
        let s_key = skill_source_key(&target.scope, &target.agent.id, &target.skill.dir_name);
        let (git_url, branch, subpath, old_rec) = if let Some(rec) = reg.skills.get(&s_key).cloned()
        {
            (
                rec.git_url.clone(),
                rec.branch.clone(),
                rec.subpath.clone(),
                Some(rec),
            )
        } else if let Some((remote_url, br, _)) = detect_local_git_skill(&target.skill.path) {
            (remote_url, br, None, None)
        } else {
            outcome.errors.push(format!(
                "{} / {} 未绑定更新源，无法更新",
                target.agent.name, target.skill.dir_name
            ));
            continue;
        };

        let mut parsed = match parse_git_spec(&git_url) {
            Ok(p) => p,
            Err(e) => {
                outcome
                    .errors
                    .push(format!("解析更新源 '{git_url}' 失败: {e}"));
                continue;
            }
        };
        if let Some(br) = &branch {
            parsed.branch = Some(br.clone());
        }
        if let Some(rec) = &old_rec {
            if parsed.github_owner_repo.is_none() {
                parsed.github_owner_repo = rec.github_owner_repo.clone();
            }
        }
        parsed.subpath = None;

        let repo_key = (parsed.clone_url.clone(), parsed.branch.clone());
        let group = groups.entry(repo_key).or_insert_with(|| RepoGroup {
            spec: parsed,
            known_commit: target.known_latest_commit.clone(),
            items: Vec::new(),
        });
        if group.known_commit.is_none() {
            group.known_commit = target.known_latest_commit.clone();
        }
        group.items.push(RepoTargetItem {
            target: target.clone(),
            old_rec,
            git_url,
            branch,
            subpath,
        });
    }

    if groups.is_empty() {
        return outcome;
    }

    let client = match build_http_client(settings, 45) {
        Ok(c) => c,
        Err(e) => {
            outcome.errors.push(format!("初始化网络客户端失败: {e}"));
            return outcome;
        }
    };

    // 2. 有界高并发下载全部去重仓库（最多 6 路并发）
    let sem = Arc::new(Semaphore::new(6));
    let settings_arc = Arc::new(settings.clone());
    let mut join_set = JoinSet::new();

    for (repo_key, group) in groups {
        let sem = sem.clone();
        let client = client.clone();
        let settings = settings_arc.clone();

        // 若该仓库下所有目标均有明确 subpath，则仅选择性解压这些子路径；否则解压整个仓库
        let all_have_subpath = group.items.iter().all(|it| {
            it.subpath
                .as_deref()
                .map(|s| s.trim_matches('/'))
                .is_some_and(|s| !s.is_empty() && s != ".")
        });
        let only_subpaths: Option<Vec<String>> = if all_have_subpath {
            let set: HashSet<String> = group
                .items
                .iter()
                .filter_map(|it| {
                    it.subpath
                        .as_deref()
                        .map(|s| s.trim_matches('/').to_string())
                        .filter(|s| !s.is_empty() && s != ".")
                })
                .collect();
            Some(set.into_iter().collect())
        } else {
            None
        };

        join_set.spawn(async move {
            let _permit = sem.acquire_owned().await;
            let fetched = fetch_repo_for_updates(
                &client,
                &group.spec,
                group.known_commit.as_deref(),
                only_subpaths.as_deref(),
                &settings,
            )
            .await;
            (repo_key, group.items, fetched)
        });
    }

    let backup_limit = settings.effective_auto_backup_limit();
    let mut sources_dirty = false;
    let managed_state = crate::managed::load_managed_state(paths).unwrap_or_default();
    let mut updated_canonical_dirs: HashSet<PathBuf> = HashSet::new();

    // 3. 逐仓库分发更新本地磁盘并累积 sources.json 变更
    while let Some(res) = join_set.join_next().await {
        let Ok((repo_key, items, fetched)) = res else {
            continue;
        };
        let staged = match fetched {
            Ok(s) => s,
            Err(e) => {
                outcome
                    .errors
                    .push(format!("拉取更新源 '{}' 失败: {e}", repo_key.0));
                continue;
            }
        };

        // 仅在存在未指定 subpath 或 subpath 直接不含 SKILL.md 时懒扫描全仓候选项
        let mut full_candidates_cache: Option<Vec<crate::skills::SkillCandidate>> = None;

        for item in items {
            let target = &item.target;
            let wanted_dir = target.skill.dir_name.to_ascii_lowercase();

            // 优先直接命中 subpath 目录（O(1)，无需 WalkDir 扫描全仓）
            let source_dir: Option<PathBuf> = if let Some(sp) = item
                .subpath
                .as_deref()
                .map(|s| s.trim_matches('/'))
                .filter(|s| !s.is_empty() && *s != ".")
            {
                let direct = staged.root_dir.join(sp);
                if direct.join("SKILL.md").is_file() {
                    Some(direct)
                } else if direct.is_dir() {
                    discover_skill_candidates_in_dir(&direct)
                        .ok()
                        .and_then(|cands| {
                            cands
                                .iter()
                                .find(|c| c.dir_name.to_ascii_lowercase() == wanted_dir)
                                .or_else(|| (cands.len() == 1).then(|| &cands[0]))
                                .map(|c| c.source_dir.clone())
                        })
                } else {
                    None
                }
            } else {
                None
            }
            .or_else(|| {
                let cands = full_candidates_cache.get_or_insert_with(|| {
                    discover_skill_candidates_in_dir(&staged.root_dir).unwrap_or_default()
                });
                cands
                    .iter()
                    .find(|c| c.dir_name.to_ascii_lowercase() == wanted_dir)
                    .or_else(|| (cands.len() == 1).then(|| &cands[0]))
                    .map(|c| c.source_dir.clone())
            });

            let Some(src_dir) = source_dir else {
                outcome.errors.push(format!(
                    "远端仓库 '{}' 中未找到与 '{}' 匹配的 Skill 目录",
                    item.git_url, target.skill.dir_name
                ));
                continue;
            };

            let (new_hash, _, _) = match compute_skill_dir_stats(&src_dir) {
                Ok(v) => v,
                Err(e) => {
                    outcome.errors.push(format!(
                        "计算新版 '{}' 哈希失败: {e}",
                        target.skill.dir_name
                    ));
                    continue;
                }
            };

            let resolved_commit = staged
                .commit_sha
                .clone()
                .or_else(|| target.known_latest_commit.clone());

            // 托管 Skill 直接更新中心仓实体目录，绝不破坏各 Agent 的软链/Junction
            let managed_target_dir = match &target.skill.origin {
                crate::model::SkillOrigin::Managed { target: hub_dir, .. } => Some(hub_dir.clone()),
                _ => None,
            };
            let write_dir = managed_target_dir
                .as_deref()
                .unwrap_or(target.skill.path.as_path());

            let already_updated_hub = managed_target_dir
                .as_ref()
                .is_some_and(|d| updated_canonical_dirs.contains(d));

            if !already_updated_hub {
                // 内容 SHA-256 与本地完全一致：无需覆盖磁盘，仅刷新记录中的 commit SHA
                let current_full_hash = compute_skill_dir_stats(write_dir)
                    .map(|(h, _, _)| h)
                    .unwrap_or_default();
                if !new_hash.is_empty() && new_hash == current_full_hash {
                    upsert_skill_record_in_memory(
                        &mut reg,
                        target,
                        item.old_rec.as_ref(),
                        &item.git_url,
                        item.branch.clone(),
                        item.subpath.clone(),
                        resolved_commit.clone(),
                        &target.skill.content_hash,
                    );
                    if managed_target_dir.is_some() && matches!(target.scope, Scope::Global) {
                        if let Some(rec) = managed_state.skills.get(&target.skill.canonical_key()) {
                            for peer_aid in rec.agents.keys() {
                                if peer_aid == &target.agent.id {
                                    continue;
                                }
                                let mut peer_target = target.clone();
                                peer_target.agent.id = peer_aid.clone();
                                upsert_skill_record_in_memory(
                                    &mut reg,
                                    &peer_target,
                                    item.old_rec.as_ref(),
                                    &item.git_url,
                                    item.branch.clone(),
                                    item.subpath.clone(),
                                    resolved_commit.clone(),
                                    &target.skill.content_hash,
                                );
                                outcome.synced_keys.push((
                                    peer_aid.clone(),
                                    target.skill.canonical_key(),
                                    resolved_commit.clone(),
                                ));
                            }
                        }
                    }
                    sources_dirty = true;
                    outcome.unchanged += 1;
                    outcome.synced_keys.push((
                        target.agent.id.clone(),
                        target.skill.canonical_key(),
                        resolved_commit,
                    ));
                    continue;
                }

                // 写前自动生成滚动快照备份（若用户关闭自动快照则 backup_limit == 0 自动跳过）
                if let Err(e) = BackupManager::backup_directory(
                    paths,
                    backup_limit,
                    &target.agent.id,
                    format!("更新 Skill '{}' 前自动备份", target.skill.dir_name),
                    write_dir,
                ) {
                    outcome.errors.push(format!(
                        "备份 {} / {} 失败: {e}",
                        target.agent.name, target.skill.dir_name
                    ));
                    continue;
                }

                // 原子阶段式替换：先完整拷贝到同级临时目录再换入，失败自动回滚旧目录
                if let Err(e) = replace_dir_atomically(&src_dir, write_dir) {
                    outcome.errors.push(format!(
                        "替换 {} / {} 失败: {e}",
                        target.agent.name, target.skill.dir_name
                    ));
                    continue;
                }
                if let Some(hub_dir) = &managed_target_dir {
                    updated_canonical_dirs.insert(hub_dir.clone());
                }
            }

            // O(1) 计算扫描器口径下的最新内容指纹（不再全量扫描该 Agent 下数百个 Skill）
            let scanned_hash = compute_skill_scan_hash(write_dir);
            upsert_skill_record_in_memory(
                &mut reg,
                target,
                item.old_rec.as_ref(),
                &item.git_url,
                item.branch.clone(),
                item.subpath.clone(),
                resolved_commit.clone(),
                &scanned_hash,
            );
            // 若为托管 Skill，同步刷新共享同一实体的所有关联 Agent 来源记录
            if managed_target_dir.is_some() && matches!(target.scope, Scope::Global) {
                if let Some(rec) = managed_state.skills.get(&target.skill.canonical_key()) {
                    for peer_aid in rec.agents.keys() {
                        if peer_aid == &target.agent.id {
                            continue;
                        }
                        let mut peer_target = target.clone();
                        peer_target.agent.id = peer_aid.clone();
                        upsert_skill_record_in_memory(
                            &mut reg,
                            &peer_target,
                            item.old_rec.as_ref(),
                            &item.git_url,
                            item.branch.clone(),
                            item.subpath.clone(),
                            resolved_commit.clone(),
                            &scanned_hash,
                        );
                        outcome.synced_keys.push((
                            peer_aid.clone(),
                            target.skill.canonical_key(),
                            resolved_commit.clone(),
                        ));
                    }
                }
            }
            sources_dirty = true;
            outcome.updated += 1;
            outcome.synced_keys.push((
                target.agent.id.clone(),
                target.skill.canonical_key(),
                resolved_commit,
            ));
        }
    }

    if sources_dirty {
        let _ = save_sources(paths, &reg);
    }

    outcome
}

#[allow(clippy::too_many_arguments)]
fn upsert_skill_record_in_memory(
    reg: &mut crate::model::SourcesRegistry,
    target: &SkillUpdateTarget,
    old_rec: Option<&SkillSourceRecord>,
    git_url: &str,
    branch: Option<String>,
    subpath: Option<String>,
    commit: Option<String>,
    content_hash: &str,
) {
    let parsed = parse_git_spec(git_url).ok();
    let rec = SkillSourceRecord {
        scope_id: target.scope.stable_id(),
        agent_id: target.agent.id.clone(),
        dir_name: target.skill.dir_name.clone(),
        git_url: git_url.to_string(),
        github_owner_repo: old_rec
            .and_then(|r| r.github_owner_repo.clone())
            .or_else(|| parsed.and_then(|p| p.github_owner_repo)),
        branch,
        subpath,
        installed_commit: commit,
        installed_content_hash: content_hash.to_string(),
        store_item_id: old_rec.and_then(|r| r.store_item_id.clone()),
        updated_at: Utc::now(),
    };
    let key = skill_source_key(&target.scope, &target.agent.id, &target.skill.dir_name);
    reg.skills.insert(key, rec);
}

/// MCP 更新执行模式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpUpgradeMode {
    /// 升级并写入固定版本号或新版 Remote URL（100% 保留用户 env / headers / 自定义 args / cwd）
    PinLatestVersion,
    /// 保持浮动配置不改写版本号，在后台刷新本地包缓存或拉取最新镜像
    RefreshFloatingCache,
}

/// 仅手术式重写 MCP 传输配置中的包版本或 Remote URL，100% 保留用户 env / headers / 自定义参数
pub fn rewrite_mcp_transport_version(
    transport: &McpTransport,
    source: &McpSourceKind,
    latest_version: Option<&str>,
    new_remote_url: Option<&str>,
) -> Result<McpTransport> {
    match transport {
        McpTransport::Stdio {
            command,
            args,
            env,
            cwd,
        } => {
            let target_ver = latest_version
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CoreError::InvalidInput("未获取到可升级的目标版本号".to_string()))?;

            let mut new_args = args.clone();
            let mut replaced = false;

            match source {
                McpSourceKind::NpmPackage { package_name }
                | McpSourceKind::OfficialRegistry {
                    package_runtime: Some(McpRuntimeKind::Npm),
                    package_identifier: Some(package_name),
                    ..
                } => {
                    for arg in &mut new_args {
                        let (parsed_name, _) = split_npm_package_version(arg);
                        if parsed_name.eq_ignore_ascii_case(package_name) {
                            *arg = format!("{package_name}@{target_ver}");
                            replaced = true;
                            break;
                        }
                    }
                }
                McpSourceKind::PypiPackage { package_name }
                | McpSourceKind::OfficialRegistry {
                    package_runtime: Some(McpRuntimeKind::Pypi),
                    package_identifier: Some(package_name),
                    ..
                } => {
                    for arg in &mut new_args {
                        let (parsed_name, _) = split_pypi_package_version(arg);
                        if parsed_name.eq_ignore_ascii_case(package_name) {
                            *arg = format!("{package_name}=={target_ver}");
                            replaced = true;
                            break;
                        }
                    }
                }
                McpSourceKind::DockerImage { image }
                | McpSourceKind::OfficialRegistry {
                    package_runtime: Some(McpRuntimeKind::Oci),
                    package_identifier: Some(image),
                    ..
                } => {
                    for arg in &mut new_args {
                        let (parsed_img, _) = split_docker_image_tag(arg);
                        if parsed_img.eq_ignore_ascii_case(image) {
                            *arg = format!("{image}:{target_ver}");
                            replaced = true;
                            break;
                        }
                    }
                }
                _ => {}
            }

            if !replaced {
                return Err(CoreError::InvalidInput(
                    "未在启动参数中找到可安全替换的包名标记，已取消写回以保护原配置".to_string(),
                ));
            }

            Ok(McpTransport::Stdio {
                command: command.clone(),
                args: new_args,
                env: env.clone(),
                cwd: cwd.clone(),
            })
        }
        McpTransport::Http { url, headers } => {
            let next_url = new_remote_url
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(url.as_str())
                .to_string();
            Ok(McpTransport::Http {
                url: next_url,
                headers: headers.clone(),
            })
        }
        McpTransport::Sse { url, headers } => {
            let next_url = new_remote_url
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(url.as_str())
                .to_string();
            Ok(McpTransport::Sse {
                url: next_url,
                headers: headers.clone(),
            })
        }
    }
}

/// 执行单个 MCP 的分类型安全更新
pub async fn apply_mcp_update(
    paths: &AppPaths,
    settings: &AppSettings,
    agent: &AgentProfile,
    scope: &Scope,
    entry: &McpServerEntry,
    status: &McpUpdateStatus,
    mode: McpUpgradeMode,
) -> Result<String> {
    let source = status
        .inferred_source
        .clone()
        .or_else(|| infer_mcp_source(entry).map(|(k, _)| k))
        .ok_or_else(|| CoreError::InvalidInput("该 MCP 未关联可更新的来源".to_string()))?;

    if let McpSourceKind::LocalGit { repo_path } = &source {
        return Err(CoreError::InvalidInput(format!(
            "本地 Git MCP 仅支持手动更新，请打开仓库目录操作: {}",
            repo_path.display()
        )));
    }

    match mode {
        McpUpgradeMode::RefreshFloatingCache => {
            refresh_floating_mcp_cache(&source, settings).await?;
            Ok(format!("已刷新 MCP '{}' 本地包缓存", entry.name))
        }
        McpUpgradeMode::PinLatestVersion => {
            let rewritten = rewrite_mcp_transport_version(
                &entry.transport,
                &source,
                status.latest_version.as_deref(),
                status.new_remote_url.as_deref(),
            )?;

            let mut updated_entry = entry.clone();
            updated_entry.transport = rewritten;
            // 托管模式（Global）同步更新中心仓 `<data_dir>/mcp/<file>.json`；否则按原生写回
            if matches!(scope, Scope::Global) && crate::managed::is_managed_enabled(paths) {
                crate::managed::upsert_managed_mcp(
                    paths,
                    settings.effective_auto_backup_limit(),
                    std::slice::from_ref(agent),
                    agent,
                    updated_entry.clone(),
                )?;
            } else {
                // upsert_mcp_server 按 auto_backup 设置自动写入滚动备份，保留 enabled/stash/extra_fields
                upsert_mcp_server(
                    paths,
                    settings.effective_auto_backup_limit(),
                    agent,
                    scope,
                    updated_entry.clone(),
                )?;
            }

            let installed_url = match &updated_entry.transport {
                McpTransport::Http { url, .. } | McpTransport::Sse { url, .. } => Some(url.clone()),
                _ => None,
            };
            let now = Utc::now();
            let _ = record_mcp_source(
                paths,
                McpSourceRecord {
                    scope_id: scope.stable_id(),
                    agent_id: agent.id.clone(),
                    server_name: entry.name.clone(),
                    source: source.clone(),
                    installed_version: status.latest_version.clone(),
                    installed_url: installed_url.clone(),
                    updated_at: now,
                },
            );
            // 托管模式下同步更新其他已绑定该中心 MCP 的 Agent 来源版本，防止同源项残留旧版提示
            if matches!(scope, Scope::Global) && crate::managed::is_managed_enabled(paths) {
                if let Ok(mstate) = crate::managed::load_managed_state(paths) {
                    if let Some(rec) = mstate.mcps.get(&entry.canonical_key()) {
                        for peer_aid in rec.agents.keys() {
                            if peer_aid == &agent.id {
                                continue;
                            }
                            let _ = record_mcp_source(
                                paths,
                                McpSourceRecord {
                                    scope_id: scope.stable_id(),
                                    agent_id: peer_aid.clone(),
                                    server_name: entry.name.clone(),
                                    source: source.clone(),
                                    installed_version: status.latest_version.clone(),
                                    installed_url: installed_url.clone(),
                                    updated_at: now,
                                },
                            );
                        }
                    }
                }
            }

            Ok(format!(
                "MCP '{}' 已安全升级至 {}（已保留全部 env/headers 与自动备份）",
                entry.name,
                status
                    .latest_version
                    .as_deref()
                    .or(status.new_remote_url.as_deref())
                    .unwrap_or("最新版")
            ))
        }
    }
}

async fn refresh_floating_mcp_cache(
    source: &McpSourceKind,
    settings: &AppSettings,
) -> Result<()> {
    let (program, args): (&str, Vec<String>) = match source {
        McpSourceKind::NpmPackage { package_name }
        | McpSourceKind::OfficialRegistry {
            package_runtime: Some(McpRuntimeKind::Npm),
            package_identifier: Some(package_name),
            ..
        } => (
            "npm",
            vec!["cache".into(), "add".into(), format!("{package_name}@latest")],
        ),
        McpSourceKind::PypiPackage { package_name }
        | McpSourceKind::OfficialRegistry {
            package_runtime: Some(McpRuntimeKind::Pypi),
            package_identifier: Some(package_name),
            ..
        } => (
            "uv",
            vec!["cache".into(), "clean".into(), package_name.clone()],
        ),
        McpSourceKind::DockerImage { image }
        | McpSourceKind::OfficialRegistry {
            package_runtime: Some(McpRuntimeKind::Oci),
            package_identifier: Some(image),
            ..
        } => ("docker", vec!["pull".into(), image.clone()]),
        _ => {
            return Err(CoreError::InvalidInput(
                "当前 MCP 类型不支持包缓存刷新".to_string(),
            ))
        }
    };

    let mut cmd = Command::new(program);
    if let Some(proxy) = resolve_subprocess_proxy(settings) {
        cmd.env("HTTPS_PROXY", &proxy).env("HTTP_PROXY", &proxy);
    }
    cmd.args(&args);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = tokio::time::timeout(std::time::Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| CoreError::CommandFailed(format!("{program} 刷新缓存超时 (60s)")))?
        .map_err(|e| CoreError::CommandFailed(format!("无法执行 {program}: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(CoreError::CommandFailed(format!(
            "{program} 执行失败: {}",
            stderr.trim()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn rewrites_npm_and_pypi_versions_while_preserving_secrets_and_extra_args() {
        let mut env = BTreeMap::new();
        env.insert("GITHUB_PERSONAL_ACCESS_TOKEN".into(), "ghp_secret123".into());
        let transport = McpTransport::Stdio {
            command: "npx".into(),
            args: vec![
                "-y".into(),
                "@modelcontextprotocol/server-github@1.0.0".into(),
                "--read-only".into(),
            ],
            env: env.clone(),
            cwd: Some("/work".into()),
        };

        let rewritten = rewrite_mcp_transport_version(
            &transport,
            &McpSourceKind::NpmPackage {
                package_name: "@modelcontextprotocol/server-github".into(),
            },
            Some("1.4.2"),
            None,
        )
        .unwrap();

        match rewritten {
            McpTransport::Stdio {
                command,
                args,
                env: out_env,
                cwd,
            } => {
                assert_eq!(command, "npx");
                assert_eq!(
                    args,
                    vec![
                        "-y",
                        "@modelcontextprotocol/server-github@1.4.2",
                        "--read-only"
                    ]
                );
                assert_eq!(out_env, env);
                assert_eq!(cwd.as_deref(), Some("/work"));
            }
            _ => panic!("expected stdio"),
        }

        // Remote HTTP 更新 URL 同时完整保留鉴权 Headers
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".into(), "Bearer tok_xyz".into());
        let http = McpTransport::Http {
            url: "https://old.example.com/mcp".into(),
            headers: headers.clone(),
        };
        let http_new = rewrite_mcp_transport_version(
            &http,
            &McpSourceKind::RemoteRegistry {
                registry_name: "com.example/mcp".into(),
            },
            Some("2.0.0"),
            Some("https://new.example.com/mcp"),
        )
        .unwrap();
        match http_new {
            McpTransport::Http {
                url,
                headers: out_h,
            } => {
                assert_eq!(url, "https://new.example.com/mcp");
                assert_eq!(out_h, headers);
            }
            _ => panic!("expected http"),
        }
    }
}
