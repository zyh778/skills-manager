use crate::error::{CoreError, Result};
use crate::mcp::codec::{read_native_mcp_file, remove_native_mcp_entry, write_native_mcp_entry};
use crate::mcp::stash::{load_stashed_mcp, save_stashed_mcp};
use crate::model::{
    AgentProfile, LinkKind, ManagedOverview, McpServerEntry, McpToggleCapability, McpTransport,
    Scope, SkillEntry, SkillOrigin, WorkspaceSnapshot,
};
use crate::safety::{
    copy_dir_recursive, create_dir_link, detect_link_kind, is_symlink, read_link_target,
    remove_symlink_only, replace_dir_atomically, safe_delete_path, strip_verbatim_prefix,
    BackupManager,
};
use crate::skills::ops::{validate_skill_dir_name, ConflictResolution, CopyOutcome};
use crate::skills::scanner::{
    compute_skill_dir_stats, compute_skill_scan_hash, disabled_meta_path, parse_skill_markdown,
    scan_agent_skills, DisabledSkillMeta,
};
use crate::store::{atomic_write_bytes, AppPaths};
use crate::updater::{
    inherit_skill_source, remove_mcp_source, remove_skill_source,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// 特殊占位 Agent ID，用于在增量归集冲突时代表“托管中心仓已有版本”
pub const HUB_VARIANT_AGENT_ID: &str = "__hub__";

/// 托管模式全局状态（持久化于 `<data_dir>/managed.json`，仅覆盖 Global 作用域）
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedHubState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub enabled_at: Option<DateTime<Utc>>,
    /// key: canonical skill key (`dir_name.to_ascii_lowercase()`)
    #[serde(default)]
    pub skills: BTreeMap<String, ManagedSkillRecord>,
    /// key: canonical mcp key (`server_name.to_ascii_lowercase()`)
    #[serde(default)]
    pub mcps: BTreeMap<String, ManagedMcpRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedSkillRecord {
    /// 中心仓 `<data_dir>/skills/<dir_name>` 目录名
    pub dir_name: String,
    /// 各 Agent 对该 Skill 的绑定状态（key: agent_id）
    #[serde(default)]
    pub agents: BTreeMap<String, ManagedSkillBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedSkillBinding {
    pub enabled: bool,
    /// 启用时创建软链/Junction 的父目录（保留 Cursor `skills-cursor` 等原始路径）
    pub target_parent_dir: PathBuf,
    #[serde(default)]
    pub link_kind: Option<LinkKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedMcpRecord {
    /// 规范 MCP 名称
    pub name: String,
    /// 在 `<data_dir>/mcp/` 下的 JSON 文件名
    pub file_name: String,
    /// 各 Agent 对该 MCP 的绑定状态（key: agent_id）
    #[serde(default)]
    pub agents: BTreeMap<String, ManagedMcpBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedMcpBinding {
    pub enabled: bool,
    /// 保留该 Agent 特有的扩展字段，投影写回时无损保留
    #[serde(default)]
    pub extra_fields: BTreeMap<String, serde_json::Value>,
}

/// 存储在 `<data_dir>/mcp/<file_name>` 中的单个规范 MCP 定义
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedMcpFile {
    pub name: String,
    pub transport: McpTransport,
    pub updated_at: DateTime<Utc>,
}

/// 开启托管 / 增量归集时同名异构项的冲突解决策略
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagedConflictChoice {
    /// 选择某个 Agent（或 `HUB_VARIANT_AGENT_ID`）的版本作为唯一规范实体，其余 Agent 均对齐到此版本
    KeepAgent(String),
    /// 保留每个内容不同的变体：主版本保留原名，其余差异版本自动按 Agent 后缀分叉共存（如 `name__codex`）
    SplitAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillConflictVariant {
    pub agent_id: String,
    pub agent_name: String,
    pub path: PathBuf,
    pub content_hash: String,
    pub enabled: bool,
    pub file_count: usize,
    pub total_bytes: u64,
    pub modified_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillMigrationConflict {
    pub canonical_key: String,
    pub dir_name: String,
    pub display_name: String,
    pub variants: Vec<SkillConflictVariant>,
    pub default_choice: ManagedConflictChoice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpConflictVariant {
    pub agent_id: String,
    pub agent_name: String,
    pub transport: McpTransport,
    pub summary: String,
    pub env_or_header_count: usize,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpMigrationConflict {
    pub canonical_key: String,
    pub name: String,
    pub variants: Vec<McpConflictVariant>,
    pub default_choice: ManagedConflictChoice,
}

#[derive(Debug, Clone)]
pub(crate) struct PlannedSkillOccurrence {
    pub agent_id: String,
    pub agent_name: String,
    pub dir_name: String,
    pub path: PathBuf,
    pub active_parent_dir: PathBuf,
    pub enabled: bool,
    pub exact_hash: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub modified_at: Option<DateTime<Utc>>,
    pub is_hub_existing: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct PlannedSkillGroup {
    pub canonical_key: String,
    pub dir_name: String,
    pub occurrences: Vec<PlannedSkillOccurrence>,
}

#[derive(Debug, Clone)]
pub(crate) struct PlannedMcpOccurrence {
    pub agent_id: String,
    pub agent_name: String,
    pub name: String,
    pub transport: McpTransport,
    pub enabled: bool,
    pub extra_fields: BTreeMap<String, serde_json::Value>,
    pub is_hub_existing: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct PlannedMcpGroup {
    pub canonical_key: String,
    pub name: String,
    pub occurrences: Vec<PlannedMcpOccurrence>,
}

/// 托管模式迁移 / 增量归集预检计划
#[derive(Debug, Clone, Default)]
pub struct ManagedMigrationPlan {
    pub already_enabled: bool,
    pub total_skill_occurrences: usize,
    pub unique_skill_groups: usize,
    pub skipped_external_symlinks: usize,
    pub skipped_readonly_plugins: usize,
    pub total_mcp_occurrences: usize,
    pub unique_mcp_groups: usize,
    pub broken_links_to_repair: usize,
    pub skill_conflicts: Vec<SkillMigrationConflict>,
    pub mcp_conflicts: Vec<McpMigrationConflict>,
    pub(crate) skill_groups: Vec<PlannedSkillGroup>,
    pub(crate) mcp_groups: Vec<PlannedMcpGroup>,
}

impl ManagedMigrationPlan {
    pub fn has_conflicts(&self) -> bool {
        !self.skill_conflicts.is_empty() || !self.mcp_conflicts.is_empty()
    }

    pub fn default_resolutions(&self) -> ManagedMigrationResolutions {
        let mut res = ManagedMigrationResolutions::default();
        for c in &self.skill_conflicts {
            res.skills
                .insert(c.canonical_key.clone(), c.default_choice.clone());
        }
        for c in &self.mcp_conflicts {
            res.mcps
                .insert(c.canonical_key.clone(), c.default_choice.clone());
        }
        res
    }
}

/// 用户针对冲突项确认的解决策略
#[derive(Debug, Clone, Default)]
pub struct ManagedMigrationResolutions {
    pub skills: BTreeMap<String, ManagedConflictChoice>,
    pub mcps: BTreeMap<String, ManagedConflictChoice>,
}

/// 开启托管 / 增量归集执行报告
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagedMigrationReport {
    pub backup_id: Option<String>,
    pub skills_canonical: usize,
    pub skill_links_created: usize,
    pub skill_symlinks: usize,
    pub skill_junctions: usize,
    pub skill_disabled_kept: usize,
    pub mcps_canonical: usize,
    pub mcp_synced_enabled: usize,
    pub mcp_disabled_kept: usize,
    pub repaired_links: usize,
    pub warnings: Vec<String>,
}

/// 关闭托管（实体化还原）执行报告
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagedDisableReport {
    pub backup_id: Option<String>,
    pub skills_materialized: usize,
    pub skills_disabled_restored: usize,
    pub mcps_disabled_restored: usize,
    pub warnings: Vec<String>,
}

// === 路径归一化与比较辅助 ===

fn normalize_cmp_path(path: &Path) -> PathBuf {
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    strip_verbatim_prefix(&canon)
}

pub fn paths_equal(a: &Path, b: &Path) -> bool {
    let na = normalize_cmp_path(a);
    let nb = normalize_cmp_path(b);
    #[cfg(windows)]
    {
        na.to_string_lossy()
            .replace('/', "\\")
            .eq_ignore_ascii_case(&nb.to_string_lossy().replace('/', "\\"))
    }
    #[cfg(not(windows))]
    {
        na == nb
    }
}

pub fn path_is_inside(path: &Path, parent_dir: &Path) -> bool {
    let np = normalize_cmp_path(path);
    let nd = normalize_cmp_path(parent_dir);
    #[cfg(windows)]
    {
        let ps = np
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        let ds = nd
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        ps == ds || (ps.len() > ds.len() && ps.starts_with(&ds) && ps.as_bytes()[ds.len()] == b'\\')
    }
    #[cfg(not(windows))]
    {
        np.starts_with(&nd)
    }
}

// === 状态文件与中心仓 MCP JSON 读写 ===

pub fn load_managed_state(paths: &AppPaths) -> Result<ManagedHubState> {
    let file = paths.managed_state_file();
    if !file.is_file() {
        return Ok(ManagedHubState::default());
    }
    let raw = fs::read_to_string(&file).map_err(|e| CoreError::io(&file, e))?;
    if raw.trim().is_empty() {
        return Ok(ManagedHubState::default());
    }
    let state: ManagedHubState = serde_json::from_str(&raw)?;
    Ok(state)
}

pub fn save_managed_state(paths: &AppPaths, state: &ManagedHubState) -> Result<()> {
    paths.ensure_managed_dirs()?;
    let json = serde_json::to_string_pretty(state)?;
    atomic_write_bytes(&paths.managed_state_file(), format!("{json}\n").as_bytes())
}

pub fn is_managed_enabled(paths: &AppPaths) -> bool {
    load_managed_state(paths).map(|s| s.enabled).unwrap_or(false)
}

fn is_windows_reserved_stem(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// 为 MCP 服务名生成安全、确定且高可读的 JSON 文件名
pub fn mcp_file_name_for(server_name: &str) -> String {
    let trimmed = server_name.trim();
    let is_clean = !trimmed.is_empty()
        && trimmed != "."
        && trimmed != ".."
        && !trimmed.ends_with('.')
        && !trimmed.ends_with(' ')
        && !is_windows_reserved_stem(trimmed)
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if is_clean {
        return format!("{trimmed}.json");
    }
    let mut sanitized: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    sanitized = sanitized.trim_matches('.').to_string();
    if sanitized.is_empty() || is_windows_reserved_stem(&sanitized) {
        sanitized = "mcp".to_string();
    }
    let mut hasher = Sha256::new();
    hasher.update(trimmed.as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("{sanitized}__{}.json", &digest[..6])
}

pub fn load_managed_mcp_file(paths: &AppPaths, file_name: &str) -> Result<ManagedMcpFile> {
    let file = paths.managed_mcp_dir().join(file_name);
    let raw = fs::read_to_string(&file).map_err(|e| CoreError::io(&file, e))?;
    let def: ManagedMcpFile = serde_json::from_str(&raw)?;
    Ok(def)
}

pub fn save_managed_mcp_file(
    paths: &AppPaths,
    file_name: &str,
    def: &ManagedMcpFile,
) -> Result<PathBuf> {
    paths.ensure_managed_dirs()?;
    let file = paths.managed_mcp_dir().join(file_name);
    let json = serde_json::to_string_pretty(def)?;
    atomic_write_bytes(&file, format!("{json}\n").as_bytes())?;
    Ok(file)
}

fn transport_env_or_header_count(t: &McpTransport) -> usize {
    match t {
        McpTransport::Stdio { env, .. } => env.len(),
        McpTransport::Http { headers, .. } | McpTransport::Sse { headers, .. } => headers.len(),
    }
}

fn find_unregistered_hub_mcp_file(
    paths: &AppPaths,
    server_name: &str,
) -> Option<(String, ManagedMcpFile)> {
    let key = server_name.to_ascii_lowercase();
    let mcp_dir = paths.managed_mcp_dir();
    if !mcp_dir.is_dir() {
        return None;
    }
    let expected_file = mcp_file_name_for(server_name);
    if let Ok(def) = load_managed_mcp_file(paths, &expected_file) {
        if def.name.eq_ignore_ascii_case(server_name) {
            return Some((expected_file, def));
        }
    }
    let rd = fs::read_dir(&mcp_dir).ok()?;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(def) = serde_json::from_str::<ManagedMcpFile>(&raw) else {
            continue;
        };
        if def.name.to_ascii_lowercase() == key {
            if let Some(fname) = p.file_name().map(|s| s.to_string_lossy().to_string()) {
                return Some((fname, def));
            }
        }
    }
    None
}

/// 检查中心托管仓是否存在指定 MCP 的规范定义（包含 `managed.json` 登记项及手动放入 `<data_dir>/mcp/*.json` 的文件）
pub fn has_managed_mcp_definition(
    paths: &AppPaths,
    state: &ManagedHubState,
    server_name: &str,
) -> bool {
    let key = server_name.to_ascii_lowercase();
    state.mcps.contains_key(&key) || find_unregistered_hub_mcp_file(paths, server_name).is_some()
}

/// 原子替换中心仓目录（先拷入同级临时目录再 swap，失败自动回滚，避免写到一半损坏中心实体）
fn replace_canonical_skill_dir(src_dir: &Path, dst_dir: &Path) -> Result<()> {
    if paths_equal(src_dir, dst_dir) {
        return Ok(());
    }
    replace_dir_atomically(src_dir, dst_dir)
}

fn allocate_unique_hub_name(used_keys: &HashSet<String>, base: &str, suffix: &str) -> String {
    let first = format!("{base}__{suffix}");
    if !used_keys.contains(&first.to_ascii_lowercase()) {
        return first;
    }
    for idx in 2..1000 {
        let cand = format!("{base}__{suffix}-{idx}");
        if !used_keys.contains(&cand.to_ascii_lowercase()) {
            return cand;
        }
    }
    format!("{base}__{}", Utc::now().timestamp())
}

fn remove_disabled_skill_meta_if_exists(path: &Path) {
    let meta = disabled_meta_path(path);
    if meta.is_file() {
        let _ = fs::remove_file(meta);
    }
}

// === 扫描辅助：托管模式下的单 Agent Skills / MCP / 未绑定中心仓条目 ===

/// 检测某路径是否为指向中心托管仓 `<data_dir>/skills/` 的链接
pub fn detect_managed_skill_link(
    paths: &AppPaths,
    skill_path: &Path,
) -> Option<(PathBuf, Option<LinkKind>)> {
    if !is_symlink(skill_path) {
        return None;
    }
    let target = read_link_target(skill_path)?;
    let hub_root = paths.managed_skills_dir();
    if hub_root.is_dir() && path_is_inside(&target, &hub_root) {
        let kind = detect_link_kind(skill_path);
        return Some((target, kind));
    }
    None
}

/// 为托管模式下的单个 Agent 补充已禁用（已删软链）或断链的 Managed Skill 条目
pub fn append_managed_disabled_skills(
    paths: &AppPaths,
    managed: &ManagedHubState,
    agent: &AgentProfile,
    scope: &Scope,
    existing: &mut Vec<SkillEntry>,
    seen_keys: &mut HashSet<String>,
    hash_cache: &mut HashMap<PathBuf, (String, usize, u64)>,
) {
    if !managed.enabled || !matches!(scope, Scope::Global) {
        return;
    }
    let hub_root = paths.managed_skills_dir();
    for (key, rec) in &managed.skills {
        let Some(binding) = rec.agents.get(&agent.id) else {
            continue;
        };
        if seen_keys.contains(key) {
            continue;
        }
        let canonical_dir = hub_root.join(&rec.dir_name);
        let skill_md = canonical_dir.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }
        let md_content = fs::read_to_string(&skill_md).unwrap_or_default();
        let (display_name, description) = parse_skill_markdown(&md_content, &rec.dir_name);
        let cache_key = normalize_cmp_path(&canonical_dir);
        let (content_hash, file_count, total_bytes) = if let Some(hit) = hash_cache.get(&cache_key)
        {
            hit.clone()
        } else {
            let computed = compute_skill_scan_hash(&canonical_dir);
            let stats = compute_skill_dir_stats(&canonical_dir)
                .map(|(_, fc, bytes)| (computed.clone(), fc.max(1), bytes))
                .unwrap_or_else(|_| (computed, 1, md_content.len() as u64));
            hash_cache.insert(cache_key, stats.clone());
            stats
        };
        let modified_at = fs::metadata(&skill_md)
            .ok()
            .and_then(|m| m.modified().ok())
            .map(DateTime::<Utc>::from);

        seen_keys.insert(key.clone());
        existing.push(SkillEntry {
            dir_name: rec.dir_name.clone(),
            display_name,
            description,
            agent_id: agent.id.clone(),
            scope: scope.clone(),
            path: canonical_dir.clone(),
            active_parent_dir: binding.target_parent_dir.clone(),
            enabled: false,
            origin: SkillOrigin::Managed {
                target: canonical_dir.clone(),
                link_kind: None,
            },
            content_hash,
            file_count,
            total_bytes,
            has_scripts: canonical_dir.join("scripts").is_dir(),
            has_references: canonical_dir.join("references").is_dir(),
            has_assets: canonical_dir.join("assets").is_dir(),
            modified_at,
        });
    }
}

/// 扫描托管仓 `<data_dir>/skills/` 中尚未绑定到任何当前检测 Agent 的 Skill（供矩阵展示与一键挂载）
pub fn scan_hub_only_skills(
    paths: &AppPaths,
    managed: &ManagedHubState,
    bound_keys: &HashSet<String>,
) -> Vec<SkillEntry> {
    if !managed.enabled {
        return Vec::new();
    }
    let hub_root = paths.managed_skills_dir();
    if !hub_root.is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Ok(rd) = fs::read_dir(&hub_root) {
        for entry in rd.flatten() {
            let dir = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !dir.is_dir() {
                continue;
            }
            let key = name.to_ascii_lowercase();
            if bound_keys.contains(&key) || !seen.insert(key) {
                continue;
            }
            let skill_md = dir.join("SKILL.md");
            if !skill_md.is_file() {
                continue;
            }
            let md_content = fs::read_to_string(&skill_md).unwrap_or_default();
            let (display_name, description) = parse_skill_markdown(&md_content, &name);
            let content_hash = compute_skill_scan_hash(&dir);
            let (_, file_count, total_bytes) =
                compute_skill_dir_stats(&dir).unwrap_or_else(|_| (String::new(), 1, md_content.len() as u64));
            let modified_at = fs::metadata(&skill_md)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(DateTime::<Utc>::from);

            out.push(SkillEntry {
                dir_name: name,
                display_name,
                description,
                agent_id: HUB_VARIANT_AGENT_ID.to_string(),
                scope: Scope::Global,
                path: dir.clone(),
                active_parent_dir: dir.clone(),
                enabled: false,
                origin: SkillOrigin::Managed {
                    target: dir.clone(),
                    link_kind: None,
                },
                content_hash,
                file_count: file_count.max(1),
                total_bytes,
                has_scripts: dir.join("scripts").is_dir(),
                has_references: dir.join("references").is_dir(),
                has_assets: dir.join("assets").is_dir(),
                modified_at,
            });
        }
    }
    out.sort_by_key(|a| a.canonical_key());
    out
}

/// 扫描托管仓 `<data_dir>/mcp/` 中尚未绑定到任何当前检测 Agent 的 MCP（供矩阵展示与一键挂载）
pub fn scan_hub_only_mcps(
    paths: &AppPaths,
    managed: &ManagedHubState,
    bound_keys: &HashSet<String>,
) -> Vec<McpServerEntry> {
    if !managed.enabled {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for (key, rec) in &managed.mcps {
        if bound_keys.contains(key) || !seen.insert(key.clone()) {
            continue;
        }
        let Ok(def) = load_managed_mcp_file(paths, &rec.file_name) else {
            continue;
        };
        out.push(McpServerEntry {
            name: def.name,
            agent_id: HUB_VARIANT_AGENT_ID.to_string(),
            scope: Scope::Global,
            transport: def.transport,
            enabled: false,
            disabled_via_stash: false,
            managed: true,
            extra_fields: BTreeMap::new(),
            config_path: paths.managed_mcp_dir().join(&rec.file_name),
        });
    }

    // 兼容用户手动放入 `<data_dir>/mcp/*.json` 的定义文件
    let mcp_dir = paths.managed_mcp_dir();
    if mcp_dir.is_dir() {
        if let Ok(rd) = fs::read_dir(&mcp_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() || p.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&p) else {
                    continue;
                };
                let Ok(def) = serde_json::from_str::<ManagedMcpFile>(&raw) else {
                    continue;
                };
                let key = def.name.to_ascii_lowercase();
                if bound_keys.contains(&key) || !seen.insert(key) {
                    continue;
                }
                out.push(McpServerEntry {
                    name: def.name,
                    agent_id: HUB_VARIANT_AGENT_ID.to_string(),
                    scope: Scope::Global,
                    transport: def.transport,
                    enabled: false,
                    disabled_via_stash: false,
                    managed: true,
                    extra_fields: BTreeMap::new(),
                    config_path: p,
                });
            }
        }
    }

    out.sort_by_key(|a| a.canonical_key());
    out
}

/// 计算当前工作区托管模式实时遥测概览
pub fn compute_managed_overview(
    paths: &AppPaths,
    managed: &ManagedHubState,
    scope: &Scope,
    agents: &[AgentProfile],
    skills: &[SkillEntry],
    mcps: &[McpServerEntry],
) -> ManagedOverview {
    let mut ov = ManagedOverview {
        enabled: managed.enabled,
        hub_skill_count: managed.skills.len(),
        hub_mcp_count: managed.mcps.len(),
        ..Default::default()
    };

    if !managed.enabled || !matches!(scope, Scope::Global) {
        return ov;
    }

    let mut known_roots: Vec<PathBuf> = agents
        .iter()
        .flat_map(|a| a.skills_dirs.iter().cloned())
        .collect();
    known_roots.push(paths.managed_skills_dir());
    known_roots.push(paths.disabled_skills_root());

    let hub_dir = paths.managed_skills_dir();
    if hub_dir.is_dir() {
        let on_disk_skills = fs::read_dir(&hub_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                !n.starts_with('.') && e.path().join("SKILL.md").is_file()
            })
            .count();
        ov.hub_skill_count = ov.hub_skill_count.max(on_disk_skills);
    }

    for sk in skills {
        match &sk.origin {
            SkillOrigin::Managed { link_kind, .. } => {
                if sk.enabled {
                    match link_kind {
                        Some(LinkKind::Symlink) => ov.symlink_count += 1,
                        Some(LinkKind::Junction) => ov.junction_count += 1,
                        None => {}
                    }
                }
            }
            SkillOrigin::Native => {
                ov.unmanaged_skill_count += 1;
            }
            SkillOrigin::Symlink { target } => {
                if known_roots.iter().any(|r| path_is_inside(target, r)) {
                    ov.unmanaged_skill_count += 1;
                }
            }
            SkillOrigin::PluginReadOnly { .. } => {}
        }
    }

    for m in mcps {
        if !m.managed {
            ov.unmanaged_mcp_count += 1;
        }
    }

    // 统计声明为已启用、但磁盘链接缺失或目标漂移的托管 Skill
    let detected_ids: HashSet<&str> = agents
        .iter()
        .filter(|a| a.detected)
        .map(|a| a.id.as_str())
        .collect();
    for rec in managed.skills.values() {
        let expected_target = hub_dir.join(&rec.dir_name);
        if !expected_target.join("SKILL.md").is_file() {
            continue;
        }
        for (aid, binding) in &rec.agents {
            if !binding.enabled || !detected_ids.contains(aid.as_str()) {
                continue;
            }
            let link_path = binding.target_parent_dir.join(&rec.dir_name);
            let intact = is_symlink(&link_path)
                && read_link_target(&link_path)
                    .is_some_and(|t| paths_equal(&t, &expected_target));
            if !intact {
                ov.broken_link_count += 1;
            }
        }
    }

    ov
}

// === 迁移预检与执行（开启托管 / 增量归集与修复） ===

pub fn plan_managed_migration(
    paths: &AppPaths,
    agents: &[AgentProfile],
) -> Result<ManagedMigrationPlan> {
    let managed = load_managed_state(paths).unwrap_or_default();
    let mut plan = ManagedMigrationPlan {
        already_enabled: managed.enabled,
        ..Default::default()
    };

    let detected_agents: Vec<&AgentProfile> = agents.iter().filter(|a| a.detected).collect();
    let mut known_roots: Vec<PathBuf> = detected_agents
        .iter()
        .flat_map(|a| a.skills_dirs.iter().cloned())
        .collect();
    known_roots.push(paths.managed_skills_dir());
    known_roots.push(paths.disabled_skills_root());

    let hub_skills_dir = paths.managed_skills_dir();

    // 1. 收集所有 Global Agent 的可纳管 Skills
    let mut skill_groups_map: BTreeMap<String, PlannedSkillGroup> = BTreeMap::new();
    let mut active_managed_keys_with_new_conflict: HashSet<String> = HashSet::new();

    for agent in &detected_agents {
        let scanned = scan_agent_skills(paths, agent, &Scope::Global);
        for sk in scanned {
            match &sk.origin {
                SkillOrigin::PluginReadOnly { .. } => {
                    plan.skipped_readonly_plugins += 1;
                    continue;
                }
                SkillOrigin::Symlink { target } => {
                    if !known_roots.iter().any(|r| path_is_inside(target, r)) {
                        plan.skipped_external_symlinks += 1;
                        continue;
                    }
                }
                SkillOrigin::Managed { .. } => {
                    // 已纳管的条目若处于增量归集模式则无需重复搬迁（断链在下方单独统计修复）
                    if managed.enabled {
                        continue;
                    }
                }
                SkillOrigin::Native => {}
            }

            let key = sk.canonical_key();
            if managed.enabled && hub_skills_dir.join(&sk.dir_name).join("SKILL.md").is_file() {
                active_managed_keys_with_new_conflict.insert(key.clone());
            }

            let (exact_hash, file_count, total_bytes) =
                compute_skill_dir_stats(&sk.path).unwrap_or_else(|_| {
                    (sk.content_hash.clone(), sk.file_count, sk.total_bytes)
                });

            plan.total_skill_occurrences += 1;
            let grp = skill_groups_map
                .entry(key.clone())
                .or_insert_with(|| PlannedSkillGroup {
                    canonical_key: key,
                    dir_name: sk.dir_name.clone(),
                    occurrences: Vec::new(),
                });
            grp.occurrences.push(PlannedSkillOccurrence {
                agent_id: agent.id.clone(),
                agent_name: agent.name.clone(),
                dir_name: sk.dir_name,
                path: sk.path,
                active_parent_dir: sk.active_parent_dir,
                enabled: sk.enabled,
                exact_hash,
                file_count,
                total_bytes,
                modified_at: sk.modified_at,
                is_hub_existing: false,
            });
        }
    }

    // 若中心仓 `<data_dir>/skills/<name>` 已有同名实体，把中心仓版本也纳入候选以防静默覆盖
    for (key, grp) in &mut skill_groups_map {
        let existing_hub_dir = managed
            .skills
            .get(key)
            .map(|r| hub_skills_dir.join(&r.dir_name))
            .unwrap_or_else(|| hub_skills_dir.join(&grp.dir_name));
        let skill_md = existing_hub_dir.join("SKILL.md");
        if skill_md.is_file() {
            let (exact_hash, file_count, total_bytes) =
                compute_skill_dir_stats(&existing_hub_dir).unwrap_or_else(|_| (String::new(), 1, 0));
            let same_as_all = grp
                .occurrences
                .iter()
                .all(|o| !exact_hash.is_empty() && o.exact_hash == exact_hash);
            if !same_as_all || active_managed_keys_with_new_conflict.contains(key) {
                let modified_at = fs::metadata(&skill_md)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(DateTime::<Utc>::from);
                let hub_dir_name = existing_hub_dir
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| grp.dir_name.clone());
                grp.occurrences.push(PlannedSkillOccurrence {
                    agent_id: HUB_VARIANT_AGENT_ID.to_string(),
                    agent_name: "Managed Hub".to_string(),
                    dir_name: hub_dir_name,
                    path: existing_hub_dir,
                    active_parent_dir: hub_skills_dir.clone(),
                    enabled: true,
                    exact_hash,
                    file_count,
                    total_bytes,
                    modified_at,
                    is_hub_existing: true,
                });
            }
        }
    }

    // 检测 Skills 同名内容差异冲突
    for grp in skill_groups_map.values() {
        let distinct_hashes: HashSet<&str> = grp
            .occurrences
            .iter()
            .map(|o| o.exact_hash.as_str())
            .collect();
        if distinct_hashes.len() > 1 {
            // 默认优先已有托管仓，其次最新修改时间且已启用的版本
            let default_agent = grp
                .occurrences
                .iter()
                .max_by_key(|o| (o.is_hub_existing, o.enabled, o.modified_at))
                .map(|o| o.agent_id.clone())
                .unwrap_or_else(|| grp.occurrences[0].agent_id.clone());

            let display_name = grp
                .occurrences
                .first()
                .and_then(|o| fs::read_to_string(o.path.join("SKILL.md")).ok())
                .map(|md| parse_skill_markdown(&md, &grp.dir_name).0)
                .unwrap_or_else(|| grp.dir_name.clone());

            let variants = grp
                .occurrences
                .iter()
                .map(|o| SkillConflictVariant {
                    agent_id: o.agent_id.clone(),
                    agent_name: o.agent_name.clone(),
                    path: o.path.clone(),
                    content_hash: o.exact_hash.clone(),
                    enabled: o.enabled,
                    file_count: o.file_count,
                    total_bytes: o.total_bytes,
                    modified_at: o.modified_at,
                })
                .collect();

            plan.skill_conflicts.push(SkillMigrationConflict {
                canonical_key: grp.canonical_key.clone(),
                dir_name: grp.dir_name.clone(),
                display_name,
                variants,
                default_choice: ManagedConflictChoice::KeepAgent(default_agent),
            });
        }
    }
    plan.unique_skill_groups = skill_groups_map.len();
    plan.skill_groups = skill_groups_map.into_values().collect();

    // 2. 收集所有 Global Agent 的可纳管 MCP（原生配置 + 历史暂存区）
    let mut mcp_groups_map: BTreeMap<String, PlannedMcpGroup> = BTreeMap::new();

    for agent in &detected_agents {
        if !agent.supports_mcp() {
            continue;
        }
        let native = read_native_mcp_file(agent, &Scope::Global).unwrap_or_default();
        let stashed = load_stashed_mcp(paths, &Scope::Global, &agent.id).unwrap_or_default();
        let mut seen_agent_mcps: HashSet<String> = HashSet::new();

        let mut all_entries: Vec<McpServerEntry> = Vec::new();
        for m in native {
            seen_agent_mcps.insert(m.canonical_key());
            all_entries.push(m);
        }
        for (_, mut st) in stashed {
            if seen_agent_mcps.insert(st.canonical_key()) {
                st.enabled = false;
                st.disabled_via_stash = true;
                all_entries.push(st);
            }
        }

        for m in all_entries {
            let key = m.canonical_key();
            if managed.enabled && managed.mcps.contains_key(&key) {
                // 增量模式：若已受管且绑定一致则跳过
                if let Some(rec) = managed.mcps.get(&key) {
                    if rec.agents.contains_key(&agent.id) {
                        if let Ok(def) = load_managed_mcp_file(paths, &rec.file_name) {
                            if def.transport == m.transport {
                                continue;
                            }
                        }
                    }
                }
            }

            plan.total_mcp_occurrences += 1;
            let grp = mcp_groups_map
                .entry(key.clone())
                .or_insert_with(|| PlannedMcpGroup {
                    canonical_key: key,
                    name: m.name.clone(),
                    occurrences: Vec::new(),
                });
            grp.occurrences.push(PlannedMcpOccurrence {
                agent_id: agent.id.clone(),
                agent_name: agent.name.clone(),
                name: m.name,
                transport: m.transport,
                enabled: m.enabled,
                extra_fields: m.extra_fields,
                is_hub_existing: false,
            });
        }
    }

    // 若中心仓 `<data_dir>/mcp/` 已有同名定义，也加入比对防止静默覆盖
    for (key, grp) in &mut mcp_groups_map {
        let existing_file = managed
            .mcps
            .get(key)
            .map(|r| r.file_name.clone())
            .unwrap_or_else(|| mcp_file_name_for(&grp.name));
        if let Ok(def) = load_managed_mcp_file(paths, &existing_file) {
            let same_as_all = grp.occurrences.iter().all(|o| o.transport == def.transport);
            if !same_as_all {
                grp.occurrences.push(PlannedMcpOccurrence {
                    agent_id: HUB_VARIANT_AGENT_ID.to_string(),
                    agent_name: "Managed Hub".to_string(),
                    name: def.name,
                    transport: def.transport,
                    enabled: true,
                    extra_fields: BTreeMap::new(),
                    is_hub_existing: true,
                });
            }
        }
    }

    // 检测 MCP 同名不同配置冲突
    for grp in mcp_groups_map.values() {
        let mut distinct_transports: Vec<&McpTransport> = Vec::new();
        for o in &grp.occurrences {
            if !distinct_transports.contains(&&o.transport) {
                distinct_transports.push(&o.transport);
            }
        }
        if distinct_transports.len() > 1 {
            let default_agent = grp
                .occurrences
                .iter()
                .max_by_key(|o| {
                    (
                        o.is_hub_existing,
                        o.enabled,
                        transport_env_or_header_count(&o.transport),
                    )
                })
                .map(|o| o.agent_id.clone())
                .unwrap_or_else(|| grp.occurrences[0].agent_id.clone());

            let variants = grp
                .occurrences
                .iter()
                .map(|o| McpConflictVariant {
                    agent_id: o.agent_id.clone(),
                    agent_name: o.agent_name.clone(),
                    transport: o.transport.clone(),
                    summary: o.transport.summary(),
                    env_or_header_count: transport_env_or_header_count(&o.transport),
                    enabled: o.enabled,
                })
                .collect();

            plan.mcp_conflicts.push(McpMigrationConflict {
                canonical_key: grp.canonical_key.clone(),
                name: grp.name.clone(),
                variants,
                default_choice: ManagedConflictChoice::KeepAgent(default_agent),
            });
        }
    }
    plan.unique_mcp_groups = mcp_groups_map.len();
    plan.mcp_groups = mcp_groups_map.into_values().collect();

    // 3. 统计断链数量（增量修复用）
    if managed.enabled {
        let detected_ids: HashSet<&str> = detected_agents.iter().map(|a| a.id.as_str()).collect();
        for rec in managed.skills.values() {
            let expected = hub_skills_dir.join(&rec.dir_name);
            if !expected.join("SKILL.md").is_file() {
                continue;
            }
            for (aid, b) in &rec.agents {
                if !b.enabled || !detected_ids.contains(aid.as_str()) {
                    continue;
                }
                let link_path = b.target_parent_dir.join(&rec.dir_name);
                let intact = is_symlink(&link_path)
                    && read_link_target(&link_path).is_some_and(|t| paths_equal(&t, &expected));
                if !intact {
                    plan.broken_links_to_repair += 1;
                }
            }
        }
    }

    Ok(plan)
}

/// 执行开启托管或增量归集（写前强制创建一份完整手动 ZIP 备份兜底）
pub fn apply_managed_migration(
    paths: &AppPaths,
    agents: &[AgentProfile],
    current_global_snapshot: &WorkspaceSnapshot,
    plan: &ManagedMigrationPlan,
    resolutions: &ManagedMigrationResolutions,
) -> Result<ManagedMigrationReport> {
    paths.ensure_managed_dirs()?;

    let mut report = ManagedMigrationReport::default();

    // 1. 安全兜底：首次开启托管或存在变更时，先创建完整手动备份包
    let backup_note = if plan.already_enabled {
        "托管仓归集与修复前自动备份"
    } else {
        "开启中心托管模式前自动备份"
    };
    let backup = BackupManager::create_manual_backup_snapshot(paths, current_global_snapshot, backup_note)?;
    report.backup_id = backup.entry_id;

    let mut state = load_managed_state(paths).unwrap_or_default();
    let agent_map: HashMap<&str, &AgentProfile> =
        agents.iter().map(|a| (a.id.as_str(), a)).collect();

    let mut used_skill_keys: HashSet<String> = state.skills.keys().cloned().collect();
    for g in &plan.skill_groups {
        used_skill_keys.insert(g.canonical_key.clone());
    }
    let hub_skills_dir = paths.managed_skills_dir();

    // 2. 迁移去重 Skills -> `<data_dir>/skills/<name>/` + Agent 软链/Junction
    for grp in &plan.skill_groups {
        let choice = resolutions
            .skills
            .get(&grp.canonical_key)
            .cloned()
            .unwrap_or_else(|| {
                let best = grp
                    .occurrences
                    .iter()
                    .max_by_key(|o| (o.is_hub_existing, o.enabled, o.modified_at))
                    .map(|o| o.agent_id.clone())
                    .unwrap_or_else(|| grp.occurrences[0].agent_id.clone());
                ManagedConflictChoice::KeepAgent(best)
            });

        // 构造要落盘的子簇：(目标 dir_name, 选用的源路径, 该簇绑定的真实 Agent occurrences)
        let mut sub_clusters: Vec<(String, PathBuf, Vec<&PlannedSkillOccurrence>)> = Vec::new();
        match choice {
            ManagedConflictChoice::KeepAgent(ref chosen_id) => {
                let chosen_occ = grp
                    .occurrences
                    .iter()
                    .find(|o| &o.agent_id == chosen_id)
                    .unwrap_or(&grp.occurrences[0]);
                let agent_occs: Vec<&PlannedSkillOccurrence> = grp
                    .occurrences
                    .iter()
                    .filter(|o| !o.is_hub_existing)
                    .collect();
                sub_clusters.push((grp.dir_name.clone(), chosen_occ.path.clone(), agent_occs));
            }
            ManagedConflictChoice::SplitAll => {
                // 按内容哈希聚类：最大/最早的簇保留原名，其余差异簇按 agent_id 加后缀共存
                let mut by_hash: Vec<(String, Vec<&PlannedSkillOccurrence>)> = Vec::new();
                for o in &grp.occurrences {
                    if let Some((_, list)) = by_hash.iter_mut().find(|(h, _)| h == &o.exact_hash) {
                        list.push(o);
                    } else {
                        by_hash.push((o.exact_hash.clone(), vec![o]));
                    }
                }
                by_hash.sort_by(|a, b| {
                    let a_hub = a.1.iter().any(|o| o.is_hub_existing);
                    let b_hub = b.1.iter().any(|o| o.is_hub_existing);
                    b_hub
                        .cmp(&a_hub)
                        .then_with(|| b.1.len().cmp(&a.1.len()))
                });
                for (idx, (_, occs)) in by_hash.into_iter().enumerate() {
                    let real_occs: Vec<&PlannedSkillOccurrence> =
                        occs.iter().copied().filter(|o| !o.is_hub_existing).collect();
                    if real_occs.is_empty() {
                        continue;
                    }
                    let src_path = occs[0].path.clone();
                    let final_name = if idx == 0 {
                        grp.dir_name.clone()
                    } else {
                        let suffix = real_occs[0].agent_id.clone();
                        let allocated =
                            allocate_unique_hub_name(&used_skill_keys, &grp.dir_name, &suffix);
                        used_skill_keys.insert(allocated.to_ascii_lowercase());
                        allocated
                    };
                    sub_clusters.push((final_name, src_path, real_occs));
                }
            }
        }

        // 先将所有簇的实体安全写入中心仓 `<data_dir>/skills/<final_name>`，确认成功后才清理原位置并建链
        let mut staged_clusters: Vec<(String, PathBuf, Vec<&PlannedSkillOccurrence>)> = Vec::new();
        for (final_name, src_path, occs) in sub_clusters {
            let canonical_dir = hub_skills_dir.join(&final_name);
            if let Err(e) = replace_canonical_skill_dir(&src_path, &canonical_dir) {
                report.warnings.push(format!(
                    "写入托管 Skill '{}' 失败，已保留原目录: {e}",
                    final_name
                ));
                continue;
            }
            report.skills_canonical += 1;
            staged_clusters.push((final_name, canonical_dir, occs));
        }

        for (final_name, canonical_dir, occs) in staged_clusters {
            let final_key = final_name.to_ascii_lowercase();
            let rec = state
                .skills
                .entry(final_key)
                .or_insert_with(|| ManagedSkillRecord {
                    dir_name: final_name.clone(),
                    agents: BTreeMap::new(),
                });
            rec.dir_name = final_name.clone();

            for occ in occs {
                // 清理旧路径（实体或旧软链或旧隔离仓目录）
                if !paths_equal(&occ.path, &canonical_dir) {
                    if let Err(e) = safe_delete_path(&occ.path, true) {
                        report.warnings.push(format!(
                            "清理 {} / {} 旧目录失败: {e}",
                            occ.agent_name, occ.dir_name
                        ));
                        continue;
                    }
                    if !occ.enabled {
                        remove_disabled_skill_meta_if_exists(&occ.path);
                    }
                }

                // 若因分叉改名，顺带迁移来源追踪记录
                if occ.dir_name != final_name {
                    let scan_hash = compute_skill_scan_hash(&canonical_dir);
                    let _ = inherit_skill_source(
                        paths,
                        &Scope::Global,
                        &occ.agent_id,
                        &occ.dir_name,
                        &Scope::Global,
                        &occ.agent_id,
                        &final_name,
                        &scan_hash,
                    );
                }

                if occ.enabled {
                    let link_path = occ.active_parent_dir.join(&final_name);
                    // 如果目标链接位恰好还有残余（比如另一路径），先安全处理
                    if is_symlink(&link_path) {
                        let _ = remove_symlink_only(&link_path);
                    }
                    match create_dir_link(&canonical_dir, &link_path) {
                        Ok(kind) => {
                            report.skill_links_created += 1;
                            match kind {
                                LinkKind::Symlink => report.skill_symlinks += 1,
                                LinkKind::Junction => report.skill_junctions += 1,
                            }
                            rec.agents.insert(
                                occ.agent_id.clone(),
                                ManagedSkillBinding {
                                    enabled: true,
                                    target_parent_dir: occ.active_parent_dir.clone(),
                                    link_kind: Some(kind),
                                },
                            );
                        }
                        Err(e) => {
                            report.warnings.push(format!(
                                "为 {} 创建 Skill '{}' 链接失败: {e}",
                                occ.agent_name, final_name
                            ));
                            rec.agents.insert(
                                occ.agent_id.clone(),
                                ManagedSkillBinding {
                                    enabled: false,
                                    target_parent_dir: occ.active_parent_dir.clone(),
                                    link_kind: None,
                                },
                            );
                        }
                    }
                } else {
                    report.skill_disabled_kept += 1;
                    rec.agents.insert(
                        occ.agent_id.clone(),
                        ManagedSkillBinding {
                            enabled: false,
                            target_parent_dir: occ.active_parent_dir.clone(),
                            link_kind: None,
                        },
                    );
                }
            }
        }
    }

    // 3. 迁移去重 MCP -> `<data_dir>/mcp/<file>.json` + 各 Agent 异构同步投影
    let mut used_mcp_keys: HashSet<String> = state.mcps.keys().cloned().collect();
    for g in &plan.mcp_groups {
        used_mcp_keys.insert(g.canonical_key.clone());
    }

    for grp in &plan.mcp_groups {
        let choice = resolutions
            .mcps
            .get(&grp.canonical_key)
            .cloned()
            .unwrap_or_else(|| {
                let best = grp
                    .occurrences
                    .iter()
                    .max_by_key(|o| {
                        (
                            o.is_hub_existing,
                            o.enabled,
                            transport_env_or_header_count(&o.transport),
                        )
                    })
                    .map(|o| o.agent_id.clone())
                    .unwrap_or_else(|| grp.occurrences[0].agent_id.clone());
                ManagedConflictChoice::KeepAgent(best)
            });

        let mut sub_clusters: Vec<(String, McpTransport, Vec<&PlannedMcpOccurrence>)> = Vec::new();
        match choice {
            ManagedConflictChoice::KeepAgent(ref chosen_id) => {
                let chosen = grp
                    .occurrences
                    .iter()
                    .find(|o| &o.agent_id == chosen_id)
                    .unwrap_or(&grp.occurrences[0]);
                let real_occs: Vec<&PlannedMcpOccurrence> = grp
                    .occurrences
                    .iter()
                    .filter(|o| !o.is_hub_existing)
                    .collect();
                sub_clusters.push((grp.name.clone(), chosen.transport.clone(), real_occs));
            }
            ManagedConflictChoice::SplitAll => {
                let mut by_transport: Vec<(McpTransport, Vec<&PlannedMcpOccurrence>)> = Vec::new();
                for o in &grp.occurrences {
                    if let Some((_, list)) =
                        by_transport.iter_mut().find(|(t, _)| t == &o.transport)
                    {
                        list.push(o);
                    } else {
                        by_transport.push((o.transport.clone(), vec![o]));
                    }
                }
                by_transport.sort_by(|a, b| {
                    let a_hub = a.1.iter().any(|o| o.is_hub_existing);
                    let b_hub = b.1.iter().any(|o| o.is_hub_existing);
                    b_hub
                        .cmp(&a_hub)
                        .then_with(|| b.1.len().cmp(&a.1.len()))
                });
                for (idx, (tr, occs)) in by_transport.into_iter().enumerate() {
                    let real_occs: Vec<&PlannedMcpOccurrence> =
                        occs.iter().copied().filter(|o| !o.is_hub_existing).collect();
                    if real_occs.is_empty() {
                        continue;
                    }
                    let final_name = if idx == 0 {
                        grp.name.clone()
                    } else {
                        let suffix = real_occs[0].agent_id.clone();
                        let allocated =
                            allocate_unique_hub_name(&used_mcp_keys, &grp.name, &suffix);
                        used_mcp_keys.insert(allocated.to_ascii_lowercase());
                        allocated
                    };
                    sub_clusters.push((final_name, tr, real_occs));
                }
            }
        }

        for (final_name, transport, occs) in sub_clusters {
            let final_key = final_name.to_ascii_lowercase();
            let file_name = state
                .mcps
                .get(&final_key)
                .map(|r| r.file_name.clone())
                .unwrap_or_else(|| mcp_file_name_for(&final_name));
            let def = ManagedMcpFile {
                name: final_name.clone(),
                transport: transport.clone(),
                updated_at: Utc::now(),
            };
            if let Err(e) = save_managed_mcp_file(paths, &file_name, &def) {
                report.warnings.push(format!(
                    "写入托管 MCP '{}' 定义文件失败: {e}",
                    final_name
                ));
                continue;
            }
            report.mcps_canonical += 1;

            let rec = state
                .mcps
                .entry(final_key)
                .or_insert_with(|| ManagedMcpRecord {
                    name: final_name.clone(),
                    file_name: file_name.clone(),
                    agents: BTreeMap::new(),
                });
            rec.name = final_name.clone();
            rec.file_name = file_name.clone();

            for occ in occs {
                let Some(agent) = agent_map.get(occ.agent_id.as_str()) else {
                    continue;
                };
                // 清理旧名或历史暂存记录
                if occ.name != final_name {
                    let _ = remove_native_mcp_entry(agent, &occ.name);
                }
                if let Ok(mut stashed) = load_stashed_mcp(paths, &Scope::Global, &agent.id) {
                    let mut changed = false;
                    if stashed.remove(&occ.name).is_some() {
                        changed = true;
                    }
                    if stashed.remove(&final_name).is_some() {
                        changed = true;
                    }
                    if changed {
                        let _ = save_stashed_mcp(paths, &Scope::Global, &agent.id, &stashed);
                    }
                }

                rec.agents.insert(
                    occ.agent_id.clone(),
                    ManagedMcpBinding {
                        enabled: occ.enabled,
                        extra_fields: occ.extra_fields.clone(),
                    },
                );

                if occ.enabled {
                    let entry = McpServerEntry {
                        name: final_name.clone(),
                        agent_id: agent.id.clone(),
                        scope: Scope::Global,
                        transport: transport.clone(),
                        enabled: true,
                        disabled_via_stash: false,
                        managed: true,
                        extra_fields: occ.extra_fields.clone(),
                        config_path: agent.mcp_config_path.clone().unwrap_or_default(),
                    };
                    if let Err(e) = write_native_mcp_entry(agent, &entry) {
                        report.warnings.push(format!(
                            "同步托管 MCP '{}' 至 {} 失败: {e}",
                            final_name, agent.name
                        ));
                    } else {
                        report.mcp_synced_enabled += 1;
                    }
                } else {
                    let _ = remove_native_mcp_entry(agent, &final_name);
                    report.mcp_disabled_kept += 1;
                }
            }
        }
    }

    // 4. 修复所有已启用但断链的托管 Skill 链接
    for rec in state.skills.values_mut() {
        let canonical_dir = hub_skills_dir.join(&rec.dir_name);
        if !canonical_dir.join("SKILL.md").is_file() {
            continue;
        }
        for (aid, binding) in &mut rec.agents {
            if !binding.enabled || !agent_map.contains_key(aid.as_str()) {
                continue;
            }
            let link_path = binding.target_parent_dir.join(&rec.dir_name);
            let intact = is_symlink(&link_path)
                && read_link_target(&link_path).is_some_and(|t| paths_equal(&t, &canonical_dir));
            if !intact {
                if is_symlink(&link_path) {
                    let _ = remove_symlink_only(&link_path);
                }
                if !link_path.exists() {
                    match create_dir_link(&canonical_dir, &link_path) {
                        Ok(kind) => {
                            binding.link_kind = Some(kind);
                            report.repaired_links += 1;
                        }
                        Err(e) => {
                            report.warnings.push(format!(
                                "修复 {} / {} 软链接失败: {e}",
                                aid, rec.dir_name
                            ));
                        }
                    }
                }
            }
        }
    }

    state.enabled = true;
    if state.enabled_at.is_none() {
        state.enabled_at = Some(Utc::now());
    }
    save_managed_state(paths, &state)?;

    Ok(report)
}

/// 关闭托管模式并将所有软链 Skills 与已禁用 MCP 实体化还原回各 Agent（写前自动备份）
pub fn disable_managed_mode(
    paths: &AppPaths,
    agents: &[AgentProfile],
    current_global_snapshot: &WorkspaceSnapshot,
) -> Result<ManagedDisableReport> {
    let mut state = load_managed_state(paths)?;
    let mut report = ManagedDisableReport::default();
    if !state.enabled {
        return Ok(report);
    }

    let backup = BackupManager::create_manual_backup_snapshot(
        paths,
        current_global_snapshot,
        "关闭托管模式实体化还原前自动备份",
    )?;
    report.backup_id = backup.entry_id;

    let agent_map: HashMap<&str, &AgentProfile> =
        agents.iter().map(|a| (a.id.as_str(), a)).collect();
    let hub_skills_dir = paths.managed_skills_dir();

    // 1. 实体化还原所有托管 Skills
    for rec in state.skills.values() {
        let canonical_dir = hub_skills_dir.join(&rec.dir_name);
        if !canonical_dir.join("SKILL.md").is_file() {
            continue;
        }
        for (aid, binding) in &rec.agents {
            if binding.enabled {
                let link_path = binding.target_parent_dir.join(&rec.dir_name);
                if is_symlink(&link_path) {
                    if let Err(e) = remove_symlink_only(&link_path) {
                        report.warnings.push(format!(
                            "移除 {} / {} 软链失败: {e}",
                            aid, rec.dir_name
                        ));
                        continue;
                    }
                    match copy_dir_recursive(&canonical_dir, &link_path) {
                        Ok(()) => report.skills_materialized += 1,
                        Err(e) => report.warnings.push(format!(
                            "实体化复制 {} / {} 失败: {e}",
                            aid, rec.dir_name
                        )),
                    }
                } else if !link_path.exists()
                    && copy_dir_recursive(&canonical_dir, &link_path).is_ok()
                {
                    report.skills_materialized += 1;
                }
            } else {
                // 已禁用项放回旧隔离仓，确保关闭托管后禁用列表与状态不丢
                let disabled_parent = paths.disabled_skills_dir(&Scope::Global, aid);
                let dst = disabled_parent.join(&rec.dir_name);
                if !dst.exists()
                    && fs::create_dir_all(&disabled_parent).is_ok()
                    && copy_dir_recursive(&canonical_dir, &dst).is_ok()
                {
                    let meta = DisabledSkillMeta {
                        original_parent_dir: binding.target_parent_dir.clone(),
                        disabled_at: Utc::now(),
                    };
                    if let Ok(json) = serde_json::to_string_pretty(&meta) {
                        let _ = atomic_write_bytes(&disabled_meta_path(&dst), json.as_bytes());
                    }
                    report.skills_disabled_restored += 1;
                }
            }
        }
    }

    // 2. 还原已禁用的托管 MCP 到原生 disabled 字段或传统暂存区（已启用项已在原生配置文件中，无需改动）
    for rec in state.mcps.values() {
        let Ok(def) = load_managed_mcp_file(paths, &rec.file_name) else {
            continue;
        };
        for (aid, binding) in &rec.agents {
            if binding.enabled {
                continue;
            }
            let Some(agent) = agent_map.get(aid.as_str()) else {
                continue;
            };
            let entry = McpServerEntry {
                name: def.name.clone(),
                agent_id: agent.id.clone(),
                scope: Scope::Global,
                transport: def.transport.clone(),
                enabled: false,
                disabled_via_stash: matches!(agent.mcp_toggle, McpToggleCapability::ManagedStash),
                managed: false,
                extra_fields: binding.extra_fields.clone(),
                config_path: agent.mcp_config_path.clone().unwrap_or_default(),
            };
            match agent.mcp_toggle {
                McpToggleCapability::NativeEnabled | McpToggleCapability::NativeDisabled => {
                    if let Err(e) = write_native_mcp_entry(agent, &entry) {
                        report.warnings.push(format!(
                            "还原 {} 禁用 MCP '{}' 失败: {e}",
                            agent.name, def.name
                        ));
                    } else {
                        report.mcps_disabled_restored += 1;
                    }
                }
                McpToggleCapability::ManagedStash => {
                    let mut stashed =
                        load_stashed_mcp(paths, &Scope::Global, &agent.id).unwrap_or_default();
                    stashed.insert(entry.name.clone(), entry);
                    if let Err(e) = save_stashed_mcp(paths, &Scope::Global, &agent.id, &stashed) {
                        report.warnings.push(format!(
                            "还原 {} 暂存 MCP '{}' 失败: {e}",
                            agent.name, def.name
                        ));
                    } else {
                        report.mcps_disabled_restored += 1;
                    }
                }
            }
        }
    }

    state.enabled = false;
    save_managed_state(paths, &state)?;
    Ok(report)
}

/// 切换数据目录后，将所有处于启用状态的托管 Skill 软链/Junction 重新指向新数据目录的 `skills/`
pub fn relink_all_managed_skills(paths: &AppPaths) -> Result<usize> {
    let mut state = load_managed_state(paths)?;
    if !state.enabled {
        return Ok(0);
    }
    let hub_dir = paths.managed_skills_dir();
    let mut relinked = 0usize;
    let mut dirty = false;

    for rec in state.skills.values_mut() {
        let new_target = hub_dir.join(&rec.dir_name);
        if !new_target.join("SKILL.md").is_file() {
            continue;
        }
        for binding in rec.agents.values_mut() {
            if !binding.enabled {
                continue;
            }
            let link_path = binding.target_parent_dir.join(&rec.dir_name);
            let already_right = is_symlink(&link_path)
                && read_link_target(&link_path).is_some_and(|t| paths_equal(&t, &new_target));
            if already_right {
                continue;
            }
            if is_symlink(&link_path) {
                let _ = remove_symlink_only(&link_path);
            }
            if !link_path.exists() {
                if let Ok(kind) = create_dir_link(&new_target, &link_path) {
                    binding.link_kind = Some(kind);
                    relinked += 1;
                    dirty = true;
                }
            }
        }
    }
    if dirty {
        let _ = save_managed_state(paths, &state);
    }
    Ok(relinked)
}

// === 托管模式日常操作（Skills：启停 = 增删软链，安装/复制 = 去重入库+建链，删除 = 解绑或清仓） ===

/// 托管模式切换 Skill 启停：启用 = 创建软链/Junction，禁用 = 仅删软链（保留中心仓实体与绑定记录）
pub fn toggle_managed_skill(
    paths: &AppPaths,
    skill: &SkillEntry,
    target_enabled: bool,
) -> Result<PathBuf> {
    let mut state = load_managed_state(paths)?;
    let key = skill.canonical_key();
    let hub_dir = paths.managed_skills_dir();
    let dir_name = state
        .skills
        .get(&key)
        .map(|r| r.dir_name.clone())
        .unwrap_or_else(|| skill.dir_name.clone());
    let canonical_dir = hub_dir.join(&dir_name);

    if !canonical_dir.join("SKILL.md").is_file() {
        return Err(CoreError::SkillNotFound(format!(
            "中心托管仓缺少 Skill 实体: {}",
            canonical_dir.display()
        )));
    }

    let rec = state
        .skills
        .entry(key)
        .or_insert_with(|| ManagedSkillRecord {
            dir_name: dir_name.clone(),
            agents: BTreeMap::new(),
        });

    let target_parent = rec
        .agents
        .get(&skill.agent_id)
        .map(|b| b.target_parent_dir.clone())
        .unwrap_or_else(|| skill.active_parent_dir.clone());

    if !target_enabled {
        // 禁用：仅删除 Agent 目录中的软链/Junction，中心仓完好无损
        let link_path = if is_symlink(&skill.path) {
            skill.path.clone()
        } else {
            target_parent.join(&dir_name)
        };
        if is_symlink(&link_path) {
            remove_symlink_only(&link_path)?;
        }
        rec.agents.insert(
            skill.agent_id.clone(),
            ManagedSkillBinding {
                enabled: false,
                target_parent_dir: target_parent,
                link_kind: None,
            },
        );
        save_managed_state(paths, &state)?;
        Ok(canonical_dir)
    } else {
        // 启用：在 Agent skills 目录创建指向中心仓的软链/Junction
        let link_path = target_parent.join(&dir_name);
        if is_symlink(&link_path) {
            if let Some(existing_target) = read_link_target(&link_path) {
                if paths_equal(&existing_target, &canonical_dir) {
                    let kind = detect_link_kind(&link_path);
                    rec.agents.insert(
                        skill.agent_id.clone(),
                        ManagedSkillBinding {
                            enabled: true,
                            target_parent_dir: target_parent,
                            link_kind: kind,
                        },
                    );
                    save_managed_state(paths, &state)?;
                    return Ok(link_path);
                }
            }
            remove_symlink_only(&link_path)?;
        } else if link_path.exists() {
            return Err(CoreError::AlreadyExists(format!(
                "Agent 激活目录已存在同名实体目录: {}",
                link_path.display()
            )));
        }

        let kind = create_dir_link(&canonical_dir, &link_path)?;
        rec.agents.insert(
            skill.agent_id.clone(),
            ManagedSkillBinding {
                enabled: true,
                target_parent_dir: target_parent,
                link_kind: Some(kind),
            },
        );
        save_managed_state(paths, &state)?;
        Ok(link_path)
    }
}

/// 托管模式安装/复制 Skill 到 Global Agent：去重存入 `<data_dir>/skills/` 并创建软链
pub fn install_skill_dir_managed(
    paths: &AppPaths,
    max_backups: usize,
    source_dir: &Path,
    dir_name: &str,
    target_agent: &AgentProfile,
    resolution: Option<ConflictResolution>,
) -> Result<CopyOutcome> {
    let clean_name = validate_skill_dir_name(dir_name)?;
    if !source_dir.join("SKILL.md").is_file() {
        return Err(CoreError::InvalidInput(format!(
            "源目录缺少 SKILL.md: {}",
            source_dir.display()
        )));
    }
    let primary_dir = target_agent.primary_skills_dir.as_ref().ok_or_else(|| {
        CoreError::InvalidInput(format!("目标 Agent '{}' 不支持 Skills 目录", target_agent.name))
    })?;

    paths.ensure_managed_dirs()?;
    let mut state = load_managed_state(paths)?;
    let hub_dir = paths.managed_skills_dir();
    let key = clean_name.to_ascii_lowercase();
    let (source_hash, _, _) = compute_skill_dir_stats(source_dir)?;

    let existing_canonical_name = state
        .skills
        .get(&key)
        .map(|r| r.dir_name.clone())
        .unwrap_or_else(|| clean_name.clone());
    let canonical_dir = hub_dir.join(&existing_canonical_name);

    // 阶段 1：先完成中心仓与目标 Agent 的冲突检查（不提前落盘，避免冲突/跳过/重命名时在中心仓遗留孤儿目录）
    let mut final_name = existing_canonical_name.clone();
    let mut final_canonical_dir = canonical_dir.clone();
    let mut renamed = false;
    let mut need_write_hub = false;
    let mut backup_hub_before_write = false;

    if canonical_dir.join("SKILL.md").is_file() {
        let same_dir = paths_equal(source_dir, &canonical_dir);
        let target_hash = if same_dir {
            source_hash.clone()
        } else {
            compute_skill_dir_stats(&canonical_dir)
                .map(|(h, _, _)| h)
                .unwrap_or_default()
        };

        if !same_dir && !source_hash.is_empty() && source_hash != target_hash {
            match resolution {
                None => {
                    let existing_enabled = state
                        .skills
                        .get(&key)
                        .and_then(|r| r.agents.get(&target_agent.id))
                        .is_some_and(|b| b.enabled);
                    return Ok(CopyOutcome::Conflict {
                        target_agent_id: target_agent.id.clone(),
                        target_agent_name: target_agent.name.clone(),
                        target_path: canonical_dir,
                        source_hash,
                        target_hash,
                        existing_enabled,
                    });
                }
                Some(ConflictResolution::Skip) => {
                    return Ok(CopyOutcome::Skipped {
                        target_agent_id: target_agent.id.clone(),
                    });
                }
                Some(ConflictResolution::OverwriteWithBackup) => {
                    need_write_hub = true;
                    backup_hub_before_write = true;
                }
                Some(ConflictResolution::Rename) => {
                    let mut used: HashSet<String> = state.skills.keys().cloned().collect();
                    used.insert(existing_canonical_name.to_ascii_lowercase());
                    let new_name = allocate_unique_hub_name(&used, &clean_name, "copy");
                    final_canonical_dir = hub_dir.join(&new_name);
                    final_name = new_name;
                    need_write_hub = true;
                    renamed = true;
                }
            }
        }
    } else {
        need_write_hub = true;
    }

    // 检查目标 Agent 是否已有同名实体或软链（在写入中心仓前完成所有冲突判定）
    let mut target_parent = state
        .skills
        .get(&final_name.to_ascii_lowercase())
        .and_then(|r| r.agents.get(&target_agent.id))
        .map(|b| b.target_parent_dir.clone())
        .unwrap_or_else(|| primary_dir.clone());
    let link_path = target_parent.join(&final_name);

    let mut already_linked_to_canonical = false;
    let mut remove_existing_symlink = false;
    let mut replace_local_dir = false;
    let mut backup_local_dir = false;

    if is_symlink(&link_path) {
        if read_link_target(&link_path)
            .is_some_and(|existing_t| paths_equal(&existing_t, &final_canonical_dir))
        {
            already_linked_to_canonical = true;
        } else {
            remove_existing_symlink = true;
        }
    } else if link_path.is_dir() {
        let local_hash = compute_skill_dir_stats(&link_path)
            .map(|(h, _, _)| h)
            .unwrap_or_default();
        if local_hash != source_hash && resolution != Some(ConflictResolution::OverwriteWithBackup)
        {
            match resolution {
                None => {
                    return Ok(CopyOutcome::Conflict {
                        target_agent_id: target_agent.id.clone(),
                        target_agent_name: target_agent.name.clone(),
                        target_path: link_path,
                        source_hash,
                        target_hash: local_hash,
                        existing_enabled: true,
                    });
                }
                Some(ConflictResolution::Skip) => {
                    return Ok(CopyOutcome::Skipped {
                        target_agent_id: target_agent.id.clone(),
                    });
                }
                Some(ConflictResolution::Rename) => {
                    let mut used: HashSet<String> = state.skills.keys().cloned().collect();
                    used.insert(final_name.to_ascii_lowercase());
                    let new_name = allocate_unique_hub_name(&used, &clean_name, "copy");
                    final_canonical_dir = hub_dir.join(&new_name);
                    final_name = new_name;
                    target_parent = primary_dir.clone();
                    need_write_hub = true;
                    backup_hub_before_write = false;
                    renamed = true;
                }
                Some(ConflictResolution::OverwriteWithBackup) => {}
            }
        } else {
            replace_local_dir = true;
            backup_local_dir = local_hash != source_hash;
        }
    }

    // 阶段 2：所有前置检查均已通过，按安全顺序提交中心仓写入 -> 目标 Agent 清理/建链 -> 状态持久化
    if need_write_hub {
        if backup_hub_before_write {
            BackupManager::backup_directory(
                paths,
                max_backups,
                HUB_VARIANT_AGENT_ID,
                format!("覆盖托管 Skill '{}' 前自动备份", final_name),
                &final_canonical_dir,
            )?;
        }
        replace_canonical_skill_dir(source_dir, &final_canonical_dir)?;
    }

    if already_linked_to_canonical {
        let kind = detect_link_kind(&link_path);
        let rec = state
            .skills
            .entry(final_name.to_ascii_lowercase())
            .or_insert_with(|| ManagedSkillRecord {
                dir_name: final_name.clone(),
                agents: BTreeMap::new(),
            });
        rec.agents.insert(
            target_agent.id.clone(),
            ManagedSkillBinding {
                enabled: true,
                target_parent_dir: target_parent,
                link_kind: kind,
            },
        );
        save_managed_state(paths, &state)?;
        if resolution == Some(ConflictResolution::OverwriteWithBackup) {
            return Ok(CopyOutcome::Installed {
                target_agent_id: target_agent.id.clone(),
                target_path: link_path,
            });
        }
        return Ok(CopyOutcome::SkippedIdentical {
            target_agent_id: target_agent.id.clone(),
        });
    }

    if remove_existing_symlink {
        remove_symlink_only(&link_path)?;
    } else if replace_local_dir {
        if backup_local_dir {
            BackupManager::backup_directory(
                paths,
                max_backups,
                &target_agent.id,
                format!("覆盖本地 Skill '{}' 前自动备份", final_name),
                &link_path,
            )?;
        }
        safe_delete_path(&link_path, true)?;
    }

    let final_link_path = target_parent.join(&final_name);
    let kind = create_dir_link(&final_canonical_dir, &final_link_path)?;
    let rec = state
        .skills
        .entry(final_name.to_ascii_lowercase())
        .or_insert_with(|| ManagedSkillRecord {
            dir_name: final_name.clone(),
            agents: BTreeMap::new(),
        });
    rec.dir_name = final_name.clone();
    rec.agents.insert(
        target_agent.id.clone(),
        ManagedSkillBinding {
            enabled: true,
            target_parent_dir: target_parent,
            link_kind: Some(kind),
        },
    );
    save_managed_state(paths, &state)?;

    if renamed {
        Ok(CopyOutcome::Renamed {
            target_agent_id: target_agent.id.clone(),
            new_dir_name: final_name,
            target_path: final_link_path,
        })
    } else {
        Ok(CopyOutcome::Installed {
            target_agent_id: target_agent.id.clone(),
            target_path: final_link_path,
        })
    }
}

/// 托管模式新建空白 Skill 模板：写入 `<data_dir>/skills/<dir_name>` 并为目标 Agent 建立软链
pub fn create_managed_skill_template(
    paths: &AppPaths,
    target_agent: &AgentProfile,
    dir_name: &str,
    display_name: &str,
    description: &str,
) -> Result<PathBuf> {
    let clean_dir = validate_skill_dir_name(dir_name)?;
    let primary_dir = target_agent.primary_skills_dir.as_ref().ok_or_else(|| {
        CoreError::InvalidInput(format!("目标 Agent '{}' 不支持 Skills 目录", target_agent.name))
    })?;
    paths.ensure_managed_dirs()?;

    let final_name = if display_name.trim().is_empty() {
        clean_dir.as_str()
    } else {
        display_name.trim()
    };
    let final_desc = if description.trim().is_empty() {
        "Describe when the agent should invoke this skill."
    } else {
        description.trim()
    };
    let template = format!(
        "---\nname: {final_name}\ndescription: {final_desc}\n---\n\n# {final_name}\n\n## Instructions\n\nWrite clear step-by-step instructions for the AI agent here.\n"
    );

    let canonical_dir = paths.managed_skills_dir().join(&clean_dir);
    let link_path = primary_dir.join(&clean_dir);
    if link_path.exists() || is_symlink(&link_path) {
        return Err(CoreError::AlreadyExists(format!(
            "目标 Agent '{}' 已存在同名 Skill: {}",
            target_agent.name, clean_dir
        )));
    }

    if canonical_dir.exists() {
        // 多 Agent 连续创建同一空白模板时，若中心仓已存在完全相同的空白模板则直接复用并建链
        let existing_md = canonical_dir.join("SKILL.md");
        let entries_count = fs::read_dir(&canonical_dir)
            .ok()
            .map(|rd| rd.flatten().count())
            .unwrap_or(usize::MAX);
        let same_template = entries_count == 1
            && fs::read(&existing_md)
                .map(|bytes| bytes == template.as_bytes())
                .unwrap_or(false);
        if !same_template {
            return Err(CoreError::AlreadyExists(format!(
                "托管仓已存在同名 Skill: {}",
                clean_dir
            )));
        }
    } else {
        fs::create_dir_all(&canonical_dir).map_err(|e| CoreError::io(&canonical_dir, e))?;
        atomic_write_bytes(&canonical_dir.join("SKILL.md"), template.as_bytes())?;
    }

    let kind = create_dir_link(&canonical_dir, &link_path)?;
    let mut state = load_managed_state(paths)?;
    let rec = state
        .skills
        .entry(clean_dir.to_ascii_lowercase())
        .or_insert_with(|| ManagedSkillRecord {
            dir_name: clean_dir.clone(),
            agents: BTreeMap::new(),
        });
    rec.agents.insert(
        target_agent.id.clone(),
        ManagedSkillBinding {
            enabled: true,
            target_parent_dir: primary_dir.clone(),
            link_kind: Some(kind),
        },
    );
    save_managed_state(paths, &state)?;
    Ok(link_path)
}

/// 仅解除单个 Agent 对某托管 Skill 的软链绑定（保留 `<data_dir>/skills/<name>` 实体）
pub fn unlink_managed_skill_for_agent(paths: &AppPaths, skill: &SkillEntry) -> Result<()> {
    let mut state = load_managed_state(paths)?;
    let key = skill.canonical_key();

    if is_symlink(&skill.path) {
        remove_symlink_only(&skill.path)?;
    } else if let Some(rec) = state.skills.get(&key) {
        if let Some(binding) = rec.agents.get(&skill.agent_id) {
            let candidate = binding.target_parent_dir.join(&rec.dir_name);
            if is_symlink(&candidate) {
                remove_symlink_only(&candidate)?;
            }
        }
    }

    if let Some(rec) = state.skills.get_mut(&key) {
        rec.agents.remove(&skill.agent_id);
        save_managed_state(paths, &state)?;
    }
    let _ = remove_skill_source(paths, &Scope::Global, &skill.agent_id, &skill.dir_name);
    Ok(())
}

/// 从托管中心仓彻底删除 Skill（同步移除所有 Agent 软链接，中心实体进系统回收站或永久删除）
pub fn purge_managed_skill_from_hub(
    paths: &AppPaths,
    dir_name: &str,
    permanent: bool,
) -> Result<()> {
    let mut state = load_managed_state(paths)?;
    let key = dir_name.to_ascii_lowercase();
    let canonical_name = state
        .skills
        .get(&key)
        .map(|r| r.dir_name.clone())
        .unwrap_or_else(|| dir_name.to_string());

    if let Some(rec) = state.skills.remove(&key) {
        for (aid, binding) in &rec.agents {
            let link_path = binding.target_parent_dir.join(&rec.dir_name);
            if is_symlink(&link_path) {
                let _ = remove_symlink_only(&link_path);
            }
            let _ = remove_skill_source(paths, &Scope::Global, aid, &rec.dir_name);
        }
        save_managed_state(paths, &state)?;
    }

    let canonical_dir = paths.managed_skills_dir().join(&canonical_name);
    if canonical_dir.exists() || is_symlink(&canonical_dir) {
        safe_delete_path(&canonical_dir, permanent)?;
    }
    Ok(())
}

// === 托管模式日常操作（MCP：中心 JSON 定义 + 异构无损投影同步） ===

/// 托管模式新增或编辑 MCP：更新 `<data_dir>/mcp/<file>.json` 并自动同步至所有已启用的 Agent
pub fn upsert_managed_mcp(
    paths: &AppPaths,
    max_backups: usize,
    all_global_agents: &[AgentProfile],
    target_agent: &AgentProfile,
    mut entry: McpServerEntry,
) -> Result<()> {
    let clean_name = entry.name.trim().to_string();
    if clean_name.is_empty() {
        return Err(CoreError::InvalidInput("MCP 服务名称不能为空".to_string()));
    }
    entry.name = clean_name.clone();
    paths.ensure_managed_dirs()?;

    let mut state = load_managed_state(paths)?;
    let key = clean_name.to_ascii_lowercase();
    let file_name = state
        .mcps
        .get(&key)
        .map(|r| r.file_name.clone())
        .unwrap_or_else(|| mcp_file_name_for(&clean_name));

    let def = ManagedMcpFile {
        name: clean_name.clone(),
        transport: entry.transport.clone(),
        updated_at: Utc::now(),
    };
    save_managed_mcp_file(paths, &file_name, &def)?;

    let rec = state
        .mcps
        .entry(key)
        .or_insert_with(|| ManagedMcpRecord {
            name: clean_name.clone(),
            file_name: file_name.clone(),
            agents: BTreeMap::new(),
        });
    rec.name = clean_name.clone();
    rec.file_name = file_name;

    rec.agents.insert(
        target_agent.id.clone(),
        ManagedMcpBinding {
            enabled: entry.enabled,
            extra_fields: entry.extra_fields.clone(),
        },
    );

    // 将更新后的中心定义投影同步至所有已启用的绑定 Agent（含目标 Agent）
    let agent_map: HashMap<&str, &AgentProfile> = all_global_agents
        .iter()
        .map(|a| (a.id.as_str(), a))
        .collect();

    for (aid, binding) in &rec.agents {
        let Some(agent) = agent_map.get(aid.as_str()).copied().or_else(|| {
            (aid == &target_agent.id).then_some(target_agent)
        }) else {
            continue;
        };
        if !agent.supports_mcp() {
            continue;
        }
        if let Some(cfg) = &agent.mcp_config_path {
            BackupManager::backup_file(
                paths,
                max_backups,
                &agent.id,
                format!("同步托管 MCP '{}' 前自动备份", clean_name),
                cfg,
            )?;
        }
        if binding.enabled {
            let rendered = McpServerEntry {
                name: clean_name.clone(),
                agent_id: agent.id.clone(),
                scope: Scope::Global,
                transport: def.transport.clone(),
                enabled: true,
                disabled_via_stash: false,
                managed: true,
                extra_fields: binding.extra_fields.clone(),
                config_path: agent.mcp_config_path.clone().unwrap_or_default(),
            };
            write_native_mcp_entry(agent, &rendered)?;
        } else {
            let _ = remove_native_mcp_entry(agent, &clean_name);
        }
        // 清理可能残留的旧暂存记录
        if let Ok(mut stashed) = load_stashed_mcp(paths, &Scope::Global, &agent.id) {
            if stashed.remove(&clean_name).is_some() {
                let _ = save_stashed_mcp(paths, &Scope::Global, &agent.id, &stashed);
            }
        }
    }

    save_managed_state(paths, &state)?;
    Ok(())
}

/// 托管模式开关 MCP：启用 = 投影写入 Agent 配置，禁用 = 从 Agent 配置移除（中心 JSON 保留）
pub fn toggle_managed_mcp(
    paths: &AppPaths,
    max_backups: usize,
    agent: &AgentProfile,
    server_name: &str,
    target_enabled: bool,
) -> Result<()> {
    let mut state = load_managed_state(paths)?;
    let key = server_name.to_ascii_lowercase();

    // 若尚未登记到托管仓（如手动放入 `<data_dir>/mcp/*.json` 或外部刚写入该 Agent 原生配置），先纳管登记
    if !state.mcps.contains_key(&key) {
        if let Some((file_name, def)) = find_unregistered_hub_mcp_file(paths, server_name) {
            state.mcps.insert(
                key.clone(),
                ManagedMcpRecord {
                    name: def.name,
                    file_name,
                    agents: BTreeMap::new(),
                },
            );
        } else {
            let native = read_native_mcp_file(agent, &Scope::Global)?;
            if let Some(found) = native.into_iter().find(|m| m.canonical_key() == key) {
                let file_name = mcp_file_name_for(&found.name);
                save_managed_mcp_file(
                    paths,
                    &file_name,
                    &ManagedMcpFile {
                        name: found.name.clone(),
                        transport: found.transport,
                        updated_at: Utc::now(),
                    },
                )?;
                let mut agents_map = BTreeMap::new();
                agents_map.insert(
                    agent.id.clone(),
                    ManagedMcpBinding {
                        enabled: found.enabled,
                        extra_fields: found.extra_fields,
                    },
                );
                state.mcps.insert(
                    key.clone(),
                    ManagedMcpRecord {
                        name: found.name,
                        file_name,
                        agents: agents_map,
                    },
                );
            } else {
                return Err(CoreError::McpNotFound(server_name.to_string()));
            }
        }
    }

    let rec = state
        .mcps
        .get_mut(&key)
        .ok_or_else(|| CoreError::McpNotFound(server_name.to_string()))?;
    let def = load_managed_mcp_file(paths, &rec.file_name)?;

    if let Some(cfg) = &agent.mcp_config_path {
        BackupManager::backup_file(
            paths,
            max_backups,
            &agent.id,
            format!(
                "{}托管 MCP '{}' 前自动备份",
                if target_enabled { "启用" } else { "禁用" },
                def.name
            ),
            cfg,
        )?;
    }

    let extra_fields = rec
        .agents
        .get(&agent.id)
        .map(|b| b.extra_fields.clone())
        .unwrap_or_default();

    if target_enabled {
        let rendered = McpServerEntry {
            name: def.name.clone(),
            agent_id: agent.id.clone(),
            scope: Scope::Global,
            transport: def.transport,
            enabled: true,
            disabled_via_stash: false,
            managed: true,
            extra_fields: extra_fields.clone(),
            config_path: agent.mcp_config_path.clone().unwrap_or_default(),
        };
        write_native_mcp_entry(agent, &rendered)?;
    } else {
        remove_native_mcp_entry(agent, &def.name)?;
    }

    if let Ok(mut stashed) = load_stashed_mcp(paths, &Scope::Global, &agent.id) {
        if stashed.remove(&def.name).is_some() {
            let _ = save_stashed_mcp(paths, &Scope::Global, &agent.id, &stashed);
        }
    }

    rec.agents.insert(
        agent.id.clone(),
        ManagedMcpBinding {
            enabled: target_enabled,
            extra_fields,
        },
    );
    save_managed_state(paths, &state)?;
    Ok(())
}

/// 托管模式跨 Agent 挂载/复制 MCP：已入库则直接投影给目标 Agent；未入库则先入库再投影
pub fn copy_managed_mcp_to_agent(
    paths: &AppPaths,
    max_backups: usize,
    all_global_agents: &[AgentProfile],
    source: &McpServerEntry,
    target_agent: &AgentProfile,
    overwrite: bool,
) -> Result<bool> {
    if !target_agent.supports_mcp() {
        return Err(CoreError::InvalidInput(format!(
            "目标 Agent '{}' 不支持 MCP 配置",
            target_agent.name
        )));
    }
    let state = load_managed_state(paths)?;
    let key = source.canonical_key();

    if let Some(rec) = state.mcps.get(&key) {
        if rec.agents.contains_key(&target_agent.id) && !overwrite {
            return Ok(false);
        }
        if !overwrite {
            // 直接使用中心仓规范定义启用目标 Agent
            toggle_managed_mcp(paths, max_backups, target_agent, &rec.name, true)?;
            return Ok(true);
        }
    }

    let mut cloned = source.clone();
    cloned.agent_id = target_agent.id.clone();
    cloned.scope = Scope::Global;
    cloned.enabled = true;
    cloned.disabled_via_stash = false;
    cloned.managed = true;
    cloned.extra_fields.clear();
    if let Some(cfg) = &target_agent.mcp_config_path {
        cloned.config_path = cfg.clone();
    }
    upsert_managed_mcp(paths, max_backups, all_global_agents, target_agent, cloned)?;
    Ok(true)
}

/// 仅解除单个 Agent 对某托管 MCP 的挂载（保留 `<data_dir>/mcp/<file>.json` 实体）
pub fn unlink_managed_mcp_for_agent(
    paths: &AppPaths,
    max_backups: usize,
    agent: &AgentProfile,
    server_name: &str,
) -> Result<()> {
    if let Some(cfg) = &agent.mcp_config_path {
        BackupManager::backup_file(
            paths,
            max_backups,
            &agent.id,
            format!("移除托管 MCP '{}' 前自动备份", server_name),
            cfg,
        )?;
    }
    let _ = remove_native_mcp_entry(agent, server_name);
    if let Ok(mut stashed) = load_stashed_mcp(paths, &Scope::Global, &agent.id) {
        if stashed.remove(server_name).is_some() {
            let _ = save_stashed_mcp(paths, &Scope::Global, &agent.id, &stashed);
        }
    }

    let mut state = load_managed_state(paths)?;
    let key = server_name.to_ascii_lowercase();
    if let Some(rec) = state.mcps.get_mut(&key) {
        rec.agents.remove(&agent.id);
        save_managed_state(paths, &state)?;
    }
    let _ = remove_mcp_source(paths, &Scope::Global, &agent.id, server_name);
    Ok(())
}

/// 从托管中心仓彻底删除 MCP（同步从所有 Agent 原生配置移除，并将 `<data_dir>/mcp/<file>.json` 移入回收站或彻底删除）
pub fn purge_managed_mcp_from_hub(
    paths: &AppPaths,
    max_backups: usize,
    all_global_agents: &[AgentProfile],
    server_name: &str,
    permanent: bool,
) -> Result<()> {
    let mut state = load_managed_state(paths)?;
    let key = server_name.to_ascii_lowercase();
    let agent_map: HashMap<&str, &AgentProfile> = all_global_agents
        .iter()
        .map(|a| (a.id.as_str(), a))
        .collect();

    let file_name = if let Some(rec) = state.mcps.remove(&key) {
        for aid in rec.agents.keys() {
            if let Some(agent) = agent_map.get(aid.as_str()) {
                if let Some(cfg) = &agent.mcp_config_path {
                    let _ = BackupManager::backup_file(
                        paths,
                        max_backups,
                        &agent.id,
                        format!("彻底删除托管 MCP '{}' 前自动备份", rec.name),
                        cfg,
                    );
                }
                let _ = remove_native_mcp_entry(agent, &rec.name);
                if let Ok(mut stashed) = load_stashed_mcp(paths, &Scope::Global, &agent.id) {
                    if stashed.remove(&rec.name).is_some() {
                        let _ = save_stashed_mcp(paths, &Scope::Global, &agent.id, &stashed);
                    }
                }
            }
            let _ = remove_mcp_source(paths, &Scope::Global, aid, &rec.name);
        }
        save_managed_state(paths, &state)?;
        rec.file_name
    } else if let Some((fname, _)) = find_unregistered_hub_mcp_file(paths, server_name) {
        fname
    } else {
        mcp_file_name_for(server_name)
    };

    let def_file = paths.managed_mcp_dir().join(&file_name);
    if def_file.exists() || is_symlink(&def_file) {
        safe_delete_path(&def_file, permanent)?;
    }
    Ok(())
}

/// 将指定托管 MCP 的最新中心定义重新投影同步至所有已启用的 Global Agent
pub fn sync_managed_mcp_to_enabled_agents(
    paths: &AppPaths,
    max_backups: usize,
    all_global_agents: &[AgentProfile],
    server_name: &str,
) -> Result<usize> {
    let state = load_managed_state(paths)?;
    if !state.enabled {
        return Ok(0);
    }
    let key = server_name.to_ascii_lowercase();
    let Some(rec) = state.mcps.get(&key) else {
        return Ok(0);
    };
    let def = load_managed_mcp_file(paths, &rec.file_name)?;
    let agent_map: HashMap<&str, &AgentProfile> = all_global_agents
        .iter()
        .map(|a| (a.id.as_str(), a))
        .collect();
    let mut synced = 0usize;
    for (aid, binding) in &rec.agents {
        if !binding.enabled {
            continue;
        }
        let Some(agent) = agent_map.get(aid.as_str()) else {
            continue;
        };
        if !agent.supports_mcp() {
            continue;
        }
        if let Some(cfg) = &agent.mcp_config_path {
            let _ = BackupManager::backup_file(
                paths,
                max_backups,
                &agent.id,
                format!("同步托管 MCP '{}' 前自动备份", def.name),
                cfg,
            );
        }
        let rendered = McpServerEntry {
            name: def.name.clone(),
            agent_id: agent.id.clone(),
            scope: Scope::Global,
            transport: def.transport.clone(),
            enabled: true,
            disabled_via_stash: false,
            managed: true,
            extra_fields: binding.extra_fields.clone(),
            config_path: agent.mcp_config_path.clone().unwrap_or_default(),
        };
        write_native_mcp_entry(agent, &rendered)?;
        synced += 1;
    }
    Ok(synced)
}

/// 托管模式：一键对所有已检测且支持 Skills 的 Global Agent 统一启用或禁用指定 Skill（启用=全端建链，禁用=全端删链并保留中心仓）
pub fn set_managed_skill_for_all_agents(
    paths: &AppPaths,
    all_global_agents: &[AgentProfile],
    dir_name: &str,
    target_enabled: bool,
) -> Result<usize> {
    let mut state = load_managed_state(paths)?;
    if !state.enabled {
        return Err(CoreError::InvalidInput("中心仓托管模式尚未开启".to_string()));
    }
    let key = dir_name.to_ascii_lowercase();
    let canonical_name = state
        .skills
        .get(&key)
        .map(|r| r.dir_name.clone())
        .unwrap_or_else(|| dir_name.to_string());
    let canonical_dir = paths.managed_skills_dir().join(&canonical_name);
    if !canonical_dir.join("SKILL.md").is_file() {
        return Err(CoreError::SkillNotFound(format!(
            "中心托管仓中不存在 Skill: {canonical_name}"
        )));
    }

    let rec = state
        .skills
        .entry(key)
        .or_insert_with(|| ManagedSkillRecord {
            dir_name: canonical_name.clone(),
            agents: BTreeMap::new(),
        });
    rec.dir_name = canonical_name.clone();

    let mut affected = 0usize;
    if target_enabled {
        for agent in all_global_agents {
            if !agent.detected || !agent.supports_skills() {
                continue;
            }
            let Some(primary_dir) = &agent.primary_skills_dir else {
                continue;
            };
            let target_parent = rec
                .agents
                .get(&agent.id)
                .map(|b| b.target_parent_dir.clone())
                .unwrap_or_else(|| primary_dir.clone());
            let link_path = target_parent.join(&canonical_name);

            if is_symlink(&link_path) {
                if read_link_target(&link_path)
                    .is_some_and(|t| paths_equal(&t, &canonical_dir))
                {
                    let kind = detect_link_kind(&link_path);
                    let was_disabled = rec
                        .agents
                        .get(&agent.id)
                        .map(|b| !b.enabled)
                        .unwrap_or(true);
                    rec.agents.insert(
                        agent.id.clone(),
                        ManagedSkillBinding {
                            enabled: true,
                            target_parent_dir: target_parent,
                            link_kind: kind,
                        },
                    );
                    if was_disabled {
                        affected += 1;
                    }
                    continue;
                }
                let _ = remove_symlink_only(&link_path);
            } else if link_path.exists() {
                // 不静默覆盖外部未纳管的实体目录
                continue;
            }

            if let Ok(kind) = create_dir_link(&canonical_dir, &link_path) {
                rec.agents.insert(
                    agent.id.clone(),
                    ManagedSkillBinding {
                        enabled: true,
                        target_parent_dir: target_parent,
                        link_kind: Some(kind),
                    },
                );
                affected += 1;
            }
        }
    } else {
        for binding in rec.agents.values_mut() {
            let link_path = binding.target_parent_dir.join(&canonical_name);
            if is_symlink(&link_path) {
                let _ = remove_symlink_only(&link_path);
                affected += 1;
            } else if binding.enabled {
                affected += 1;
            }
            binding.enabled = false;
            binding.link_kind = None;
        }
    }

    save_managed_state(paths, &state)?;
    Ok(affected)
}

/// 托管模式：一键对所有已检测且支持 MCP 的 Global Agent 统一启用或禁用指定 MCP（启用=全端异构写入，禁用=全端移除并保留中心 JSON）
pub fn set_managed_mcp_for_all_agents(
    paths: &AppPaths,
    max_backups: usize,
    all_global_agents: &[AgentProfile],
    server_name: &str,
    target_enabled: bool,
) -> Result<usize> {
    let mut state = load_managed_state(paths)?;
    if !state.enabled {
        return Err(CoreError::InvalidInput("中心仓托管模式尚未开启".to_string()));
    }
    let key = server_name.to_ascii_lowercase();
    if !state.mcps.contains_key(&key) {
        if let Some((file_name, def)) = find_unregistered_hub_mcp_file(paths, server_name) {
            state.mcps.insert(
                key.clone(),
                ManagedMcpRecord {
                    name: def.name,
                    file_name,
                    agents: BTreeMap::new(),
                },
            );
        }
    }
    let rec = state
        .mcps
        .get_mut(&key)
        .ok_or_else(|| CoreError::McpNotFound(server_name.to_string()))?;
    let def = load_managed_mcp_file(paths, &rec.file_name)?;
    let agent_map: HashMap<&str, &AgentProfile> = all_global_agents
        .iter()
        .map(|a| (a.id.as_str(), a))
        .collect();

    let mut affected = 0usize;
    if target_enabled {
        for agent in all_global_agents {
            if !agent.detected || !agent.supports_mcp() {
                continue;
            }
            let extra_fields = rec
                .agents
                .get(&agent.id)
                .map(|b| b.extra_fields.clone())
                .unwrap_or_default();
            if let Some(cfg) = &agent.mcp_config_path {
                let _ = BackupManager::backup_file(
                    paths,
                    max_backups,
                    &agent.id,
                    format!("全端启用托管 MCP '{}' 前自动备份", def.name),
                    cfg,
                );
            }
            let rendered = McpServerEntry {
                name: def.name.clone(),
                agent_id: agent.id.clone(),
                scope: Scope::Global,
                transport: def.transport.clone(),
                enabled: true,
                disabled_via_stash: false,
                managed: true,
                extra_fields: extra_fields.clone(),
                config_path: agent.mcp_config_path.clone().unwrap_or_default(),
            };
            write_native_mcp_entry(agent, &rendered)?;
            if let Ok(mut stashed) = load_stashed_mcp(paths, &Scope::Global, &agent.id) {
                if stashed.remove(&def.name).is_some() {
                    let _ = save_stashed_mcp(paths, &Scope::Global, &agent.id, &stashed);
                }
            }
            let was_disabled = rec
                .agents
                .get(&agent.id)
                .map(|b| !b.enabled)
                .unwrap_or(true);
            rec.agents.insert(
                agent.id.clone(),
                ManagedMcpBinding {
                    enabled: true,
                    extra_fields,
                },
            );
            if was_disabled {
                affected += 1;
            }
        }
    } else {
        for (aid, binding) in &mut rec.agents {
            if let Some(agent) = agent_map.get(aid.as_str()) {
                if let Some(cfg) = &agent.mcp_config_path {
                    let _ = BackupManager::backup_file(
                        paths,
                        max_backups,
                        &agent.id,
                        format!("全端禁用托管 MCP '{}' 前自动备份", def.name),
                        cfg,
                    );
                }
                let removed = remove_native_mcp_entry(agent, &def.name).unwrap_or(false);
                if removed || binding.enabled {
                    affected += 1;
                }
            }
            binding.enabled = false;
        }
    }

    save_managed_state(paths, &state)?;
    Ok(affected)
}
