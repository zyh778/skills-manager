use crate::error::{CoreError, Result};
use crate::mcp::codec::{remove_native_mcp_entry, read_native_mcp_file, write_native_mcp_entry};
use crate::mcp::stash::{load_stashed_mcp, save_stashed_mcp};
use crate::model::{AgentProfile, McpServerEntry, McpToggleCapability, Scope};
use crate::safety::BackupManager;
use crate::store::AppPaths;
use std::collections::HashSet;

/// 扫描单个 Agent 的所有 MCP（合并原生配置 + 托管仓禁用项 + 历史暂存区禁用项）
pub fn scan_agent_mcp(
    app_paths: &AppPaths,
    agent: &AgentProfile,
    scope: &Scope,
) -> Result<Vec<McpServerEntry>> {
    let managed = crate::managed::load_managed_state(app_paths).unwrap_or_default();
    scan_agent_mcp_with_managed(app_paths, &managed, agent, scope)
}

/// 带预加载托管状态的单 Agent MCP 扫描
pub fn scan_agent_mcp_with_managed(
    app_paths: &AppPaths,
    managed: &crate::managed::ManagedHubState,
    agent: &AgentProfile,
    scope: &Scope,
) -> Result<Vec<McpServerEntry>> {
    let mut results = read_native_mcp_file(agent, scope)?;
    let managed_active = managed.enabled && matches!(scope, Scope::Global);

    if managed_active {
        for entry in &mut results {
            if managed.mcps.contains_key(&entry.canonical_key()) {
                entry.managed = true;
            }
        }
    }

    let mut seen: HashSet<String> = results.iter().map(|m| m.canonical_key()).collect();

    if managed_active {
        for (key, rec) in &managed.mcps {
            let Some(binding) = rec.agents.get(&agent.id) else {
                continue;
            };
            if seen.contains(key) {
                continue;
            }
            if let Ok(def) = crate::managed::load_managed_mcp_file(app_paths, &rec.file_name) {
                seen.insert(key.clone());
                results.push(McpServerEntry {
                    name: def.name,
                    agent_id: agent.id.clone(),
                    scope: scope.clone(),
                    transport: def.transport,
                    enabled: false,
                    disabled_via_stash: false,
                    managed: true,
                    extra_fields: binding.extra_fields.clone(),
                    config_path: agent.mcp_config_path.clone().unwrap_or_default(),
                });
            }
        }
    }

    if let Ok(stashed) = load_stashed_mcp(app_paths, scope, &agent.id) {
        for (_, mut entry) in stashed {
            if !seen.contains(&entry.canonical_key()) {
                entry.enabled = false;
                entry.disabled_via_stash = true;
                entry.agent_id = agent.id.clone();
                entry.scope = scope.clone();
                if let Some(cfg) = &agent.mcp_config_path {
                    entry.config_path = cfg.clone();
                }
                seen.insert(entry.canonical_key());
                results.push(entry);
            }
        }
    }

    results.sort_by_key(|a| a.name.to_ascii_lowercase());
    Ok(results)
}

/// 新增或更新 MCP 配置（写前自动滚动备份）
pub fn upsert_mcp_server(
    app_paths: &AppPaths,
    max_backups: usize,
    agent: &AgentProfile,
    scope: &Scope,
    mut entry: McpServerEntry,
) -> Result<()> {
    let clean_name = entry.name.trim().to_string();
    if clean_name.is_empty() {
        return Err(CoreError::InvalidInput("MCP 服务名称不能为空".to_string()));
    }
    entry.name = clean_name;
    entry.agent_id = agent.id.clone();
    entry.scope = scope.clone();
    if let Some(cfg) = &agent.mcp_config_path {
        entry.config_path = cfg.clone();
    }

    if entry.disabled_via_stash && matches!(agent.mcp_toggle, McpToggleCapability::ManagedStash) {
        let mut stashed = load_stashed_mcp(app_paths, scope, &agent.id)?;
        entry.enabled = false;
        stashed.insert(entry.name.clone(), entry);
        save_stashed_mcp(app_paths, scope, &agent.id, &stashed)?;
        return Ok(());
    }

    if let Some(cfg) = &agent.mcp_config_path {
        BackupManager::backup_file(
            app_paths,
            max_backups,
            &agent.id,
            format!("保存 MCP '{}' 前自动备份", entry.name),
            cfg,
        )?;
    }

    write_native_mcp_entry(agent, &entry)?;

    // 若之前在暂存区有同名记录则清除，避免双份残留
    let mut stashed = load_stashed_mcp(app_paths, scope, &agent.id).unwrap_or_default();
    if stashed.remove(&entry.name).is_some() {
        save_stashed_mcp(app_paths, scope, &agent.id, &stashed)?;
    }
    Ok(())
}

