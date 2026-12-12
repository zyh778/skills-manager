pub mod adapters;
pub mod error;
pub mod model;
pub mod skills;
pub mod store;

pub use adapters::EnvPaths;
pub use error::{CoreError, Result};
pub use model::*;
pub use store::AppPaths;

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

    /// 扫描指定作用域的完整工作区快照（Agents + Skills + 后续 M3 接入 MCP）
    pub fn scan_workspace(&self, scope: &Scope, settings: &AppSettings) -> WorkspaceSnapshot {
        let agents = self.discover_agents(scope, settings);
        let mut skills = Vec::new();

        for agent in &agents {
            if agent.detected || settings.show_uninstalled_agents {
                skills.extend(skills::scan_agent_skills(&self.paths, agent, scope));
            }
        }

        WorkspaceSnapshot {
            scope: Some(scope.clone()),
            agents,
            skills,
            mcp_servers: Vec::new(),
            warnings: Vec::new(),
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
