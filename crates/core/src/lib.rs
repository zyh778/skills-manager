pub mod adapters;
pub mod autostart;
pub mod error;
pub mod managed;
pub mod mcp;
pub mod model;
pub mod registry;
pub mod safety;
pub mod skills;
pub mod store;
pub mod updater;
pub mod watcher;

pub use adapters::EnvPaths;
pub use autostart::{query_auto_start_enabled, sync_auto_start};
pub use error::{CoreError, Result};
pub use managed::{
    is_managed_enabled, load_managed_state, sync_managed_mcp_to_enabled_agents,
    ManagedConflictChoice, ManagedDisableReport, ManagedHubState, ManagedMcpBinding,
    ManagedMcpFile, ManagedMcpRecord, ManagedMigrationPlan, ManagedMigrationReport,
    ManagedMigrationResolutions, ManagedSkillBinding, ManagedSkillRecord, McpConflictVariant,
    McpMigrationConflict, SkillConflictVariant, SkillMigrationConflict, HUB_VARIANT_AGENT_ID,
};
pub use model::*;
pub use registry::{
    check_app_update, curated_mcps, curated_skills, derive_skill_dir_aliases,
    detect_binary_available, fetch_skill_preview, is_newer_semver, materialize_mcp_transport,
    probe_github_connection, query_mcp_store, query_skills_store, sort_mcp_store_items,
    sort_skill_store_items, GithubQuotaProbeResult, McpStoreResponse, SkillStoreResponse,
};
pub use safety::{BackupManager, ManualBackupSummary, ManualRestoreSummary};
pub use skills::{
    ConflictResolution, CopyOutcome, ParsedGitSpec, SkillCandidate, StagedSkillBundle,
};
pub use store::{
    clear_store_cache, compute_storage_stats, expand_user_path, load_custom_data_dir,
    migrate_data_dir, save_custom_data_dir, AppPaths, DataDirSwitchOutcome, StorageStats,
};
pub use updater::{
    apply_mcp_update, apply_skill_updates, bind_mcp_registry_source, bind_skill_git_source,
    check_single_mcp_update, check_workspace_updates, find_linked_mcp_peers,
    find_linked_skill_peers, infer_mcp_source, load_sources, mcp_source_key, record_mcp_source,
    record_skill_source, save_sources, should_run_auto_check, skill_source_key, McpUpgradeMode,
    SkillUpdateBatchOutcome, SkillUpdateTarget,
};
pub use watcher::{WatchPlan, WorkspaceWatcher};

use std::collections::HashMap;

/// 核心业务门面（无任何 GUI 依赖）
#[derive(Debug, Clone)]
pub struct CoreEngine {
    pub env: EnvPaths,
    pub paths: AppPaths,
}

impl CoreEngine {
    pub fn new() -> Result<Self> {
        let env = EnvPaths::detect()
            .ok_or_else(|| CoreError::InvalidInput("无法定位用户目录环境".to_string()))?;
        let paths = AppPaths::resolve_active()?;
        paths.ensure_dirs()?;
        Ok(Self { env, paths })
    }

    pub fn with_paths(env: EnvPaths, paths: AppPaths) -> Result<Self> {
        paths.ensure_dirs()?;
        Ok(Self { env, paths })
    }

    /// 切换自定义数据目录（传入 None 表示恢复默认 ~/.skills-manager），无损迁移并立即生效
    pub fn switch_data_dir(
        &mut self,
        custom_dir: Option<&std::path::Path>,
    ) -> Result<DataDirSwitchOutcome> {
        let target_root = match custom_dir {
            Some(dir) => dir.to_path_buf(),
            None => AppPaths::default_root()?,
        };
        let outcome = store::migrate_data_dir(&self.paths, &target_root)?;
        let persist_opt = match custom_dir {
            Some(_) => {
                let default_root = AppPaths::default_root().ok();
                let target_canon =
                    std::fs::canonicalize(&target_root).unwrap_or_else(|_| target_root.clone());
                let is_default = default_root.as_ref().is_some_and(|def| {
                    let def_canon = std::fs::canonicalize(def).unwrap_or_else(|_| def.clone());
                    def_canon == target_canon
                });
                if is_default {
                    None
                } else {
                    Some(target_root.as_path())
                }
            }
            None => None,
        };
        store::save_custom_data_dir(persist_opt)?;
        self.paths = AppPaths::with_root(target_root);
        self.paths.ensure_dirs()?;
        // 若托管模式处于开启状态，自动把所有启用中的 Agent 软链接/Junction 重指向新数据目录
        let _ = managed::relink_all_managed_skills(&self.paths);
        Ok(outcome)
    }