/// MCP 快速启用/禁用（原生字段优先 + 托管暂存兜底）
pub fn toggle_mcp_server(
    app_paths: &AppPaths,
    max_backups: usize,
    agent: &AgentProfile,
    scope: &Scope,
    server_name: &str,
    target_enabled: bool,
) -> Result<()> {
    let servers = scan_agent_mcp(app_paths, agent, scope)?;
    let mut entry = servers
        .into_iter()
        .find(|s| s.name == server_name)
        .ok_or_else(|| CoreError::McpNotFound(server_name.to_string()))?;

    if entry.enabled == target_enabled {
        return Ok(());
    }

    if let Some(cfg) = &agent.mcp_config_path {
        BackupManager::backup_file(
            app_paths,
            max_backups,
            &agent.id,
            format!(
                "{} MCP '{}' 前自动备份",
                if target_enabled { "启用" } else { "禁用" },
                server_name
            ),
            cfg,
        )?;
    }

    match agent.mcp_toggle {
        McpToggleCapability::NativeEnabled | McpToggleCapability::NativeDisabled => {
            entry.enabled = target_enabled;
            entry.disabled_via_stash = false;
            write_native_mcp_entry(agent, &entry)?;
            // 同步清理任何历史暂存项
            let mut stashed = load_stashed_mcp(app_paths, scope, &agent.id).unwrap_or_default();
            if stashed.remove(server_name).is_some() {
                save_stashed_mcp(app_paths, scope, &agent.id, &stashed)?;
            }
        }
        McpToggleCapability::ManagedStash => {
            let mut stashed = load_stashed_mcp(app_paths, scope, &agent.id)?;
            if !target_enabled {
                // 启用 -> 禁用：摘出存入暂存区，再从原文件移除
                entry.enabled = false;
                entry.disabled_via_stash = true;
                stashed.insert(entry.name.clone(), entry);
                save_stashed_mcp(app_paths, scope, &agent.id, &stashed)?;
                remove_native_mcp_entry(agent, server_name)?;
            } else {
                // 禁用 -> 启用：写回原文件并从暂存区移除
                entry.enabled = true;
                entry.disabled_via_stash = false;
                write_native_mcp_entry(agent, &entry)?;
                stashed.remove(server_name);
                save_stashed_mcp(app_paths, scope, &agent.id, &stashed)?;
            }
        }
    }

    Ok(())
}

/// 删除 MCP 服务（写前自动备份原配置文件，同时清理暂存区）
pub fn delete_mcp_server(
    app_paths: &AppPaths,
    max_backups: usize,
    agent: &AgentProfile,
    scope: &Scope,
    server_name: &str,
) -> Result<()> {
    if let Some(cfg) = &agent.mcp_config_path {
        BackupManager::backup_file(
            app_paths,
            max_backups,
            &agent.id,
            format!("删除 MCP '{}' 前自动备份", server_name),
            cfg,
        )?;
    }
    remove_native_mcp_entry(agent, server_name)?;
    let mut stashed = load_stashed_mcp(app_paths, scope, &agent.id).unwrap_or_default();
    if stashed.remove(server_name).is_some() {
        save_stashed_mcp(app_paths, scope, &agent.id, &stashed)?;
    }
    Ok(())
}

