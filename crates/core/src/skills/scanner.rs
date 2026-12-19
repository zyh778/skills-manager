use crate::error::Result;
use crate::model::{AgentProfile, Scope, SkillEntry, SkillOrigin};
use crate::store::AppPaths;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisabledSkillMeta {
    pub original_parent_dir: PathBuf,
    pub disabled_at: DateTime<Utc>,
}

pub fn disabled_meta_path(disabled_skill_dir: &Path) -> PathBuf {
    let name = disabled_skill_dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "skill".to_string());
    disabled_skill_dir
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".{name}.meta.json"))
}

#[derive(Debug, Deserialize)]
struct SkillFrontmatter {
    name: Option<String>,
    description: Option<String>,
}

/// 解析 SKILL.md 的 YAML Frontmatter 与回退摘要
pub fn parse_skill_markdown(content: &str, fallback_dir_name: &str) -> (String, String) {
    let trimmed = content.trim_start_matches('\u{feff}');
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut body = trimmed;

    if let Some(rest) = trimmed.strip_prefix("---\n").or_else(|| trimmed.strip_prefix("---\r\n")) {
        if let Some(end_idx) = rest.find("\n---").or_else(|| rest.find("\r\n---")) {
            let yaml_part = &rest[..end_idx];
            if let Ok(fm) = serde_yaml_ng::from_str::<SkillFrontmatter>(yaml_part) {
                name = fm.name.filter(|s| !s.trim().is_empty());
                description = fm.description.filter(|s| !s.trim().is_empty());
            }
            let after = &rest[end_idx..];
            if let Some(nl) = after.find('\n') {
                let after_sep = &after[nl + 1..];
                if let Some(nl2) = after_sep.find('\n') {
                    body = &after_sep[nl2 + 1..];
                } else {
                    // 文件在关闭分隔符 `---` 处直接结束（无尾随换行）
                    body = "";
                }
            }
        }
    }

    if name.is_none() {
        for line in body.lines() {
            let l = line.trim();
            if let Some(heading) = l.strip_prefix("# ") {
                if !heading.trim().is_empty() {
                    name = Some(heading.trim().to_string());
                    break;
                }
            }
        }
    }

    if description.is_none() {
        for line in body.lines() {
            let l = line.trim();
            if !l.is_empty() && !l.starts_with('#') && !l.starts_with("```") {
                description = Some(l.chars().take(180).collect());
                break;
            }
        }
    }

    (
        name.unwrap_or_else(|| fallback_dir_name.to_string()),
        description.unwrap_or_default(),
    )
}

fn should_skip_hash_entry(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".hg"
            | ".svn"
            | ".DS_Store"
            | "Thumbs.db"
            | "__pycache__"
            | "node_modules"
            | ".venv"
            | "venv"
            | "target"
            | ".cache"
            | "cache"
            | ".pytest_cache"
            | ".mypy_cache"
            | ".next"
            | ".nuxt"
            | "dist"
            | "build"
    )
}

const MAX_INLINE_HASH_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TOTAL_HASH_BYTES: u64 = 12 * 1024 * 1024;
const MAX_WALK_FILES_PER_SKILL: usize = 400;

/// 计算 Skill 目录内容的确定性 SHA-256 指纹与文件统计信息（防大依赖目录与软链循环）
pub fn compute_skill_dir_stats(dir: &Path) -> Result<(String, usize, u64)> {
    let root = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut files: Vec<(String, PathBuf, u64, u64)> = Vec::new();
    for entry in WalkDir::new(&root)
        .max_depth(8)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !should_skip_hash_entry(&name)
        })
    {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(&root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            let meta = entry.metadata().ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            files.push((rel, entry.path().to_path_buf(), size, mtime));
            if files.len() >= MAX_WALK_FILES_PER_SKILL {
                break;
            }
        }
    }

    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    let mut total_bytes: u64 = 0;
    let mut hashed_bytes: u64 = 0;

    for (rel, path, size, mtime) in &files {
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        total_bytes = total_bytes.saturating_add(*size);
        hasher.update(size.to_le_bytes());

        if *size <= MAX_INLINE_HASH_FILE_BYTES
            && hashed_bytes.saturating_add(*size) <= MAX_TOTAL_HASH_BYTES
        {
            if let Ok(bytes) = fs::read(path) {
                hashed_bytes = hashed_bytes.saturating_add(bytes.len() as u64);
                hasher.update(&bytes);
            }
        } else {
            // 超大二进制附件采用元信息指纹，避免拖慢扫描
            hasher.update(b"META:");
            hasher.update(mtime.to_le_bytes());
        }
        hasher.update([0xffu8]);
    }

    Ok((hex::encode(hasher.finalize()), files.len(), total_bytes))
}

