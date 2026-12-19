use crate::error::{CoreError, Result};
use crate::model::{
    AppSettings, CustomSourceKind, CustomStoreSource, StoreSkillItem, StoreSkillPreview,
};
use crate::registry::http::{
    build_http_client, github_get_json, github_get_text_opt, read_cache, read_cache_stale,
    url_encode_component, write_cache,
};
use crate::skills::installer::{fetch_git_source_with_settings, parse_git_spec};
use crate::skills::scanner::parse_skill_markdown;
use crate::store::AppPaths;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;

const SKILLS_SEARCH_CACHE_TTL_SECS: i64 = 1800; // 30 分钟
const SKILL_PREVIEW_CACHE_TTL_SECS: i64 = 21600; // 6 小时
const CUSTOM_SOURCE_CACHE_TTL_SECS: i64 = 1800; // 30 分钟

/// Skills 商店聚合查询响应
#[derive(Debug, Clone, Default)]
pub struct SkillStoreResponse {
    pub items: Vec<StoreSkillItem>,
    pub warnings: Vec<String>,
    pub from_cache: bool,
}

type CuratedSkillRow<'a> = (
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
    &'a [&'a str],
);

/// 内置官方与社区高质量精选 Skills 目录（免搜索即展示，且支持离线兜底）
pub fn curated_skills() -> Vec<StoreSkillItem> {
    let entries: &[CuratedSkillRow<'_>] = &[
        (
            "pdf",
            "PDF Toolkit",
            "Extract text & tables, merge/split, fill forms and generate professional PDF documents.",
            "anthropics/skills",
            Some("skills/pdf"),
            &["documents", "official"],
        ),
        (
            "docx",
            "Word Documents (DOCX)",
            "Create, edit and analyze Word documents with tracked changes, comments and rich formatting.",
            "anthropics/skills",
            Some("skills/docx"),
            &["documents", "official"],
        ),
        (
            "xlsx",
            "Spreadsheets (XLSX)",
            "Build, analyze and modify Excel spreadsheets with formulas, charts and financial models.",
            "anthropics/skills",
            Some("skills/xlsx"),
            &["documents", "data", "official"],
        ),
        (
            "pptx",
            "Presentations (PPTX)",
            "Design, edit and structure PowerPoint slide decks with clean visual hierarchy.",
            "anthropics/skills",
            Some("skills/pptx"),
            &["documents", "design", "official"],
        ),
        (
            "frontend-design",
            "Frontend Design",
            "Craft distinctive, production-grade web interfaces and components that avoid generic aesthetics.",
            "anthropics/skills",
            Some("skills/frontend-design"),
            &["frontend", "design", "official"],
        ),
        (
            "mcp-builder",
            "MCP Server Builder",
            "Guide for creating high-quality Model Context Protocol (MCP) servers in TypeScript or Python.",
            "anthropics/skills",
            Some("skills/mcp-builder"),
            &["mcp", "backend", "official"],
        ),
        (
            "webapp-testing",
            "Webapp Testing (Playwright)",
            "Interact with and verify local web apps using Playwright screenshots, assertions and logs.",
            "anthropics/skills",
            Some("skills/webapp-testing"),
            &["testing", "frontend", "official"],
        ),
        (
            "skill-creator",
            "Skill Creator",
            "Author, structure and package new reusable SKILL.md agent skills with best practices.",
            "anthropics/skills",
            Some("skills/skill-creator"),
            &["meta", "official"],
        ),
        (
            "doc-coauthoring",
            "Doc Co-Authoring",
            "Structured workflow for collaboratively drafting technical specs, RFCs and proposals.",
            "anthropics/skills",
            Some("skills/doc-coauthoring"),
            &["writing", "official"],
        ),
        (
            "algorithmic-art",
            "Algorithmic Art (p5.js)",
            "Create original generative and algorithmic artwork with seeded randomness in p5.js.",
            "anthropics/skills",
            Some("skills/algorithmic-art"),
            &["creative", "official"],
        ),
        (
            "vercel-react-best-practices",
            "React & Next.js Best Practices",
            "Performance optimization guidelines for React and Next.js applications from Vercel Engineering.",
            "vercel-labs/agent-skills",
            Some("skills/react-best-practices"),
            &["frontend", "react", "vercel"],
        ),
        (
            "web-design-guidelines",
            "Web Design Guidelines",
            "Audit web interfaces for accessibility, visual polish, interaction states and UX guidelines.",
            "vercel-labs/agent-skills",
            Some("skills/web-design-guidelines"),
            &["frontend", "design", "vercel"],
        ),
        (
            "impeccable",
            "Impeccable UI Polish",
            "Design, critique, harden and elevate frontend interfaces with crisp hierarchy and typography.",
            "pbakaus/impeccable",
            Some(".agents/skills/impeccable"),
            &["frontend", "design"],
        ),
        (
            "systematic-debugging",
            "Systematic Debugging",
            "Hypothesis-driven root-cause debugging methodology before touching production code.",
            "obra/superpowers",
            Some("skills/systematic-debugging"),
            &["debugging", "engineering"],
        ),
        (
            "test-driven-development",
            "Test-Driven Development",
            "Disciplined red-green-refactor workflow for building reliable, regression-safe features.",
            "obra/superpowers",
            Some("skills/test-driven-development"),
            &["testing", "engineering"],
        ),
        (
            "brainstorming",
            "Design Brainstorming",
            "Explore design alternatives, constraints and trade-offs collaboratively before implementation.",
            "obra/superpowers",
            Some("skills/brainstorming"),
            &["planning", "engineering"],
        ),
    ];

    entries
        .iter()
        .map(|(dir, name, desc, repo, subpath, tags)| {
            let sub = subpath.map(|s| s.to_string());
            let git_url = match &sub {
                Some(sp) => format!("https://github.com/{repo}/tree/main/{sp}"),
                None => format!("https://github.com/{repo}.git"),
            };
            let homepage_url = Some(match &sub {
                Some(sp) => format!("https://github.com/{repo}/tree/main/{sp}"),
                None => format!("https://github.com/{repo}"),
            });
            StoreSkillItem {
                id: format!("{repo}/{dir}"),
                dir_name: (*dir).to_string(),
                name: (*name).to_string(),
                description: (*desc).to_string(),
                repo: (*repo).to_string(),
                branch: Some("main".to_string()),
                subpath: sub,
                git_url,
                skill_md_url: None,
                installs: None,
                source_id: "curated".to_string(),
                source_label: "精选推荐".to_string(),
                tags: tags.iter().map(|t| (*t).to_string()).collect(),
                homepage_url,
            }
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct SkillsShSearchResp {
    #[serde(default)]
    skills: Vec<SkillsShEntry>,
}

#[derive(Debug, Deserialize)]
struct SkillsShEntry {
    id: String,
    source: String,
    #[serde(rename = "skillId")]
    skill_id: String,
    name: String,
    #[serde(default)]
    installs: Option<u64>,
}

async fn fetch_skills_sh_single(
    client: &reqwest::Client,
    q: &str,
    limit: usize,
) -> Result<Vec<StoreSkillItem>> {
    let url = format!(
        "https://skills.sh/api/search?q={}&limit={limit}",
        url_encode_component(q)
    );
    let resp = client.get(&url).send().await?;
    if !resp.status().is_success() {
        return Err(CoreError::CommandFailed(format!(
            "skills.sh HTTP {}",
            resp.status()
        )));
    }
    let parsed: SkillsShSearchResp = resp.json().await?;
    let mut items: Vec<StoreSkillItem> = parsed
        .skills
        .into_iter()
        .map(|entry| {
            let dir_name = sanitize_dir_name(&entry.skill_id, &entry.name);
            let git_url = format!("https://github.com/{}.git", entry.source);
            let homepage_url = Some(format!("https://skills.sh/{}", entry.id));
            StoreSkillItem {
                id: entry.id,
                dir_name,
                name: entry.name,
                description: String::new(),
                repo: entry.source,
                branch: None,
                subpath: None,
                git_url,
                skill_md_url: None,
                installs: entry.installs,
                source_id: "skills.sh".to_string(),
                source_label: "skills.sh".to_string(),
                tags: vec!["community".to_string()],
                homepage_url,
            }
        })
        .collect();
    items.sort_by(|a, b| {
        b.installs
            .unwrap_or(0)
            .cmp(&a.installs.unwrap_or(0))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    Ok(items)
}

async fn fetch_skills_sh(
    paths: &AppPaths,
    settings: &AppSettings,
    query: &str,
    limit: usize,
    force_refresh: bool,
) -> Result<(Vec<StoreSkillItem>, bool)> {
    let trimmed = query.trim();
    let is_browse = trimmed.is_empty();
    let cache_key = if is_browse {
        format!("v2:browse_popular:{limit}")
    } else {
        format!("v2:q:{}:{limit}", trimmed.to_ascii_lowercase())
    };

    if !force_refresh {
        if let Some(cached) = read_cache::<Vec<StoreSkillItem>>(
            paths,
            "skills_sh",
            &cache_key,
            SKILLS_SEARCH_CACHE_TTL_SECS,
        ) {
            return Ok((cached, true));
        }
    }

    let client = build_http_client(settings, 18)?;

    let items: Vec<StoreSkillItem> = if is_browse {
        // 无搜索词时并发拉取多个高频领域热词并按安装量去重汇聚，一次性呈现 250+ 热门社区 Skills
        let topics = [
            "agent", "code", "design", "react", "test", "api", "git", "doc", "ai", "web",
        ];
        let mut handles = Vec::with_capacity(topics.len());
        for topic in topics {
            let cli = client.clone();
            handles.push(tokio::spawn(async move {
                fetch_skills_sh_single(&cli, topic, 50).await
            }));
        }
        let mut results = Vec::with_capacity(handles.len());
        for h in handles {
            match h.await {
                Ok(res) => results.push(res),
                Err(e) => results.push(Err(CoreError::CommandFailed(e.to_string()))),
            }
        }

        let mut dedup: HashMap<String, StoreSkillItem> = HashMap::new();
        let mut last_err: Option<CoreError> = None;
        let mut any_ok = false;

        for res in results {
            match res {
                Ok(list) => {
                    any_ok = true;
                    for it in list {
                        let k = format!(
                            "{}::{}",
                            it.repo.to_ascii_lowercase(),
                            it.dir_name.to_ascii_lowercase()
                        );
                        dedup
                            .entry(k)
                            .and_modify(|cur| {
                                if it.installs.unwrap_or(0) > cur.installs.unwrap_or(0) {
                                    cur.installs = it.installs;
                                }
                            })
                            .or_insert(it);
                    }
                }
                Err(e) => last_err = Some(e),
            }
        }

        if !any_ok {
            if let Some(stale) =
                read_cache_stale::<Vec<StoreSkillItem>>(paths, "skills_sh", &cache_key)
            {
                return Ok((stale, true));
            }
            return Err(last_err.unwrap_or_else(|| {
                CoreError::CommandFailed("skills.sh 在线搜索不可用".to_string())
            }));
        }

        let mut all: Vec<StoreSkillItem> = dedup.into_values().collect();
        all.sort_by(|a, b| {
            b.installs
                .unwrap_or(0)
                .cmp(&a.installs.unwrap_or(0))
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        all
    } else {
        // 单字符搜索 skills.sh 会返回 400，短词回退浏览列表后本地过滤
        if trimmed.chars().count() < 2 {
            let mut all = fetch_skills_sh_single(&client, "agent", 50).await?;
            let q_low = trimmed.to_ascii_lowercase();
            all.retain(|it| {
                it.name.to_ascii_lowercase().contains(&q_low)
                    || it.dir_name.to_ascii_lowercase().contains(&q_low)
                    || it.repo.to_ascii_lowercase().contains(&q_low)
            });
            all
        } else {
            match fetch_skills_sh_single(&client, trimmed, limit).await {
                Ok(list) => list,
                Err(e) => {
                    if let Some(stale) =
                        read_cache_stale::<Vec<StoreSkillItem>>(paths, "skills_sh", &cache_key)
                    {
                        return Ok((stale, true));
                    }
                    return Err(e);
                }
            }
        }
    };

    write_cache(paths, "skills_sh", &cache_key, &items);
    Ok((items, false))
}

fn sanitize_dir_name(raw: &str, fallback: &str) -> String {
    let pick = if raw.trim().is_empty() { fallback } else { raw };
    let cleaned: String = pick
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(pick)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "skill".to_string()
    } else {
        cleaned
    }
}

#[derive(Debug, Deserialize)]
struct GithubTreeResp {
    #[serde(default)]
    tree: Vec<GithubTreeNode>,
}

#[derive(Debug, Deserialize)]
struct GithubTreeNode {
    path: String,
    #[serde(rename = "type")]
    node_type: String,
}

#[derive(Debug, Deserialize)]
struct GithubRepoMeta {
    default_branch: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CustomSkillFeedItem {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    dir_name: Option<String>,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    repo: Option<String>,
    #[serde(default)]
    git_url: Option<String>,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    subpath: Option<String>,
    #[serde(default)]
    skill_md_url: Option<String>,
    #[serde(default)]
    homepage_url: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum CustomSkillFeedDoc {
    Wrapped { skills: Vec<CustomSkillFeedItem> },
    List(Vec<CustomSkillFeedItem>),
}

async fn fetch_custom_skill_source(
    paths: &AppPaths,
    settings: &AppSettings,
    source: &CustomStoreSource,
    force_refresh: bool,
) -> Result<Vec<StoreSkillItem>> {
    let cache_key = format!("custom_skill:{}:{}", source.id, source.location);
    if !force_refresh {
        if let Some(cached) = read_cache::<Vec<StoreSkillItem>>(
            paths,
            "custom_skills",
            &cache_key,
            CUSTOM_SOURCE_CACHE_TTL_SECS,
        ) {
            return Ok(cached);
        }
    }

    let items = match source.kind {
        CustomSourceKind::GithubRepo => {
            fetch_custom_github_repo_skills(settings, source).await?
        }
        CustomSourceKind::JsonFeed => {
            fetch_custom_json_skill_feed(settings, source).await?
        }
    };

    write_cache(paths, "custom_skills", &cache_key, &items);
    Ok(items)
}

async fn fetch_custom_github_repo_skills(
    settings: &AppSettings,
    source: &CustomStoreSource,
) -> Result<Vec<StoreSkillItem>> {
    let spec = parse_git_spec(&source.location)?;
    let source_id = format!("custom:{}", source.id);

    if let Some((owner, repo)) = &spec.github_owner_repo {
        let client = build_http_client(settings, 20)?;
        let branch = match &spec.branch {
            Some(b) => b.clone(),
            None => {
                let meta_url = format!("https://api.github.com/repos/{owner}/{repo}");
                github_get_json::<GithubRepoMeta>(&client, settings, &meta_url)
                    .await
                    .ok()
                    .and_then(|m| m.default_branch)
                    .unwrap_or_else(|| "main".to_string())
            }
        };

        let tree_url = format!(
            "https://api.github.com/repos/{owner}/{repo}/git/trees/{}?recursive=1",
            url_encode_component(&branch)
        );
        if let Ok(tree) = github_get_json::<GithubTreeResp>(&client, settings, &tree_url).await {
            let prefix = spec
                .subpath
                .as_deref()
                .map(|s| s.trim_matches('/'))
                .filter(|s| !s.is_empty());

            let mut out = Vec::new();
            let mut seen_dirs = std::collections::HashSet::new();

            for node in tree.tree {
                if node.node_type != "blob" {
                    continue;
                }
                let is_skill_md = node.path == "SKILL.md" || node.path.ends_with("/SKILL.md");
                if !is_skill_md {
                    continue;
                }
                if let Some(p) = prefix {
                    if node.path != format!("{p}/SKILL.md")
                        && !node.path.starts_with(&format!("{p}/"))
                    {
                        continue;
                    }
                }
                let skill_subpath = node
                    .path
                    .strip_suffix("/SKILL.md")
                    .map(|s| s.to_string());
                // 过滤明显嵌套在隐藏目录内的重复副本
                if let Some(sp) = &skill_subpath {
                    if sp.split('/').any(|seg| seg.starts_with('.')) {
                        continue;
                    }
                }
                let dir_name = skill_subpath
                    .as_deref()
                    .and_then(|sp| sp.rsplit('/').next())
                    .unwrap_or(repo.as_str())
                    .to_string();
                if !seen_dirs.insert(dir_name.to_ascii_lowercase()) {
                    continue;
                }
                let raw_md_url = format!(
                    "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{}",
                    node.path
                );
                let git_url = match &skill_subpath {
                    Some(sp) => format!("https://github.com/{owner}/{repo}/tree/{branch}/{sp}"),
                    None => format!("https://github.com/{owner}/{repo}.git"),
                };
                out.push(StoreSkillItem {
                    id: format!("{owner}/{repo}/{dir_name}"),
                    dir_name: dir_name.clone(),
                    name: dir_name,
                    description: format!("来自自定义仓库 {owner}/{repo}"),
                    repo: format!("{owner}/{repo}"),
                    branch: Some(branch.clone()),
                    subpath: skill_subpath.clone(),
                    git_url,
                    skill_md_url: Some(raw_md_url),
                    installs: None,
                    source_id: source_id.clone(),
                    source_label: source.name.clone(),
                    tags: vec!["custom".to_string()],
                    homepage_url: Some(format!("https://github.com/{owner}/{repo}")),
                });
            }
            if !out.is_empty() {
                out.sort_by_key(|a| a.dir_name.to_ascii_lowercase());
                return Ok(out);
            }
        }
    }

    // 回退：直接通过系统 git / Archive 拉取并扫描
    let bundle = fetch_git_source_with_settings(&source.location, settings).await?;
    let mut out = Vec::new();
    for cand in bundle.candidates {
        let subpath = if cand.rel_path == "." {
            spec.subpath.clone()
        } else {
            match &spec.subpath {
                Some(base) => Some(format!("{}/{}", base.trim_end_matches('/'), cand.rel_path)),
                None => Some(cand.rel_path.clone()),
            }
        };
        let repo_label = spec
            .github_owner_repo
            .as_ref()
            .map(|(o, r)| format!("{o}/{r}"))
            .unwrap_or_else(|| source.location.clone());
        out.push(StoreSkillItem {
            id: format!("{source_id}/{}", cand.dir_name),
            dir_name: cand.dir_name,
            name: cand.display_name,
            description: cand.description,
            repo: repo_label,
            branch: spec.branch.clone(),
            subpath,
            git_url: spec.clone_url.clone(),
            skill_md_url: None,
            installs: None,
            source_id: source_id.clone(),
            source_label: source.name.clone(),
            tags: vec!["custom".to_string()],
            homepage_url: None,
        });
    }
    Ok(out)
}

async fn fetch_custom_json_skill_feed(
    settings: &AppSettings,
    source: &CustomStoreSource,
) -> Result<Vec<StoreSkillItem>> {
    let raw = if source.location.starts_with("http://") || source.location.starts_with("https://") {
        let client = build_http_client(settings, 20)?;
        let resp = client.get(&source.location).send().await?;
        if !resp.status().is_success() {
            return Err(CoreError::CommandFailed(format!(
                "自定义源 '{}' HTTP {}",
                source.name,
                resp.status()
            )));
        }
        resp.text().await?
    } else {
        fs::read_to_string(&source.location)
            .map_err(|e| CoreError::io(&source.location, e))?
    };

    let doc: CustomSkillFeedDoc = serde_json::from_str(&raw)?;
    let list = match doc {
        CustomSkillFeedDoc::Wrapped { skills } => skills,
        CustomSkillFeedDoc::List(v) => v,
    };

    let source_id = format!("custom:{}", source.id);
    let mut out = Vec::new();
    for entry in list {
        let dir_name = entry
            .dir_name
            .unwrap_or_else(|| sanitize_dir_name(&entry.name, "skill"));
        let repo = entry
            .repo
            .clone()
            .or_else(|| entry.git_url.clone())
            .unwrap_or_else(|| source.name.clone());
        let git_url = entry.git_url.unwrap_or_else(|| {
            if repo.contains("://") || repo.starts_with("git@") {
                repo.clone()
            } else {
                format!("https://github.com/{repo}.git")
            }
        });
        out.push(StoreSkillItem {
            id: entry.id.unwrap_or_else(|| format!("{source_id}/{dir_name}")),
            dir_name,
            name: entry.name,
            description: entry.description,
            repo,
            branch: entry.branch,
            subpath: entry.subpath,
            git_url,
            skill_md_url: entry.skill_md_url,
            installs: None,
            source_id: source_id.clone(),
            source_label: source.name.clone(),
            tags: entry.tags,
            homepage_url: entry.homepage_url,
        });
    }
    Ok(out)
}

/// 聚合查询 Skills 商店（skills.sh + 内置精选 + 已启用的自定义源）
pub async fn query_skills_store(
    paths: &AppPaths,
    settings: &AppSettings,
    query: &str,
    source_filter: Option<&str>,
    force_refresh: bool,
) -> SkillStoreResponse {
    let q = query.trim();
    let q_lower = q.to_ascii_lowercase();
    let mut response = SkillStoreResponse::default();
    let mut merged: HashMap<String, StoreSkillItem> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    let include_curated = source_filter.is_none() || source_filter == Some("curated");
    let include_skills_sh = source_filter.is_none() || source_filter == Some("skills.sh");

    if include_curated {
        for item in curated_skills() {
            if q_lower.is_empty()
                || item.name.to_ascii_lowercase().contains(&q_lower)
                || item.dir_name.to_ascii_lowercase().contains(&q_lower)
                || item.description.to_ascii_lowercase().contains(&q_lower)
                || item.repo.to_ascii_lowercase().contains(&q_lower)
                || item
                    .tags
                    .iter()
                    .any(|t| t.to_ascii_lowercase().contains(&q_lower))
            {
                let key = format!(
                    "{}::{}",
                    item.repo.to_ascii_lowercase(),
                    item.dir_name.to_ascii_lowercase()
                );
                order.push(key.clone());
                merged.insert(key, item);
            }
        }
    }

    if include_skills_sh {
        match fetch_skills_sh(paths, settings, q, 80, force_refresh).await {
            Ok((items, cached)) => {
                response.from_cache = response.from_cache || cached;
                for item in items {
                    let key = format!(
                        "{}::{}",
                        item.repo.to_ascii_lowercase(),
                        item.dir_name.to_ascii_lowercase()
                    );
                    if let Some(existing) = merged.get_mut(&key) {
                        if item.installs.unwrap_or(0) > existing.installs.unwrap_or(0) {
                            existing.installs = item.installs;
                        }
                        if existing.homepage_url.is_none() {
                            existing.homepage_url = item.homepage_url;
                        }
                    } else {
                        order.push(key.clone());
                        merged.insert(key, item);
                    }
                }
            }
            Err(e) => {
                response
                    .warnings
                    .push(format!("skills.sh 在线搜索暂时不可用（已展示本地精选/缓存）: {e}"));
            }
        }
    }

    for src in settings.custom_skill_sources.iter().filter(|s| s.enabled) {
        let sid = format!("custom:{}", src.id);
        if let Some(f) = source_filter {
            if f != sid {
                continue;
            }
        }
        match fetch_custom_skill_source(paths, settings, src, force_refresh).await {
            Ok(items) => {
                for item in items {
                    if q_lower.is_empty()
                        || item.name.to_ascii_lowercase().contains(&q_lower)
                        || item.dir_name.to_ascii_lowercase().contains(&q_lower)
                        || item.description.to_ascii_lowercase().contains(&q_lower)
                        || item.repo.to_ascii_lowercase().contains(&q_lower)
                    {
                        let key = format!(
                            "{}::{}",
                            item.repo.to_ascii_lowercase(),
                            item.dir_name.to_ascii_lowercase()
                        );
                        if let std::collections::hash_map::Entry::Vacant(e) = merged.entry(key) {
                            order.push(e.key().clone());
                            e.insert(item);
                        }
                    }
                }
            }
            Err(e) => {
                response
                    .warnings
                    .push(format!("自定义 Skill 源 '{}' 加载失败: {e}", src.name));
            }
        }
    }

    let mut items: Vec<StoreSkillItem> = order
        .into_iter()
        .filter_map(|k| merged.remove(&k))
        .collect();

    // 若部分精选/自定义条目缺少下载量，尝试从本地已缓存的 skills.sh 热门榜回填下载数，保证全来源排序一致
    if items.iter().any(|it| it.installs.is_none()) {
        if let Some(cached_popular) =
            read_cache_stale::<Vec<StoreSkillItem>>(paths, "skills_sh", "v2:browse_popular:80")
        {
            let installs_map: HashMap<String, u64> = cached_popular
                .into_iter()
                .filter_map(|it| {
                    let cnt = it.installs?;
                    let key = format!(
                        "{}::{}",
                        it.repo.to_ascii_lowercase(),
                        it.dir_name.to_ascii_lowercase()
                    );
                    Some((key, cnt))
                })
                .collect();
            for item in &mut items {
                if item.installs.is_none() {
                    let key = format!(
                        "{}::{}",
                        item.repo.to_ascii_lowercase(),
                        item.dir_name.to_ascii_lowercase()
                    );
                    if let Some(cnt) = installs_map.get(&key).copied() {
                        item.installs = Some(cnt);
                    }
                }
            }
        }
    }

    // 统一严格按下载量（installs）降序排列，下载量相同时精选优先、再按名称字母序
    sort_skill_store_items(&mut items);

    response.items = items;
    response
}

/// 按下载量（installs）降序排序 Skills 商店条目
pub fn sort_skill_store_items(items: &mut [StoreSkillItem]) {
    items.sort_by(|a, b| {
        let a_curated = a.source_id == "curated";
        let b_curated = b.source_id == "curated";
        b.installs
            .unwrap_or(0)
            .cmp(&a.installs.unwrap_or(0))
            .then_with(|| b_curated.cmp(&a_curated))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
}

/// 推导 Skill 目录名候选别名（如 `vercel-labs/agent-skills` 下的 `vercel-react-best-practices`
/// 在仓库中常见去掉组织前缀后的 `react-best-practices`）
pub fn derive_skill_dir_aliases(owner: &str, dir_name: &str) -> Vec<String> {
    let mut aliases = Vec::new();
    let push_unique = |list: &mut Vec<String>, val: String| {
        let trimmed = val.trim().trim_matches('/').to_string();
        if !trimmed.is_empty() && !list.iter().any(|x| x.eq_ignore_ascii_case(&trimmed)) {
            list.push(trimmed);
        }
    };

    push_unique(&mut aliases, dir_name.to_string());

    let dir_low = dir_name.to_ascii_lowercase();
    let owner_low = owner.to_ascii_lowercase();
    let mut prefixes: Vec<String> = vec![owner_low.clone()];
    if let Some(head) = owner_low.split('-').next() {
        if head.len() >= 2 && head != owner_low {
            prefixes.push(head.to_string());
        }
    }
    if let Some(singular) = owner_low.strip_suffix('s') {
        if singular.len() >= 3 {
            prefixes.push(singular.to_string());
        }
    }

    for p in prefixes {
        let pat = format!("{p}-");
        if dir_low.starts_with(&pat) && dir_name.len() > pat.len() {
            push_unique(&mut aliases, dir_name[pat.len()..].to_string());
        }
    }

    aliases
}

/// 在 GitHub 递归目录树中按优先级定位最匹配的 SKILL.md 路径（全小写安全匹配，优先非隐藏目录）
fn pick_skill_md_from_tree<'a>(
    tree: &'a [GithubTreeNode],
    aliases: &[String],
) -> Option<&'a str> {
    let mut skill_blobs: Vec<&str> = tree
        .iter()
        .filter(|n| {
            if n.node_type != "blob" {
                return false;
            }
            let low = n.path.to_ascii_lowercase();
            low == "skill.md" || low.ends_with("/skill.md")
        })
        .map(|n| n.path.as_str())
        .collect();

    if skill_blobs.is_empty() {
        return None;
    }

    let is_hidden = |p: &str| p.split('/').any(|seg| seg.starts_with('.'));
    // 非隐藏目录优先、路径层级更浅优先、最后字典序稳定排序
    skill_blobs.sort_by(|a, b| {
        is_hidden(a)
            .cmp(&is_hidden(b))
            .then_with(|| a.matches('/').count().cmp(&b.matches('/').count()))
            .then_with(|| a.cmp(b))
    });

    let aliases_low: Vec<String> = aliases.iter().map(|a| a.to_ascii_lowercase()).collect();

    // 1. 精确目录名匹配（支持主目录名与去组织前缀别名）
    for alias in &aliases_low {
        let suffix = format!("/{alias}/skill.md");
        let direct = format!("{alias}/skill.md");
        if let Some(hit) = skill_blobs.iter().find(|p| {
            let low = p.to_ascii_lowercase();
            low.ends_with(&suffix) || low == direct
        }) {
            return Some(*hit);
        }
    }

    // 2. 模糊父目录包含匹配（处理带后缀或简写命名的仓库子目录）
    for alias in &aliases_low {
        if alias.len() < 4 {
            continue;
        }
        if let Some(hit) = skill_blobs.iter().find(|p| {
            let low = p.to_ascii_lowercase();
            let parent = low
                .strip_suffix("/skill.md")
                .and_then(|s| s.rsplit('/').next())
                .unwrap_or("");
            !parent.is_empty() && (parent.contains(alias) || alias.contains(parent))
        }) {
            return Some(*hit);
        }
    }

    // 3. 仓库根目录 SKILL.md
    if let Some(root) = skill_blobs
        .iter()
        .find(|p| p.eq_ignore_ascii_case("skill.md"))
    {
        return Some(*root);
    }

    // 4. 若仓库内去重后仅存在同一个 Skill 目录（如 .agents/.claude 多端镜像副本），直接命中首选副本
    let distinct_parents: std::collections::HashSet<String> = skill_blobs
        .iter()
        .map(|p| {
            p.to_ascii_lowercase()
                .strip_suffix("/skill.md")
                .and_then(|s| s.rsplit('/').next())
                .unwrap_or("")
                .to_string()
        })
        .collect();
    if distinct_parents.len() == 1 {
        return skill_blobs.first().copied();
    }

    None
}

fn strip_skill_md_suffix(path: &str) -> Option<String> {
    let trimmed = path.trim_matches('/');
    if trimmed.eq_ignore_ascii_case("skill.md") {
        return None;
    }
    let idx = trimmed.rfind('/')?;
    let file = &trimmed[idx + 1..];
    if file.eq_ignore_ascii_case("skill.md") {
        Some(trimmed[..idx].to_string())
    } else {
        None
    }
}

/// 轻量在线拉取商店 Skill 的 SKILL.md 预览（不克隆整库，支持缓存与系统代理）
pub async fn fetch_skill_preview(
    paths: &AppPaths,
    settings: &AppSettings,
    item: &StoreSkillItem,
    force_refresh: bool,
) -> Result<StoreSkillPreview> {
    let cache_key = format!("preview:{}:{}", item.repo, item.dir_name);
    if !force_refresh {
        if let Some(cached) = read_cache::<StoreSkillPreview>(
            paths,
            "skill_preview",
            &cache_key,
            SKILL_PREVIEW_CACHE_TTL_SECS,
        ) {
            return Ok(cached);
        }
    }

    let client = build_http_client(settings, 12)?;
    let mut last_network_err: Option<String> = None;

    // 1. 优先尝试条目自带的直链 SKILL.md URL
    if let Some(direct_url) = &item.skill_md_url {
        match github_get_text_opt(&client, settings, direct_url).await {
            Ok(Some(md)) if !md.trim().is_empty() => {
                let (display_name, description) = parse_skill_markdown(&md, &item.dir_name);
                let preview = StoreSkillPreview {
                    item_id: item.id.clone(),
                    resolved_branch: item.branch.clone(),
                    resolved_subpath: item.subpath.clone(),
                    display_name,
                    description,
                    markdown: md,
                };
                write_cache(paths, "skill_preview", &cache_key, &preview);
                return Ok(preview);
            }
            Ok(_) => {}
            Err(e) => last_network_err = Some(e.to_string()),
        }
    }

    // 2. 尝试解析 GitHub owner/repo，并按常见目录布局直拉 raw.githubusercontent.com
    let spec = match parse_git_spec(&item.git_url).or_else(|_| parse_git_spec(&item.repo)) {
        Ok(s) => s,
        Err(_) => {
            if let Some(stale) =
                read_cache_stale::<StoreSkillPreview>(paths, "skill_preview", &cache_key)
            {
                return Ok(stale);
            }
            return Err(CoreError::CommandFailed(format!(
                "条目 '{}' ({}) 未指向可在线预览的 GitHub 仓库，可点击「源码仓库」查看详情",
                item.name, item.repo
            )));
        }
    };

    if let Some((owner, repo)) = &spec.github_owner_repo {
        let branches: Vec<String> = match item.branch.as_deref().or(spec.branch.as_deref()) {
            Some(b) => vec![b.to_string()],
            None => vec!["main".to_string(), "master".to_string()],
        };
        let aliases = derive_skill_dir_aliases(owner, &item.dir_name);

        let mut candidate_paths: Vec<Option<String>> = Vec::new();
        if let Some(sub) = item.subpath.as_deref().or(spec.subpath.as_deref()) {
            let clean = sub.trim_matches('/');
            if !clean.is_empty() {
                candidate_paths.push(Some(clean.to_string()));
            }
        }
        for alias in &aliases {
            for pat in [
                format!("skills/{alias}"),
                alias.clone(),
                format!(".agents/skills/{alias}"),
                format!(".claude/skills/{alias}"),
                format!("plugins/{alias}/skills/{alias}"),
            ] {
                if !candidate_paths
                    .iter()
                    .any(|p| p.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&pat)))
                {
                    candidate_paths.push(Some(pat));
                }
            }
        }
        candidate_paths.push(None); // 仓库根 SKILL.md

        'probe: for br in &branches {
            for sub in &candidate_paths {
                let url = match sub {
                    Some(sp) if !sp.is_empty() => format!(
                        "https://raw.githubusercontent.com/{owner}/{repo}/{br}/{sp}/SKILL.md"
                    ),
                    _ => format!("https://raw.githubusercontent.com/{owner}/{repo}/{br}/SKILL.md"),
                };
                match github_get_text_opt(&client, settings, &url).await {
                    Ok(Some(md)) if !md.trim().is_empty() => {
                        let (display_name, description) = parse_skill_markdown(&md, &item.dir_name);
                        let preview = StoreSkillPreview {
                            item_id: item.id.clone(),
                            resolved_branch: Some(br.clone()),
                            resolved_subpath: sub.clone(),
                            display_name,
                            description,
                            markdown: md,
                        };
                        write_cache(paths, "skill_preview", &cache_key, &preview);
                        return Ok(preview);
                    }
                    Ok(_) => {} // 404 或空文件，继续尝试下一个候选路径
                    Err(e) => {
                        // 连接/超时/代理等非 404 网络异常立刻快速失败，避免 10+ 次串行超时等待
                        last_network_err = Some(e.to_string());
                        break 'probe;
                    }
                }
            }
        }

        // 若 raw.githubusercontent.com 遇到网络/代理不通，直接反馈明确网络提示，不再继续盲试 GitHub API
        if let Some(net_err) = &last_network_err {
            if let Some(stale) =
                read_cache_stale::<StoreSkillPreview>(paths, "skill_preview", &cache_key)
            {
                return Ok(stale);
            }
            return Err(CoreError::CommandFailed(format!(
                "无法连接 GitHub 拉取 SKILL.md 预览（请检查网络或「设置 → 网络与更新」代理配置）: {net_err}"
            )));
        }

        // 3. 常见路径均 404 时，用 GitHub 递归目录树 API 精准定位 SKILL.md
        let mut tree_branches: Vec<String> = Vec::new();
        if let Some(b) = item.branch.as_deref().or(spec.branch.as_deref()) {
            tree_branches.push(b.to_string());
        } else {
            let meta_url = format!("https://api.github.com/repos/{owner}/{repo}");
            if let Ok(meta) = github_get_json::<GithubRepoMeta>(&client, settings, &meta_url).await {
                if let Some(def) = meta.default_branch.filter(|s| !s.trim().is_empty()) {
                    tree_branches.push(def);
                }
            }
            for fallback in ["main", "master"] {
                if !tree_branches.iter().any(|b| b == fallback) {
                    tree_branches.push(fallback.to_string());
                }
            }
        }

        for tree_br in tree_branches {
            let tree_url = format!(
                "https://api.github.com/repos/{owner}/{repo}/git/trees/{}?recursive=1",
                url_encode_component(&tree_br)
            );
            match github_get_json::<GithubTreeResp>(&client, settings, &tree_url).await {
                Ok(tree) => {
                    if let Some(matched_path) = pick_skill_md_from_tree(&tree.tree, &aliases) {
                        let raw_url = format!(
                            "https://raw.githubusercontent.com/{owner}/{repo}/{tree_br}/{matched_path}"
                        );
                        if let Ok(Some(md)) = github_get_text_opt(&client, settings, &raw_url).await
                        {
                            if !md.trim().is_empty() {
                                let resolved_sub = strip_skill_md_suffix(matched_path);
                                let (display_name, description) =
                                    parse_skill_markdown(&md, &item.dir_name);
                                let preview = StoreSkillPreview {
                                    item_id: item.id.clone(),
                                    resolved_branch: Some(tree_br),
                                    resolved_subpath: resolved_sub,
                                    display_name,
                                    description,
                                    markdown: md,
                                };
                                write_cache(paths, "skill_preview", &cache_key, &preview);
                                return Ok(preview);
                            }
                        }
                    }
                    break;
                }
                Err(e) => {
                    let msg = e.to_string();
                    if msg.contains("速率受限") || msg.contains("rate limit") {
                        last_network_err = Some(msg);
                        break;
                    }
                }
            }
        }
    }

    if let Some(stale) = read_cache_stale::<StoreSkillPreview>(paths, "skill_preview", &cache_key) {
        return Ok(stale);
    }

    if let Some(err) = last_network_err {
        return Err(CoreError::CommandFailed(format!(
            "在线预览 {} 失败：{err}",
            item.repo
        )));
    }

    Err(CoreError::CommandFailed(format!(
        "未能在线定位 {} 中 '{}' 对应的 SKILL.md（仍可直接点击下载/安装拉取仓库扫描）",
        item.repo, item.dir_name
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curated_catalog_is_valid_and_parses_custom_json_feed() {
        let curated = curated_skills();
        assert!(curated.len() >= 10);
        assert!(curated.iter().any(|s| s.dir_name == "pdf"));
        assert!(curated.iter().all(|s| !s.git_url.is_empty()));

        let temp = tempfile::tempdir().unwrap();
        let feed_file = temp.path().join("skills-feed.json");
        fs::write(
            &feed_file,
            r#"{
              "skills": [
                {
                  "name": "Team Reviewer",
                  "dir_name": "team-reviewer",
                  "description": "Internal code review rules",
                  "repo": "acme/team-skills",
                  "subpath": "skills/team-reviewer",
                  "tags": ["internal"]
                }
              ]
            }"#,
        )
        .unwrap();

        let rt = tokio::runtime::Runtime::new().unwrap();
        let src = CustomStoreSource {
            id: "acme".into(),
            name: "Acme Feed".into(),
            kind: CustomSourceKind::JsonFeed,
            location: feed_file.display().to_string(),
            enabled: true,
        };
        let items = rt
            .block_on(fetch_custom_json_skill_feed(&AppSettings::default(), &src))
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].dir_name, "team-reviewer");
        assert_eq!(items[0].git_url, "https://github.com/acme/team-skills.git");
    }

    #[test]
    fn derives_aliases_and_picks_skill_md_case_insensitively() {
        let aliases = derive_skill_dir_aliases("vercel-labs", "vercel-react-best-practices");
        assert!(aliases.iter().any(|a| a == "vercel-react-best-practices"));
        assert!(aliases.iter().any(|a| a == "react-best-practices"));

        let tree = vec![
            GithubTreeNode {
                path: ".claude/skills/react-best-practices/SKILL.md".into(),
                node_type: "blob".into(),
            },
            GithubTreeNode {
                path: "skills/react-best-practices/SKILL.md".into(),
                node_type: "blob".into(),
            },
            GithubTreeNode {
                path: "skills/web-design-guidelines/SKILL.md".into(),
                node_type: "blob".into(),
            },
        ];
        // 应优先命中非隐藏路径 skills/react-best-practices/SKILL.md（修复原大写 SKILL.md 永不匹配 bug）
        assert_eq!(
            pick_skill_md_from_tree(&tree, &aliases),
            Some("skills/react-best-practices/SKILL.md")
        );
        assert_eq!(
            strip_skill_md_suffix("skills/react-best-practices/SKILL.md"),
            Some("skills/react-best-practices".to_string())
        );
        assert_eq!(strip_skill_md_suffix("SKILL.md"), None);
    }

    #[test]
    fn sorts_skills_store_strictly_by_installs_descending() {
        let mk = |name: &str, source_id: &str, installs: Option<u64>| StoreSkillItem {
            id: format!("org/{name}"),
            dir_name: name.into(),
            name: name.into(),
            description: String::new(),
            repo: "org/repo".into(),
            branch: None,
            subpath: None,
            git_url: "https://github.com/org/repo.git".into(),
            skill_md_url: None,
            installs,
            source_id: source_id.into(),
            source_label: source_id.into(),
            tags: vec![],
            homepage_url: None,
        };
        let mut items = vec![
            mk("low-curated", "curated", Some(500)),
            mk("high-community", "skills.sh", Some(250_000)),
            mk("zero-unknown", "skills.sh", None),
            mk("top-curated", "curated", Some(1_200_000)),
        ];
        sort_skill_store_items(&mut items);
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["top-curated", "high-community", "low-curated", "zero-unknown"]
        );
    }

    #[test]
    #[ignore = "requires live network"]
    fn live_preview_resolves_curated_and_prefixed_skills_sh_items() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));
        let settings = AppSettings::default();
        let rt = tokio::runtime::Runtime::new().unwrap();

        let curated = curated_skills();
        let react = curated
            .iter()
            .find(|s| s.dir_name == "vercel-react-best-practices")
            .unwrap();
        let p1 = rt
            .block_on(fetch_skill_preview(&paths, &settings, react, true))
            .expect("react-best-practices preview should succeed");
        assert!(!p1.markdown.trim().is_empty());

        let impeccable = curated.iter().find(|s| s.dir_name == "impeccable").unwrap();
        let p2 = rt
            .block_on(fetch_skill_preview(&paths, &settings, impeccable, true))
            .expect("impeccable preview should succeed");
        assert!(!p2.markdown.trim().is_empty());

        // 模拟 skills.sh 条目（无 branch/subpath，且 dir_name 带组织前缀）
        let skills_sh_item = StoreSkillItem {
            id: "vercel-labs/agent-skills/vercel-composition-patterns".into(),
            dir_name: "vercel-composition-patterns".into(),
            name: "vercel-composition-patterns".into(),
            description: String::new(),
            repo: "vercel-labs/agent-skills".into(),
            branch: None,
            subpath: None,
            git_url: "https://github.com/vercel-labs/agent-skills.git".into(),
            skill_md_url: None,
            installs: Some(1000),
            source_id: "skills.sh".into(),
            source_label: "skills.sh".into(),
            tags: vec!["community".into()],
            homepage_url: None,
        };
        let p3 = rt
            .block_on(fetch_skill_preview(&paths, &settings, &skills_sh_item, true))
            .expect("skills.sh prefixed item preview should succeed");
        assert_eq!(
            p3.resolved_subpath.as_deref(),
            Some("skills/composition-patterns")
        );
        assert!(!p3.markdown.trim().is_empty());
    }
}