/// 跨 Agent 一键复制并自动转译格式（支持 Global <-> Project 与 JSON <-> TOML <-> VS Code <-> OpenCode）
pub fn copy_mcp_to_agent(
    app_paths: &AppPaths,
    max_backups: usize,
    source: &McpServerEntry,
    target_agent: &AgentProfile,
    target_scope: &Scope,
    overwrite: bool,
) -> Result<bool> {
    if !target_agent.supports_mcp() {
        return Err(CoreError::InvalidInput(format!(
            "目标 Agent '{}' 不支持 MCP 配置",
            target_agent.name
        )));
    }
    let existing = scan_agent_mcp(app_paths, target_agent, target_scope)?;
    if existing.iter().any(|m| m.name == source.name) && !overwrite {
        return Ok(false);
    }

    let mut cloned = source.clone();
    cloned.agent_id = target_agent.id.clone();
    cloned.scope = target_scope.clone();
    cloned.enabled = true;
    cloned.disabled_via_stash = false;
    // 复制时清理源 Agent 的私有未知字段，避免跨格式 schema 报错
    cloned.extra_fields.clear();
    if let Some(cfg) = &target_agent.mcp_config_path {
        cloned.config_path = cfg.clone();
    }

    upsert_mcp_server(app_paths, max_backups, target_agent, target_scope, cloned)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{discover_agents, EnvPaths};
    use crate::model::McpTransport;
    use std::collections::BTreeMap;
    use std::fs;

    #[test]
    fn native_and_stash_toggle_plus_cross_agent_translation() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));
        fs::create_dir_all(&env.home).unwrap();
        fs::create_dir_all(env.home.join(".codex")).unwrap();

        let agents = discover_agents(&env, &Scope::Global, &[]);
        let claude = agents.iter().find(|a| a.id == "claude-code").unwrap();
        let codex = agents.iter().find(|a| a.id == "codex").unwrap();

        let entry = McpServerEntry {
            name: "memory".into(),
            agent_id: claude.id.clone(),
            scope: Scope::Global,
            transport: McpTransport::Stdio {
                command: "npx".into(),
                args: vec!["-y".into(), "@modelcontextprotocol/server-memory".into()],
                env: BTreeMap::new(),
                cwd: None,
            },
            enabled: true,
            disabled_via_stash: false,
            managed: false,
            extra_fields: BTreeMap::new(),
            config_path: claude.mcp_config_path.clone().unwrap(),
        };

        upsert_mcp_server(&paths, 10, claude, &Scope::Global, entry).unwrap();

        // 1. Claude 使用 ManagedStash：禁用后从 ~/.claude.json 移除，但扫描仍能看到 disabled 项
        toggle_mcp_server(&paths, 10, claude, &Scope::Global, "memory", false).unwrap();
        let claude_json = fs::read_to_string(claude.mcp_config_path.as_ref().unwrap()).unwrap();
        assert!(!claude_json.contains("\"memory\""));
        let scanned = scan_agent_mcp(&paths, claude, &Scope::Global).unwrap();
        assert_eq!(scanned.len(), 1);
        assert!(!scanned[0].enabled);
        assert!(scanned[0].disabled_via_stash);

        // 再启用写回原文件
        toggle_mcp_server(&paths, 10, claude, &Scope::Global, "memory", true).unwrap();
        let claude_json2 = fs::read_to_string(claude.mcp_config_path.as_ref().unwrap()).unwrap();
        assert!(claude_json2.contains("\"memory\""));

        // 2. 跨 Agent 一键复制给 Codex（JSON -> TOML）并测试原生 enabled = false 开关
        let claude_list = scan_agent_mcp(&paths, claude, &Scope::Global).unwrap();
        assert!(copy_mcp_to_agent(&paths, 10, &claude_list[0], codex, &Scope::Global, true).unwrap());
        toggle_mcp_server(&paths, 10, codex, &Scope::Global, "memory", false).unwrap();
        let codex_toml = fs::read_to_string(codex.mcp_config_path.as_ref().unwrap()).unwrap();
        assert!(codex_toml.contains("enabled = false"));
        let codex_list = scan_agent_mcp(&paths, codex, &Scope::Global).unwrap();
        assert_eq!(codex_list.len(), 1);
        assert!(!codex_list[0].enabled);
        assert!(!codex_list[0].disabled_via_stash);
    }
}
