pub mod builtin;

pub use builtin::EnvPaths;

use crate::model::{AgentProfile, CustomAgentSpec, Scope};

/// 发现并合并指定作用域下的全部 Agent（内置 + 用户自定义）
pub fn discover_agents(
    env: &EnvPaths,
    scope: &Scope,
    custom_agents: &[CustomAgentSpec],
) -> Vec<AgentProfile> {
    let mut profiles = builtin::builtin_agents(env, scope);

    for spec in custom_agents {
        let resolved = builtin::resolve_custom_agent(spec, scope);
        if let Some(existing) = profiles.iter_mut().find(|p| p.id == resolved.id) {
            *existing = resolved;
        } else {
            profiles.push(resolved);
        }
    }

    profiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{McpFormat, McpToggleCapability};
    use std::fs;

    #[test]
    fn detects_global_agents_and_merges_custom_adapter() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        fs::create_dir_all(env.home.join(".claude").join("skills")).unwrap();
        fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();
        fs::create_dir_all(env.home.join(".cursor").join("skills-cursor")).unwrap();

        let custom = CustomAgentSpec {
            id: "my-agent".into(),
            name: "My Agent".into(),
            short_tag: "MY".into(),
            skills_dir: Some(env.home.join(".my-agent").join("skills")),
            mcp_config_path: Some(env.home.join(".my-agent").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            project_skills_rel: Some(".my-agent/skills".into()),
            project_mcp_rel: Some(".my-agent/mcp.json".into()),
        };

        let agents = discover_agents(&env, &Scope::Global, &[custom]);
        let claude = agents.iter().find(|a| a.id == "claude-code").unwrap();
        let codex = agents.iter().find(|a| a.id == "codex").unwrap();
        let cursor = agents.iter().find(|a| a.id == "cursor").unwrap();
        let kiro = agents.iter().find(|a| a.id == "kiro").unwrap();
        let custom_found = agents.iter().find(|a| a.id == "my-agent").unwrap();

        assert!(claude.detected);
        assert!(codex.detected);
        assert!(cursor.detected);
        assert_eq!(cursor.skills_dirs.len(), 2);
        assert!(!kiro.detected);
        assert!(custom_found.detected);
        assert!(!custom_found.builtin);
    }

    #[test]
    fn detects_project_scope_agents() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        let project_root = temp.path().join("repo-a");
        fs::create_dir_all(project_root.join(".claude").join("skills")).unwrap();
        fs::create_dir_all(project_root.join(".agents").join("skills")).unwrap();
        fs::write(project_root.join(".mcp.json"), r#"{"mcpServers":{}}"#).unwrap();

        let agents = discover_agents(&env, &Scope::Project(project_root.clone()), &[]);
        assert!(agents.iter().find(|a| a.id == "claude-code").unwrap().detected);
        assert!(agents.iter().find(|a| a.id == "shared-agents").unwrap().detected);
        assert!(!agents.iter().find(|a| a.id == "cursor").unwrap().detected);
    }

    #[test]
    fn project_scope_retains_host_installed_agents_with_project_paths() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        // 本机已装 Claude Code 与 Codex，但新建项目目录尚为空
        fs::create_dir_all(env.home.join(".claude").join("skills")).unwrap();
        fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();
        let empty_project = temp.path().join("fresh-project");
        fs::create_dir_all(&empty_project).unwrap();

        let agents = discover_agents(&env, &Scope::Project(empty_project.clone()), &[]);
        let claude = agents.iter().find(|a| a.id == "claude-code").unwrap();
        let codex = agents.iter().find(|a| a.id == "codex").unwrap();
        let cursor = agents.iter().find(|a| a.id == "cursor").unwrap();

        assert!(claude.detected);
        assert!(codex.detected);
        assert!(!cursor.detected);
        assert_eq!(
            claude.primary_skills_dir.as_deref(),
            Some(empty_project.join(".claude").join("skills").as_path())
        );
        assert_eq!(
            claude.mcp_config_path.as_deref(),
            Some(empty_project.join(".mcp.json").as_path())
        );
    }
}