/// 快速确定性扫描指纹（复用已读入内存的 SKILL.md 全文 + 附属文件相对路径与字节数，不逐个打开上万附属文件）
fn compute_fast_scan_stats(skill_dir: &Path, skill_md_bytes: &[u8]) -> (String, usize, u64) {
    let root = fs::canonicalize(skill_dir).unwrap_or_else(|_| skill_dir.to_path_buf());
    let mut files: Vec<(String, u64)> = Vec::new();
    for entry in WalkDir::new(&root)
        .max_depth(6)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !should_skip_hash_entry(&name)
        })
    {
        let Ok(entry) = entry else { continue };
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(&root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            files.push((rel, size));
            if files.len() >= MAX_WALK_FILES_PER_SKILL {
                break;
            }
        }
    }

    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    hasher.update(b"SKILLMD:");
    hasher.update((skill_md_bytes.len() as u64).to_le_bytes());
    hasher.update(skill_md_bytes);
    hasher.update([0xffu8]);

    let mut total_bytes: u64 = 0;
    for (rel, size) in &files {
        total_bytes = total_bytes.saturating_add(*size);
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update(size.to_le_bytes());
        hasher.update([0xfeu8]);
    }

    (hex::encode(hasher.finalize()), files.len().max(1), total_bytes)
}

/// 计算单个 Skill 目录在扫描器口径下的 `(hash, file_count, total_bytes)`（用于跨 Agent 预热共享缓存）
pub fn compute_skill_scan_entry_stats(skill_dir: &Path) -> (String, usize, u64) {
    let md_bytes = fs::read(skill_dir.join("SKILL.md")).unwrap_or_default();
    compute_fast_scan_stats(skill_dir, &md_bytes)
}

/// O(1) 计算单个 Skill 目录在扫描器口径下的内容指纹（无需重新扫描整个 Agent 全部 Skill）
pub fn compute_skill_scan_hash(skill_dir: &Path) -> String {
    compute_skill_scan_entry_stats(skill_dir).0
}

fn compute_cached_stats(
    skill_dir: &Path,
    skill_md_bytes: &[u8],
    origin: &SkillOrigin,
    cache: &mut HashMap<PathBuf, (String, usize, u64)>,
) -> (String, usize, u64) {
    if origin.is_read_only() {
        return (String::new(), 1, skill_md_bytes.len() as u64);
    }
    let key = fs::canonicalize(skill_dir).unwrap_or_else(|_| skill_dir.to_path_buf());
    if let Some(hit) = cache.get(&key) {
        return hit.clone();
    }
    let computed = compute_fast_scan_stats(&key, skill_md_bytes);
    cache.insert(key, computed.clone());
    computed
}

fn detect_origin(app_paths: &AppPaths, path: &Path) -> SkillOrigin {
    if let Some((target, link_kind)) = crate::managed::detect_managed_skill_link(app_paths, path) {
        return SkillOrigin::Managed { target, link_kind };
    }
    if crate::safety::is_symlink(path) {
        let target =
            crate::safety::read_link_target(path).unwrap_or_else(|| path.to_path_buf());
        return SkillOrigin::Symlink { target };
    }
    SkillOrigin::Native
}

fn build_skill_entry(
    skill_dir: &Path,
    active_parent_dir: PathBuf,
    agent_id: &str,
    scope: &Scope,
    enabled: bool,
    origin: SkillOrigin,
    hash_cache: &mut HashMap<PathBuf, (String, usize, u64)>,
) -> Option<SkillEntry> {
    let skill_md = skill_dir.join("SKILL.md");
    if !skill_md.is_file() {
        return None;
    }
    let dir_name = skill_dir.file_name()?.to_string_lossy().to_string();
    let md_content = fs::read_to_string(&skill_md).unwrap_or_default();
    let (display_name, description) = parse_skill_markdown(&md_content, &dir_name);
    let (content_hash, file_count, total_bytes) =
        compute_cached_stats(skill_dir, md_content.as_bytes(), &origin, hash_cache);

    let modified_at = fs::metadata(&skill_md)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(DateTime::<Utc>::from);

    Some(SkillEntry {
        dir_name,
        display_name,
        description,
        agent_id: agent_id.to_string(),
        scope: scope.clone(),
        path: skill_dir.to_path_buf(),
        active_parent_dir,
        enabled,
        origin,
        content_hash,
        file_count,
        total_bytes,
        has_scripts: skill_dir.join("scripts").is_dir(),
        has_references: skill_dir.join("references").is_dir(),
        has_assets: skill_dir.join("assets").is_dir(),
        modified_at,
    })
}