    pub fn load_settings(&self) -> Result<AppSettings> {
        store::load_settings(&self.paths)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        store::save_settings(&self.paths, settings)
    }

    pub fn discover_agents(&self, scope: &Scope, settings: &AppSettings) -> Vec<AgentProfile> {
        adapters::discover_agents(&self.env, scope, &settings.custom_agents)
    }

    /// 仅返回当前设备上实际已安装/存在的 Agent
    pub fn discover_detected_agents(
        &self,
        scope: &Scope,
        settings: &AppSettings,
    ) -> Vec<AgentProfile> {
        self.discover_agents(scope, settings)
            .into_iter()
            .filter(|a| a.detected)
            .collect()
    }

    /// 扫描指定作用域的完整工作区快照（仅扫描并保留本机已检测到的 Agent）
    pub fn scan_workspace(&self, scope: &Scope, settings: &AppSettings) -> WorkspaceSnapshot {
        let agents = self.discover_detected_agents(scope, settings);
        let managed_state = managed::load_managed_state(&self.paths).unwrap_or_default();

        // 托管模式预热中心仓 Skills 哈希缓存，多 Agent 共享只读副本（避免 N 个 Agent 重复哈希同一中心仓目录）
        let shared_hub_hashes: HashMap<std::path::PathBuf, (String, usize, u64)> =
            if managed_state.enabled && matches!(scope, Scope::Global) {
                let hub_dir = self.paths.managed_skills_dir();
                let mut pre = HashMap::new();
                if let Ok(rd) = std::fs::read_dir(&hub_dir) {
                    for entry in rd.flatten() {
                        let dir = entry.path();
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with('.') || !dir.join("SKILL.md").is_file() {
                            continue;
                        }
                        let stats = skills::compute_skill_scan_entry_stats(&dir);
                        let canon = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
                        let stripped = safety::strip_verbatim_prefix(&canon);
                        pre.insert(canon, stats.clone());
                        pre.insert(stripped, stats);
                    }
                }
                pre
            } else {
                HashMap::new()
            };

        let per_agent_results: Vec<(Vec<SkillEntry>, Vec<McpServerEntry>, Option<String>)> =
            std::thread::scope(|s| {
                let handles: Vec<_> = agents
                    .iter()
                    .map(|agent| {
                        let paths = &self.paths;
                        let managed_ref = &managed_state;
                        let pre_cache = &shared_hub_hashes;
                        s.spawn(move || {
                            let mut hash_cache = pre_cache.clone();
                            let sk = skills::scan_agent_skills_with_managed(
                                paths,
                                managed_ref,
                                agent,
                                scope,
                                &mut hash_cache,
                            );
                            match mcp::scan_agent_mcp_with_managed(paths, managed_ref, agent, scope)
                            {
                                Ok(mcps) => (sk, mcps, None),
                                Err(e) => (
                                    sk,
                                    Vec::new(),
                                    Some(format!("读取 {} MCP 失败: {e}", agent.name)),
                                ),
                            }
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap_or_default())
                    .collect()
            });

        let mut skills = Vec::new();
        let mut mcp_servers = Vec::new();
        let mut warnings = Vec::new();
        for (sk, mcps, warn) in per_agent_results {
            skills.extend(sk);
            mcp_servers.extend(mcps);
            if let Some(w) = warn {
                warnings.push(w);
            }
        }

        let (hub_only_skills, hub_only_mcps) = if managed_state.enabled && matches!(scope, Scope::Global) {
            let bound_skill_keys: std::collections::HashSet<String> =
                skills.iter().map(|s| s.canonical_key()).collect();
            let bound_mcp_keys: std::collections::HashSet<String> =
                mcp_servers.iter().map(|m| m.canonical_key()).collect();
            (
                managed::scan_hub_only_skills(&self.paths, &managed_state, &bound_skill_keys),
                managed::scan_hub_only_mcps(&self.paths, &managed_state, &bound_mcp_keys),
            )
        } else {
            (Vec::new(), Vec::new())
        };

        let managed_overview = managed::compute_managed_overview(
            &self.paths,
            &managed_state,
            scope,
            &agents,
            &skills,
            &mcp_servers,
        );

        WorkspaceSnapshot {
            scope: Some(scope.clone()),
            agents,
            skills,
            mcp_servers,
            hub_only_skills,
            hub_only_mcps,
            managed: managed_overview,
            warnings,
        }
    }

    /// 统计同名 Skill 在不同 Agent 间是否存在内容差异（key -> 是否有多个不同哈希）
    pub fn skill_diff_map(skills: &[SkillEntry]) -> HashMap<String, bool> {
        let mut hashes_by_key: HashMap<String, HashSetRef> = HashMap::new();
        for s in skills {
            if s.origin.is_read_only() || s.content_hash.is_empty() {
                continue;
            }
            let entry = hashes_by_key.entry(s.canonical_key()).or_default();
            entry.insert(&s.content_hash);
        }
        hashes_by_key
            .into_iter()
            .map(|(k, v)| (k, v.has_conflict()))
            .collect()
    }

    pub fn toggle_skill(&self, skill: &SkillEntry, target_enabled: bool) -> Result<std::path::PathBuf> {
        skills::toggle_skill(&self.paths, skill, target_enabled)
    }

    pub fn delete_skill(&self, skill: &SkillEntry, permanent: bool) -> Result<()> {
        if matches!(skill.scope, Scope::Global)
            && skill.origin.is_managed()
            && managed::is_managed_enabled(&self.paths)
        {
            return managed::unlink_managed_skill_for_agent(&self.paths, skill);
        }
        skills::delete_skill(skill, permanent)?;
        let _ = updater::remove_skill_source(&self.paths, &skill.scope, &skill.agent_id, &skill.dir_name);
        Ok(())
    }

    /// 从中心托管仓彻底删除 Skill（同步解除全部 Agent 软链，实体进回收站或永久删除）
    pub fn delete_managed_skill_from_hub(&self, dir_name: &str, permanent: bool) -> Result<()> {
        managed::purge_managed_skill_from_hub(&self.paths, dir_name, permanent)
    }

    pub fn copy_skill_to_agent(
        &self,
        settings: &AppSettings,
        source_skill: &SkillEntry,
        target_agent: &AgentProfile,
        target_scope: &Scope,
        resolution: Option<ConflictResolution>,
    ) -> Result<CopyOutcome> {
        let outcome = skills::copy_skill_to_agent(
            &self.paths,
            settings.effective_auto_backup_limit(),
            source_skill,
            target_agent,
            target_scope,
            resolution,
        )?;
        match &outcome {
            CopyOutcome::Installed { .. } => {
                let _ = updater::inherit_skill_source(
                    &self.paths,
                    &source_skill.scope,
                    &source_skill.agent_id,
                    &source_skill.dir_name,
                    target_scope,
                    &target_agent.id,
                    &source_skill.dir_name,
                    &source_skill.content_hash,
                );
            }
            CopyOutcome::Renamed { new_dir_name, .. } => {
                let _ = updater::inherit_skill_source(
                    &self.paths,
                    &source_skill.scope,
                    &source_skill.agent_id,
                    &source_skill.dir_name,
                    target_scope,
                    &target_agent.id,
                    new_dir_name,
                    &source_skill.content_hash,
                );
            }
            _ => {}
        }
        Ok(outcome)
    }

    pub fn copy_skill_dir_to_agent(
        &self,
        settings: &AppSettings,
        source_dir: &std::path::Path,
        dir_name: &str,
        target_agent: &AgentProfile,
        target_scope: &Scope,
        resolution: Option<ConflictResolution>,
    ) -> Result<CopyOutcome> {
        skills::copy_skill_dir_to_agent(
            &self.paths,
            settings.effective_auto_backup_limit(),
            source_dir,
            dir_name,
            target_agent,
            target_scope,
            resolution,
        )
    }

    pub fn create_skill_template(
        &self,
        target_agent: &AgentProfile,
        dir_name: &str,
        display_name: &str,
        description: &str,
    ) -> Result<std::path::PathBuf> {
        skills::create_skill_template(target_agent, dir_name, display_name, description)
    }

    pub fn create_skill_template_in_scope(
        &self,
        scope: &Scope,
        target_agent: &AgentProfile,
        dir_name: &str,
        display_name: &str,
        description: &str,
    ) -> Result<std::path::PathBuf> {
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            return managed::create_managed_skill_template(
                &self.paths,
                target_agent,
                dir_name,
                display_name,
                description,
            );
        }
        skills::create_skill_template(target_agent, dir_name, display_name, description)
    }

    // === 中心仓托管模式（Global 作用域去重托管与实体化回退） ===

    pub fn is_managed_mode_enabled(&self) -> bool {
        managed::is_managed_enabled(&self.paths)
    }

    pub fn plan_managed_migration(&self, settings: &AppSettings) -> Result<ManagedMigrationPlan> {
        let agents = self.discover_detected_agents(&Scope::Global, settings);
        managed::plan_managed_migration(&self.paths, &agents)
    }

    pub fn apply_managed_migration(
        &self,
        settings: &AppSettings,
        plan: &ManagedMigrationPlan,
        resolutions: &ManagedMigrationResolutions,
    ) -> Result<ManagedMigrationReport> {
        let global_snap = self.scan_workspace(&Scope::Global, settings);
        managed::apply_managed_migration(
            &self.paths,
            &global_snap.agents,
            &global_snap,
            plan,
            resolutions,
        )
    }

    pub fn disable_managed_mode(&self, settings: &AppSettings) -> Result<ManagedDisableReport> {
        let global_snap = self.scan_workspace(&Scope::Global, settings);
        managed::disable_managed_mode(&self.paths, &global_snap.agents, &global_snap)
    }

    /// 跨所有 Agent 一键启用或禁用指定 Skill（托管 Global 下全端建/删软链；非托管模式按现有实例批量启停）
    pub fn set_skill_enabled_all_agents(
        &self,
        settings: &AppSettings,
        scope: &Scope,
        dir_name: &str,
        target_enabled: bool,
    ) -> Result<usize> {
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            let hub_dir = self.paths.managed_skills_dir().join(dir_name);
            if hub_dir.join("SKILL.md").is_file() {
                let agents = self.discover_detected_agents(&Scope::Global, settings);
                return managed::set_managed_skill_for_all_agents(
                    &self.paths,
                    &agents,
                    dir_name,
                    target_enabled,
                );
            }
        }
        let snap = self.scan_workspace(scope, settings);
        let key = dir_name.to_ascii_lowercase();
        let mut count = 0usize;
        for sk in &snap.skills {
            if sk.canonical_key() == key
                && !sk.origin.is_read_only()
                && sk.enabled != target_enabled
                && self.toggle_skill(sk, target_enabled).is_ok()
            {
                count += 1;
            }
        }
        Ok(count)
    }

    /// 跨所有 Agent 一键启用或禁用指定 MCP（托管 Global 下全端同步写入/移除；非托管模式按现有实例批量启停）
    pub fn set_mcp_enabled_all_agents(
        &self,
        settings: &AppSettings,
        scope: &Scope,
        server_name: &str,
        target_enabled: bool,
    ) -> Result<usize> {
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            let state = managed::load_managed_state(&self.paths).unwrap_or_default();
            if managed::has_managed_mcp_definition(&self.paths, &state, server_name) {
                let agents = self.discover_detected_agents(&Scope::Global, settings);
                return managed::set_managed_mcp_for_all_agents(
                    &self.paths,
                    settings.effective_auto_backup_limit(),
                    &agents,
                    server_name,
                    target_enabled,
                );
            }
        }
        let snap = self.scan_workspace(scope, settings);
        let key = server_name.to_ascii_lowercase();
        let mut count = 0usize;
        for m in &snap.mcp_servers {
            if m.canonical_key() == key && m.enabled != target_enabled {
                if let Some(agent) = snap.agents.iter().find(|a| a.id == m.agent_id) {
                    if self
                        .toggle_mcp_server(settings, agent, scope, &m.name, target_enabled)
                        .is_ok()
                    {
                        count += 1;
                    }
                }
            }
        }
        Ok(count)
    }

