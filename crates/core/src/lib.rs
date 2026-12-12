pub mod adapters;
pub mod error;
pub mod mcp;
pub mod model;
pub mod safety;
pub mod skills;
pub mod store;
pub mod watcher;

pub use adapters::EnvPaths;
pub use error::{CoreError, Result};
pub use model::*;
pub use safety::BackupManager;
pub use skills::{
    ConflictResolution, CopyOutcome, SkillCandidate, StagedSkillBundle,
};
pub use store::AppPaths;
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
        let paths = AppPaths::default_home()?;
        paths.ensure_dirs()?;
        Ok(Self { env, paths })
    }

    pub fn with_paths(env: EnvPaths, paths: AppPaths) -> Result<Self> {
        paths.ensure_dirs()?;
        Ok(Self { env, paths })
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
        skills::delete_skill(skill, permanent)
    }

    pub fn copy_skill_to_agent(
        &self,
        settings: &AppSettings,
        source_skill: &SkillEntry,
        target_agent: &AgentProfile,
        target_scope: &Scope,
        resolution: Option<ConflictResolution>,
    ) -> Result<CopyOutcome> {
        skills::copy_skill_to_agent(
            &self.paths,
            settings.max_backups,
            source_skill,
            target_agent,
            target_scope,
            resolution,
        )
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
            settings.max_backups,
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
        BackupManager::restore_backup(&self.paths, settings.max_backups, backup_id)
    }

    pub fn delete_backup(&self, backup_id: &str) -> Result<()> {
        BackupManager::delete_backup(&self.paths, backup_id)
    }

    pub fn upsert_mcp_server(
        &self,
        settings: &AppSettings,
        agent: &AgentProfile,
        scope: &Scope,
        entry: McpServerEntry,
    ) -> Result<()> {
        mcp::upsert_mcp_server(&self.paths, settings.max_backups, agent, scope, entry)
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
            settings.max_backups,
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
        mcp::delete_mcp_server(&self.paths, settings.max_backups, agent, scope, server_name)
    }

    pub fn copy_mcp_to_agent(
        &self,
        settings: &AppSettings,
        source: &McpServerEntry,
        target_agent: &AgentProfile,
        target_scope: &Scope,
        overwrite: bool,
    ) -> Result<bool> {
        mcp::copy_mcp_to_agent(
            &self.paths,
            settings.max_backups,
            source,
            target_agent,
            target_scope,
            overwrite,
        )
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