/// 扫描单个 Agent 的所有 Skills（已启用目录 + 托管禁用项 + 外部隔离仓禁用项 + 插件只读内嵌项）
pub fn scan_agent_skills(
    app_paths: &AppPaths,
    agent: &AgentProfile,
    scope: &Scope,
) -> Vec<SkillEntry> {
    let managed = crate::managed::load_managed_state(app_paths).unwrap_or_default();
    let mut cache = HashMap::new();
    scan_agent_skills_with_managed(app_paths, &managed, agent, scope, &mut cache)
}

/// 带跨 Agent 真实路径哈希缓存的扫描函数（大幅加速多 Agent 共用软链场景）
pub fn scan_agent_skills_with_cache(
    app_paths: &AppPaths,
    agent: &AgentProfile,
    scope: &Scope,
    hash_cache: &mut HashMap<PathBuf, (String, usize, u64)>,
) -> Vec<SkillEntry> {
    let managed = crate::managed::load_managed_state(app_paths).unwrap_or_default();
    scan_agent_skills_with_managed(app_paths, &managed, agent, scope, hash_cache)
}

/// 带预加载托管状态与哈希缓存的单 Agent Skills 扫描
pub fn scan_agent_skills_with_managed(
    app_paths: &AppPaths,
    managed: &crate::managed::ManagedHubState,
    agent: &AgentProfile,
    scope: &Scope,
    hash_cache: &mut HashMap<PathBuf, (String, usize, u64)>,
) -> Vec<SkillEntry> {
    let mut results = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();

    // 1. 扫描所有激活目录
    for dir in &agent.skills_dirs {
        if !dir.is_dir() {
            continue;
        }
        let Ok(read_dir) = fs::read_dir(dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if !path.is_dir() {
                continue;
            }
            let origin = detect_origin(app_paths, &path);
            if let Some(skill) = build_skill_entry(
                &path,
                dir.clone(),
                &agent.id,
                scope,
                true,
                origin,
                hash_cache,
            ) {
                if seen_keys.insert(skill.canonical_key()) {
                    results.push(skill);
                }
            }
        }
    }

    // 1b. 托管模式（Global）下补充已禁用（已删软链）或待修复链接的受管 Skill 条目
    crate::managed::append_managed_disabled_skills(
        app_paths,
        managed,
        agent,
        scope,
        &mut results,
        &mut seen_keys,
        hash_cache,
    );

    // 2. 扫描外部隔离仓中的已禁用 Skills
    let disabled_root = app_paths.disabled_skills_dir(scope, &agent.id);
    if disabled_root.is_dir() {
        if let Ok(read_dir) = fs::read_dir(&disabled_root) {
            for entry in read_dir.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || !path.is_dir() {
                    continue;
                }
                let meta_file = disabled_meta_path(&path);
                let active_parent = fs::read_to_string(&meta_file)
                    .ok()
                    .and_then(|s| serde_json::from_str::<DisabledSkillMeta>(&s).ok())
                    .map(|m| m.original_parent_dir)
                    .or_else(|| agent.primary_skills_dir.clone())
                    .unwrap_or_else(|| disabled_root.clone());

                let origin = detect_origin(app_paths, &path);
                if let Some(skill) = build_skill_entry(
                    &path,
                    active_parent,
                    &agent.id,
                    scope,
                    false,
                    origin,
                    hash_cache,
                ) {
                    if !seen_keys.contains(&skill.canonical_key()) {
                        seen_keys.insert(skill.canonical_key());
                        results.push(skill);
                    }
                }
            }
        }
    }

    // 3. 只读扫描插件内嵌 Skills（限定深度 <= 4，跳过重型缓存/依赖目录）
    for plugin_root in &agent.plugin_dirs {
        if !plugin_root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(plugin_root)
            .max_depth(4)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 {
                    return true;
                }
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    "node_modules"
                        | ".git"
                        | "target"
                        | "dist"
                        | "build"
                        | "__pycache__"
                        | ".venv"
                        | "venv"
                        | "cache"
                        | ".cache"
                        | "backups"
                        | "logs"
                        | "marketplaces"
                )
            })
        {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().is_file() {
                continue;
            }
            if entry.file_name() != "SKILL.md" {
                continue;
            }
            let Some(skill_dir) = entry.path().parent() else {
                continue;
            };
            let rel = skill_dir
                .strip_prefix(plugin_root)
                .unwrap_or(skill_dir)
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .unwrap_or_else(|| "plugin".to_string());

            let active_parent = agent
                .primary_skills_dir
                .clone()
                .unwrap_or_else(|| skill_dir.parent().unwrap_or(plugin_root).to_path_buf());

            if let Some(skill) = build_skill_entry(
                skill_dir,
                active_parent,
                &agent.id,
                scope,
                true,
                SkillOrigin::PluginReadOnly { plugin_name: rel },
                hash_cache,
            ) {
                results.push(skill);
            }
        }
    }

    results.sort_by(|a, b| {
        a.origin
            .is_read_only()
            .cmp(&b.origin.is_read_only())
            .then_with(|| a.dir_name.to_ascii_lowercase().cmp(&b.dir_name.to_ascii_lowercase()))
    });

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{discover_agents, EnvPaths};

    #[test]
    fn parses_yaml_frontmatter_and_fallback() {
        let md = "---\nname: pdf-tool\ndescription: Extract text from PDFs\n---\n# Heading\nBody\n";
        let (name, desc) = parse_skill_markdown(md, "fallback");
        assert_eq!(name, "pdf-tool");
        assert_eq!(desc, "Extract text from PDFs");

        let md_no_fm = "# My Custom Skill\n\nHelpful description paragraph.\n";
        let (name2, desc2) = parse_skill_markdown(md_no_fm, "my-dir");
        assert_eq!(name2, "My Custom Skill");
        assert_eq!(desc2, "Helpful description paragraph.");

        // 关闭分隔符后无尾随换行符时，不应把 `---` 误当作正文描述
        let md_eof_fm = "---\nname: Minimal Skill\n---";
        let (name3, desc3) = parse_skill_markdown(md_eof_fm, "minimal");
        assert_eq!(name3, "Minimal Skill");
        assert_eq!(desc3, "");
    }

    #[test]
    fn scans_multi_dir_agent_without_duplicate_skill_entries() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));

        let dir_a = env.home.join(".cursor").join("skills").join("dup-skill");
        let dir_b = env.home.join(".cursor").join("skills-cursor").join("dup-skill");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();
        fs::write(dir_a.join("SKILL.md"), "---\nname: Dup A\n---\nPrimary").unwrap();
        fs::write(dir_b.join("SKILL.md"), "---\nname: Dup B\n---\nSecondary").unwrap();

        let agents = discover_agents(&env, &Scope::Global, &[]);
        let cursor = agents.iter().find(|a| a.id == "cursor").unwrap();
        let skills = scan_agent_skills(&app_paths, cursor, &Scope::Global);
        assert_eq!(skills.len(), 1, "expected deduplicated skill entries across skills_dirs");
        assert_eq!(skills[0].display_name, "Dup A");
    }

    #[test]
    fn scans_active_disabled_and_plugin_skills_with_deterministic_hash() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        let app_paths = AppPaths::with_root(temp.path().join(".skills-manager"));

        let active_skill = env.home.join(".claude").join("skills").join("alpha");
        fs::create_dir_all(active_skill.join("scripts")).unwrap();
        fs::write(
            active_skill.join("SKILL.md"),
            "---\nname: Alpha Skill\ndescription: First skill\n---\nHello",
        )
        .unwrap();
        fs::write(active_skill.join("scripts").join("run.py"), "print(1)\n").unwrap();

        let disabled_skill = app_paths
            .disabled_skills_dir(&Scope::Global, "claude-code")
            .join("beta");
        fs::create_dir_all(&disabled_skill).unwrap();
        fs::write(
            disabled_skill.join("SKILL.md"),
            "---\nname: Beta Skill\ndescription: Paused skill\n---\n",
        )
        .unwrap();

        let plugin_skill = env
            .home
            .join(".claude")
            .join("plugins")
            .join("demo-plugin")
            .join("skills")
            .join("gamma");
        fs::create_dir_all(&plugin_skill).unwrap();
        fs::write(plugin_skill.join("SKILL.md"), "# Gamma\nFrom plugin\n").unwrap();

        let agents = discover_agents(&env, &Scope::Global, &[]);
        let claude = agents.iter().find(|a| a.id == "claude-code").unwrap();
        let skills = scan_agent_skills(&app_paths, claude, &Scope::Global);

        assert_eq!(skills.len(), 3);
        let alpha = skills.iter().find(|s| s.dir_name == "alpha").unwrap();
        assert!(alpha.enabled);
        assert!(alpha.has_scripts);
        assert_eq!(alpha.file_count, 2);
        assert_eq!(alpha.content_hash.len(), 64);
        assert_eq!(compute_skill_scan_hash(&active_skill), alpha.content_hash);

        let beta = skills.iter().find(|s| s.dir_name == "beta").unwrap();
        assert!(!beta.enabled);

        let gamma = skills.iter().find(|s| s.dir_name == "gamma").unwrap();
        assert!(matches!(
            gamma.origin,
            SkillOrigin::PluginReadOnly { ref plugin_name } if plugin_name == "demo-plugin"
        ));
    }
}