    /// 跨所有 Agent（及中心托管仓）一键统一删除指定 Skill
    pub fn delete_skill_across_all_agents(
        &self,
        settings: &AppSettings,
        scope: &Scope,
        dir_name: &str,
        permanent: bool,
    ) -> Result<usize> {
        let mut removed = 0usize;
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            let hub_dir = self.paths.managed_skills_dir().join(dir_name);
            let state = managed::load_managed_state(&self.paths).unwrap_or_default();
            if hub_dir.exists()
                || safety::is_symlink(&hub_dir)
                || state.skills.contains_key(&dir_name.to_ascii_lowercase())
            {
                self.delete_managed_skill_from_hub(dir_name, permanent)?;
                removed += 1;
            }
        }
        let snap = self.scan_workspace(scope, settings);
        let key = dir_name.to_ascii_lowercase();
        for sk in &snap.skills {
            if sk.canonical_key() == key
                && !sk.origin.is_read_only()
                && self.delete_skill(sk, permanent).is_ok()
            {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// 跨所有 Agent（及中心托管仓）一键统一删除指定 MCP
    pub fn delete_mcp_across_all_agents(
        &self,
        settings: &AppSettings,
        scope: &Scope,
        server_name: &str,
        permanent: bool,
    ) -> Result<usize> {
        let mut removed = 0usize;
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            let state = managed::load_managed_state(&self.paths).unwrap_or_default();
            if state.mcps.contains_key(&server_name.to_ascii_lowercase()) {
                self.delete_managed_mcp_from_hub(settings, server_name, permanent)?;
                removed += 1;
            }
        }
        let snap = self.scan_workspace(scope, settings);
        let key = server_name.to_ascii_lowercase();
        for m in &snap.mcp_servers {
            if m.canonical_key() == key {
                if let Some(agent) = snap.agents.iter().find(|a| a.id == m.agent_id) {
                    if self
                        .delete_mcp_server(settings, agent, scope, &m.name)
                        .is_ok()
                    {
                        removed += 1;
                    }
                }
            }
        }
        Ok(removed)
    }

    pub fn list_backups(&self) -> Result<Vec<BackupEntry>> {
        BackupManager::list_backups(&self.paths)
    }

    pub fn list_manual_backups(&self) -> Result<Vec<BackupEntry>> {
        BackupManager::list_manual_backups(&self.paths)
    }

    pub fn restore_backup(&self, settings: &AppSettings, backup_id: &str) -> Result<BackupEntry> {
        BackupManager::restore_backup(
            &self.paths,
            settings.effective_auto_backup_limit(),
            backup_id,
        )
    }

    pub fn create_manual_backup(
        &self,
        snapshot: &WorkspaceSnapshot,
        note: impl Into<String>,
    ) -> Result<ManualBackupSummary> {
        BackupManager::create_manual_backup_snapshot(&self.paths, snapshot, note)
    }

    pub fn export_manual_backup(
        &self,
        snapshot: &WorkspaceSnapshot,
        dest_zip: &std::path::Path,
        note: impl Into<String>,
    ) -> Result<ManualBackupSummary> {
        BackupManager::export_manual_backup_zip(&self.paths, snapshot, dest_zip, note)
    }

    pub fn restore_manual_backup_zip(
        &self,
        settings: &AppSettings,
        zip_path: &std::path::Path,
    ) -> Result<ManualRestoreSummary> {
        BackupManager::restore_manual_backup_zip(
            &self.paths,
            settings.effective_auto_backup_limit(),
            zip_path,
        )
    }

    pub fn delete_backup(&self, backup_id: &str) -> Result<()> {
        BackupManager::delete_backup(&self.paths, backup_id)
    }

    pub fn clear_all_backups(&self) -> Result<usize> {
        BackupManager::clear_all_backups(&self.paths)
    }

    pub fn storage_stats(&self) -> StorageStats {
        store::compute_storage_stats(&self.paths)
    }

    pub fn clear_store_cache(&self) -> Result<usize> {
        store::clear_store_cache(&self.paths)
    }

    pub fn upsert_mcp_server(
        &self,
        settings: &AppSettings,
        agent: &AgentProfile,
        scope: &Scope,
        entry: McpServerEntry,
    ) -> Result<()> {
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            let all_agents = self.discover_detected_agents(&Scope::Global, settings);
            return managed::upsert_managed_mcp(
                &self.paths,
                settings.effective_auto_backup_limit(),
                &all_agents,
                agent,
                entry,
            );
        }
        mcp::upsert_mcp_server(
            &self.paths,
            settings.effective_auto_backup_limit(),
            agent,
            scope,
            entry,
        )
    }

