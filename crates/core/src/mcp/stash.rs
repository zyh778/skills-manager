use crate::error::{CoreError, Result};
use crate::model::{McpServerEntry, Scope};
use crate::store::{atomic_write_bytes, AppPaths};
use std::collections::BTreeMap;
use std::fs;

/// 读取指定作用域和 Agent 下通过托管暂存区禁用的 MCP 列表
pub fn load_stashed_mcp(
    app_paths: &AppPaths,
    scope: &Scope,
    agent_id: &str,
) -> Result<BTreeMap<String, McpServerEntry>> {
    let file = app_paths.disabled_mcp_file(scope, agent_id);
    if !file.exists() {
        return Ok(BTreeMap::new());
    }
    let raw = fs::read_to_string(&file).map_err(|e| CoreError::io(&file, e))?;
    let map: BTreeMap<String, McpServerEntry> = serde_json::from_str(&raw)?;
    Ok(map)
}

/// 原子保存暂存区 MCP 列表
pub fn save_stashed_mcp(
    app_paths: &AppPaths,
    scope: &Scope,
    agent_id: &str,
    entries: &BTreeMap<String, McpServerEntry>,
) -> Result<()> {
    app_paths.ensure_dirs()?;
    let file = app_paths.disabled_mcp_file(scope, agent_id);
    if entries.is_empty() {
        if file.exists() {
            let _ = fs::remove_file(&file);
        }
        return Ok(());
    }
    let json = serde_json::to_string_pretty(entries)?;
    atomic_write_bytes(&file, json.as_bytes())
}
