pub mod adapters;
pub mod autostart;
pub mod error;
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
pub use model::*;
pub use registry::{
    curated_mcps, curated_skills, derive_skill_dir_aliases, detect_binary_available,
    fetch_skill_preview, materialize_mcp_transport, probe_github_connection, query_mcp_store,
    query_skills_store, GithubQuotaProbeResult, McpStoreResponse, SkillStoreResponse,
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

        let per_agent_results: Vec<(Vec<SkillEntry>, Vec<McpServerEntry>, Option<String>)> =
            std::thread::scope(|s| {
                let handles: Vec<_> = agents
                    .iter()
                    .map(|agent| {
                        let paths = &self.paths;
                        s.spawn(move || {
                            let sk = skills::scan_agent_skills(paths, agent, scope);
                            match mcp::scan_agent_mcp(paths, agent, scope) {
                                Ok(mcps) => (sk, mcps, None),
                                Err(e) => (sk, Vec::new(), Some(format!("读取 {} MCP 失败: {e}", agent.name))),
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

        WorkspaceSnapshot {
            scope: Some(scope.clone()),
            agents,
            skills,
            mcp_servers,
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
        skills::delete_skill(skill, permanent)?;
        let _ = updater::remove_skill_source(&self.paths, &skill.scope, &skill.agent_id, &skill.dir_name);
        Ok(())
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

    pub fn list_backups(&self) -> Result<Vec<BackupEntry>> {
        BackupManager::list_backups(&self.paths)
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

    pub fn copy_mcp_to_agent(
        &self,
        settings: &AppSettings,
        source: &McpServerEntry,
        target_agent: &AgentProfile,
        target_scope: &Scope,
        overwrite: bool,
    ) -> Result<bool> {
        let copied = mcp::copy_mcp_to_agent(
            &self.paths,
            settings.effective_auto_backup_limit(),
            source,
            target_agent,
            target_scope,
            overwrite,
        )?;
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