    pub fn toggle_mcp_server(
        &self,
        settings: &AppSettings,
        agent: &AgentProfile,
        scope: &Scope,
        server_name: &str,
        target_enabled: bool,
    ) -> Result<()> {
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            return managed::toggle_managed_mcp(
                &self.paths,
                settings.effective_auto_backup_limit(),
                agent,
                server_name,
                target_enabled,
            );
        }
        mcp::toggle_mcp_server(
            &self.paths,
            settings.effective_auto_backup_limit(),
            agent,
            scope,
            server_name,
            target_enabled,
        )
    }

    pub fn delete_mcp_server(
        &self,
        settings: &AppSettings,
        agent: &AgentProfile,
        scope: &Scope,
        server_name: &str,
    ) -> Result<()> {
        if matches!(scope, Scope::Global) && managed::is_managed_enabled(&self.paths) {
            return managed::unlink_managed_mcp_for_agent(
                &self.paths,
                settings.effective_auto_backup_limit(),
                agent,
                server_name,
            );
        }
        mcp::delete_mcp_server(
            &self.paths,
            settings.effective_auto_backup_limit(),
            agent,
            scope,
            server_name,
        )?;
        let _ = updater::remove_mcp_source(&self.paths, scope, &agent.id, server_name);
        Ok(())
    }

    /// 从中心托管仓彻底删除 MCP（同步从所有 Agent 原生配置移除，并删除 `<data_dir>/mcp/<file>.json`）
    pub fn delete_managed_mcp_from_hub(
        &self,
        settings: &AppSettings,
        server_name: &str,
        permanent: bool,
    ) -> Result<()> {
        let all_agents = self.discover_detected_agents(&Scope::Global, settings);
        managed::purge_managed_mcp_from_hub(
            &self.paths,
            settings.effective_auto_backup_limit(),
            &all_agents,
            server_name,
            permanent,
        )
    }

    pub fn copy_mcp_to_agent(
        &self,
        settings: &AppSettings,
        source: &McpServerEntry,
        target_agent: &AgentProfile,
        target_scope: &Scope,
        overwrite: bool,
    ) -> Result<bool> {
        let copied = if matches!(target_scope, Scope::Global)
            && managed::is_managed_enabled(&self.paths)
        {
            let all_agents = self.discover_detected_agents(&Scope::Global, settings);
            managed::copy_managed_mcp_to_agent(
                &self.paths,
                settings.effective_auto_backup_limit(),
                &all_agents,
                source,
                target_agent,
                overwrite,
            )?
        } else {
            mcp::copy_mcp_to_agent(
                &self.paths,
                settings.effective_auto_backup_limit(),
                source,
                target_agent,
                target_scope,
                overwrite,
            )?
        };
        if copied {
            let _ = updater::inherit_mcp_source(
                &self.paths,
                &source.scope,
                &source.agent_id,
                &source.name,
                target_scope,
                &target_agent.id,
                &source.name,
            );
        }
        Ok(copied)
    }

    pub fn load_sources(&self) -> Result<SourcesRegistry> {
        updater::load_sources(&self.paths)
    }

    pub fn record_skill_source(&self, record: SkillSourceRecord) -> Result<()> {
        updater::record_skill_source(&self.paths, record)
    }

    pub fn record_mcp_source(&self, record: McpSourceRecord) -> Result<()> {
        updater::record_mcp_source(&self.paths, record)
    }

    pub fn should_run_auto_check(&self, settings: &AppSettings) -> bool {
        updater::should_run_auto_check(&self.paths, settings)
    }
}

#[derive(Default)]
struct HashSetRef {
    first: Option<String>,
    conflict: bool,
}

impl HashSetRef {
    fn insert(&mut self, hash: &str) {
        match &self.first {
            None => self.first = Some(hash.to_string()),
            Some(existing) if existing != hash => self.conflict = true,
            _ => {}
        }
    }

    fn has_conflict(&self) -> bool {
        self.conflict
    }
}
