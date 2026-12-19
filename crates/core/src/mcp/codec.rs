use crate::error::{CoreError, Result};
use crate::model::{AgentProfile, McpFormat, McpServerEntry, McpToggleCapability, McpTransport, Scope};
use crate::store::atomic_write_bytes;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value as TomlValue};

/// 从 Agent 原生配置文件读取全部 MCP 服务（无损解析 JSON / TOML / VS Code / OpenCode）
pub fn read_native_mcp_file(
    agent: &AgentProfile,
    scope: &Scope,
) -> Result<Vec<McpServerEntry>> {
    let Some(path) = &agent.mcp_config_path else {
        return Ok(Vec::new());
    };
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(path).map_err(|e| CoreError::io(path, e))?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }

    match &agent.mcp_format {
        McpFormat::TomlMcpServers => parse_codex_toml(&raw, agent, scope, path),
        McpFormat::JsonMcpServers => parse_json_map(&raw, &["mcpServers"], false, agent, scope, path),
        McpFormat::JsonServers => parse_json_map(&raw, &["servers"], false, agent, scope, path),
        McpFormat::OpencodeJson => parse_json_map(&raw, &["mcp"], true, agent, scope, path),
        McpFormat::CustomJsonPath(keys) => {
            let refs: Vec<&str> = keys.iter().map(|s| s.as_str()).collect();
            parse_json_map(&raw, &refs, false, agent, scope, path)
        }
    }
}

/// 将单条 MCP 服务写入（新增或更新）Agent 原生配置文件，无损保留无关字段与 TOML 注释
pub fn write_native_mcp_entry(
    agent: &AgentProfile,
    entry: &McpServerEntry,
) -> Result<()> {
    let path = agent.mcp_config_path.as_ref().ok_or_else(|| {
        CoreError::InvalidInput(format!("Agent '{}' 未配置 MCP 文件路径", agent.name))
    })?;

    match &agent.mcp_format {
        McpFormat::TomlMcpServers => write_codex_toml_entry(path, entry, agent.mcp_toggle),
        McpFormat::JsonMcpServers => {
            write_json_entry(path, &["mcpServers"], false, false, entry, agent.mcp_toggle)
        }
        McpFormat::JsonServers => {
            write_json_entry(path, &["servers"], false, true, entry, agent.mcp_toggle)
        }
        McpFormat::OpencodeJson => {
            write_json_entry(path, &["mcp"], true, false, entry, agent.mcp_toggle)
        }
        McpFormat::CustomJsonPath(keys) => {
            let refs: Vec<&str> = keys.iter().map(|s| s.as_str()).collect();
            write_json_entry(path, &refs, false, false, entry, agent.mcp_toggle)
        }
    }
}

/// 从 Agent 原生配置文件移除指定名称的 MCP 服务，无损保留其他配置与注释
pub fn remove_native_mcp_entry(agent: &AgentProfile, server_name: &str) -> Result<bool> {
    let Some(path) = &agent.mcp_config_path else {
        return Ok(false);
    };
    if !path.is_file() {
        return Ok(false);
    }
    let raw = fs::read_to_string(path).map_err(|e| CoreError::io(path, e))?;
    if raw.trim().is_empty() {
        return Ok(false);
    }

    match &agent.mcp_format {
        McpFormat::TomlMcpServers => {
            let mut doc: DocumentMut = raw.parse().map_err(CoreError::Toml)?;
            let removed = doc
                .get_mut("mcp_servers")
                .and_then(|item| item.as_table_mut())
                .and_then(|tbl| tbl.remove(server_name))
                .is_some();
            if removed {
                atomic_write_bytes(path, doc.to_string().as_bytes())?;
            }
            Ok(removed)
        }
        McpFormat::JsonMcpServers => remove_json_entry(path, &raw, &["mcpServers"], server_name),
        McpFormat::JsonServers => remove_json_entry(path, &raw, &["servers"], server_name),
        McpFormat::OpencodeJson => remove_json_entry(path, &raw, &["mcp"], server_name),
        McpFormat::CustomJsonPath(keys) => {
            let refs: Vec<&str> = keys.iter().map(|s| s.as_str()).collect();
            remove_json_entry(path, &raw, &refs, server_name)
        }
    }
}

/// 解析后的单条 MCP 粘贴片段条目：(名称, 传输配置, 保留扩展字段)
pub type ParsedMcpSnippetItem = (String, McpTransport, BTreeMap<String, Value>);

/// 粘贴片段智能导入：自动识别常见 JSON (mcpServers/servers/mcp/单对象) 或 Codex TOML
pub fn parse_mcp_snippet(
    raw: &str,
    fallback_name: Option<&str>,
) -> Result<Vec<ParsedMcpSnippetItem>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidInput("粘贴内容不能为空".to_string()));
    }

    // 1. 尝试 JSON 解析
    if trimmed.starts_with('{') {
        let root: Value = serde_json::from_str(trimmed)?;
        let Some(obj) = root.as_object() else {
            return Err(CoreError::InvalidInput("JSON 根节点必须是对象".to_string()));
        };

        // 1a. 标准外层包装：mcpServers / servers / mcp
        for (wrapper, is_opencode) in [("mcpServers", false), ("servers", false), ("mcp", true)] {
            if let Some(map) = obj.get(wrapper).and_then(|v| v.as_object()) {
                return parse_server_object_map(map, is_opencode);
            }
        }

        // 1b. 单个未命名服务器定义（直接含 command 或 url）
        if obj.contains_key("command") || obj.contains_key("url") || obj.contains_key("serverUrl") {
            let name = fallback_name
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    CoreError::InvalidInput(
                        "单个服务 JSON 缺少名称，请填写服务名或使用 {\"name\": {...}} 结构"
                            .to_string(),
                    )
                })?;
            let is_oc = obj.get("command").is_some_and(|v| v.is_array());
            let (transport, _, extra) = json_obj_to_transport(obj, is_oc)?;
            return Ok(vec![(name.to_string(), transport, extra)]);
        }

        // 1c. `{ "my-server": { "command": ... }, ... }`
        let is_oc = obj.values().any(|v| {
            v.as_object()
                .and_then(|o| o.get("command"))
                .is_some_and(|c| c.is_array())
        });
        return parse_server_object_map(obj, is_oc);
    }

    // 2. 尝试 Codex TOML 解析
    let doc: DocumentMut = trimmed.parse().map_err(CoreError::Toml)?;
    let mut out = Vec::new();
    let table_opt = doc
        .get("mcp_servers")
        .and_then(|i| i.as_table())
        .or_else(|| Some(doc.as_table()));
    if let Some(tbl) = table_opt {
        for (name, item) in tbl.iter() {
            if let Some(sub) = item.as_table() {
                let (transport, _, extra) = toml_table_to_transport(sub)?;
                out.push((name.to_string(), transport, extra));
            }
        }
    }
    if out.is_empty() {
        return Err(CoreError::InvalidInput(
            "未从片段中识别出有效的 MCP 服务定义".to_string(),
        ));
    }
    Ok(out)
}

fn parse_server_object_map(
    map: &Map<String, Value>,
    is_opencode: bool,
) -> Result<Vec<ParsedMcpSnippetItem>> {
    let mut out = Vec::new();
    for (name, val) in map {
        if let Some(obj) = val.as_object() {
            let (transport, _, extra) = json_obj_to_transport(obj, is_opencode)?;
            out.push((name.clone(), transport, extra));
        }
    }
    if out.is_empty() {
        return Err(CoreError::InvalidInput("未解析到任何 MCP 服务条目".to_string()));
    }
    Ok(out)
}

fn extract_string_map(val: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(obj) = val.and_then(|v| v.as_object()) {
        for (k, v) in obj {
            let s = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            out.insert(k.clone(), s);
        }
    }
    out
}

fn json_obj_to_transport(
    obj: &Map<String, Value>,
    is_opencode: bool,
) -> Result<(McpTransport, bool, BTreeMap<String, Value>)> {
    let enabled = if let Some(en) = obj.get("enabled").and_then(|v| v.as_bool()) {
        en
    } else if let Some(dis) = obj.get("disabled").and_then(|v| v.as_bool()) {
        !dis
    } else {
        true
    };

    let mut extra = BTreeMap::new();
    let known_keys: &[&str] = &[
        "command",
        "args",
        "env",
        "environment",
        "cwd",
        "url",
        "serverUrl",
        "httpUrl",
        "headers",
        "type",
        "transport",
        "enabled",
        "disabled",
    ];
    for (k, v) in obj {
        if !known_keys.contains(&k.as_str()) {
            extra.insert(k.clone(), v.clone());
        }
    }

    // OpenCode 格式：type = "local" | "remote", command = ["npx", ...], environment = {...}
    if is_opencode || obj.get("command").is_some_and(|v| v.is_array()) {
        if let Some(arr) = obj.get("command").and_then(|v| v.as_array()) {
            let parts: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect();
            let command = parts.first().cloned().unwrap_or_default();
            let args = if parts.len() > 1 {
                parts[1..].to_vec()
            } else {
                Vec::new()
            };
            let env = extract_string_map(obj.get("environment").or_else(|| obj.get("env")));
            let cwd = obj.get("cwd").and_then(|v| v.as_str()).map(|s| s.to_string());
            return Ok((
                McpTransport::Stdio {
                    command,
                    args,
                    env,
                    cwd,
                },
                enabled,
                extra,
            ));
        }
    }

    if let Some(cmd) = obj.get("command").and_then(|v| v.as_str()) {
        let args = obj
            .get("args")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let env = extract_string_map(obj.get("env").or_else(|| obj.get("environment")));
        let cwd = obj.get("cwd").and_then(|v| v.as_str()).map(|s| s.to_string());
        return Ok((
            McpTransport::Stdio {
                command: cmd.to_string(),
                args,
                env,
                cwd,
            },
            enabled,
            extra,
        ));
    }

    if let Some(url) = obj
        .get("url")
        .or_else(|| obj.get("serverUrl"))
        .or_else(|| obj.get("httpUrl"))
        .and_then(|v| v.as_str())
    {
        let headers = extract_string_map(obj.get("headers"));
        let typ = obj
            .get("type")
            .or_else(|| obj.get("transport"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let transport = if typ == "sse" || (typ.is_empty() && url.ends_with("/sse")) {
            McpTransport::Sse {
                url: url.to_string(),
                headers,
            }
        } else {
            McpTransport::Http {
                url: url.to_string(),
                headers,
            }
        };
        return Ok((transport, enabled, extra));
    }

    Err(CoreError::InvalidInput(
        "MCP 条目缺少 command 或 url 字段".to_string(),
    ))
}

fn transport_to_json_obj(
    entry: &McpServerEntry,
    is_opencode: bool,
    is_vscode: bool,
    toggle_cap: McpToggleCapability,
) -> Map<String, Value> {
    let mut map = Map::new();
    for (k, v) in &entry.extra_fields {
        map.insert(k.clone(), v.clone());
    }

    match &entry.transport {
        McpTransport::Stdio {
            command,
            args,
            env,
            cwd,
        } => {
            if is_opencode {
                map.insert("type".into(), Value::String("local".into()));
                let mut cmd_arr = Vec::with_capacity(1 + args.len());
                cmd_arr.push(Value::String(command.clone()));
                for a in args {
                    cmd_arr.push(Value::String(a.clone()));
                }
                map.insert("command".into(), Value::Array(cmd_arr));
                if !env.is_empty() {
                    let mut env_obj = Map::new();
                    for (k, v) in env {
                        env_obj.insert(k.clone(), Value::String(v.clone()));
                    }
                    map.insert("environment".into(), Value::Object(env_obj));
                }
            } else {
                if is_vscode {
                    map.insert("type".into(), Value::String("stdio".into()));
                }
                map.insert("command".into(), Value::String(command.clone()));
                if !args.is_empty() {
                    map.insert(
                        "args".into(),
                        Value::Array(args.iter().map(|s| Value::String(s.clone())).collect()),
                    );
                }
                if !env.is_empty() {
                    let mut env_obj = Map::new();
                    for (k, v) in env {
                        env_obj.insert(k.clone(), Value::String(v.clone()));
                    }
                    map.insert("env".into(), Value::Object(env_obj));
                }
            }
            if let Some(dir) = cwd {
                if !dir.trim().is_empty() {
                    map.insert("cwd".into(), Value::String(dir.clone()));
                }
            }
        }
        McpTransport::Http { url, headers } => {
            if is_opencode {
                map.insert("type".into(), Value::String("remote".into()));
            } else {
                map.insert("type".into(), Value::String("http".into()));
            }
            map.insert("url".into(), Value::String(url.clone()));
            if !headers.is_empty() {
                let mut h = Map::new();
                for (k, v) in headers {
                    h.insert(k.clone(), Value::String(v.clone()));
                }
                map.insert("headers".into(), Value::Object(h));
            }
        }
        McpTransport::Sse { url, headers } => {
            if is_opencode {
                map.insert("type".into(), Value::String("remote".into()));
            } else {
                map.insert("type".into(), Value::String("sse".into()));
            }
            map.insert("url".into(), Value::String(url.clone()));
            if !headers.is_empty() {
                let mut h = Map::new();
                for (k, v) in headers {
                    h.insert(k.clone(), Value::String(v.clone()));
                }
                map.insert("headers".into(), Value::Object(h));
            }
        }
    }

    match toggle_cap {
        McpToggleCapability::NativeEnabled => {
            map.insert("enabled".into(), Value::Bool(entry.enabled));
            map.remove("disabled");
        }
        McpToggleCapability::NativeDisabled => {
            if !entry.enabled {
                map.insert("disabled".into(), Value::Bool(true));
            } else {
                map.remove("disabled");
            }
            map.remove("enabled");
        }
        McpToggleCapability::ManagedStash => {
            map.remove("enabled");
            map.remove("disabled");
        }
    }

    map
}

fn parse_json_map(
    raw: &str,
    key_path: &[&str],
    is_opencode: bool,
    agent: &AgentProfile,
    scope: &Scope,
    path: &Path,
) -> Result<Vec<McpServerEntry>> {
    let root: Value = serde_json::from_str(raw)?;
    let mut cur = &root;
    for seg in key_path {
        match cur.get(*seg) {
            Some(next) => cur = next,
            None => return Ok(Vec::new()),
        }
    }
    let Some(map) = cur.as_object() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (name, val) in map {
        let Some(obj) = val.as_object() else { continue };
        if let Ok((transport, enabled, extra_fields)) = json_obj_to_transport(obj, is_opencode) {
            out.push(McpServerEntry {
                name: name.clone(),
                agent_id: agent.id.clone(),
                scope: scope.clone(),
                transport,
                enabled,
                disabled_via_stash: false,
                managed: false,
                extra_fields,
                config_path: path.to_path_buf(),
            });
        }
    }
    Ok(out)
}

fn write_json_entry(
    path: &Path,
    key_path: &[&str],
    is_opencode: bool,
    is_vscode: bool,
    entry: &McpServerEntry,
    toggle_cap: McpToggleCapability,
) -> Result<()> {
    let mut root: Value = if path.is_file() {
        let raw = fs::read_to_string(path).map_err(|e| CoreError::io(path, e))?;
        if raw.trim().is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str(&raw)?
        }
    } else {
        Value::Object(Map::new())
    };

    if !root.is_object() {
        root = Value::Object(Map::new());
    }

    let mut cur = &mut root;
    for seg in key_path {
        let obj = cur
            .as_object_mut()
            .ok_or_else(|| CoreError::InvalidInput("JSON 路径中遇到非对象节点".to_string()))?;
        cur = obj
            .entry((*seg).to_string())
            .or_insert_with(|| Value::Object(Map::new()));
    }

    let servers_obj = cur
        .as_object_mut()
        .ok_or_else(|| CoreError::InvalidInput("MCP 配置目标键不是 JSON 对象".to_string()))?;
    let val = Value::Object(transport_to_json_obj(entry, is_opencode, is_vscode, toggle_cap));
    servers_obj.insert(entry.name.clone(), val);

    let pretty = serde_json::to_string_pretty(&root)?;
    atomic_write_bytes(path, format!("{pretty}\n").as_bytes())
}

fn remove_json_entry(
    path: &Path,
    raw: &str,
    key_path: &[&str],
    server_name: &str,
) -> Result<bool> {
    let mut root: Value = serde_json::from_str(raw)?;
    let mut cur = &mut root;
    for seg in key_path {
        let Some(next) = cur.as_object_mut().and_then(|o| o.get_mut(*seg)) else {
            return Ok(false);
        };
        cur = next;
    }
    let removed = cur
        .as_object_mut()
        .and_then(|o| o.remove(server_name))
        .is_some();
    if removed {
        let pretty = serde_json::to_string_pretty(&root)?;
        atomic_write_bytes(path, format!("{pretty}\n").as_bytes())?;
    }
    Ok(removed)
}

fn toml_string_map(item: Option<&Item>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(item) = item else { return map };
    if let Some(tbl) = item.as_table_like() {
        for (k, v) in tbl.iter() {
            if let Some(s) = v.as_str() {
                map.insert(k.to_string(), s.to_string());
            } else if let Some(val) = v.as_value() {
                map.insert(k.to_string(), val.to_string().trim_matches('"').to_string());
            }
        }
    }
    map
}

fn toml_table_to_transport(
    tbl: &Table,
) -> Result<(McpTransport, bool, BTreeMap<String, Value>)> {
    let enabled = tbl
        .get("enabled")
        .and_then(|i| i.as_bool())
        .unwrap_or(true);

    let mut extra = BTreeMap::new();
    let known: &[&str] = &[
        "command",
        "args",
        "env",
        "cwd",
        "url",
        "http_headers",
        "headers",
        "enabled",
    ];
    for (k, v) in tbl.iter() {
        if !known.contains(&k) {
            if let Some(s) = v.as_str() {
                extra.insert(k.to_string(), Value::String(s.to_string()));
            } else if let Some(b) = v.as_bool() {
                extra.insert(k.to_string(), Value::Bool(b));
            } else if let Some(n) = v.as_integer() {
                extra.insert(k.to_string(), Value::Number(n.into()));
            }
        }
    }

    if let Some(cmd) = tbl.get("command").and_then(|i| i.as_str()) {
        let args = tbl
            .get("args")
            .and_then(|i| i.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let env = toml_string_map(tbl.get("env"));
        let cwd = tbl.get("cwd").and_then(|i| i.as_str()).map(|s| s.to_string());
        return Ok((
            McpTransport::Stdio {
                command: cmd.to_string(),
                args,
                env,
                cwd,
            },
            enabled,
            extra,
        ));
    }

    if let Some(url) = tbl.get("url").and_then(|i| i.as_str()) {
        let headers = toml_string_map(tbl.get("http_headers").or_else(|| tbl.get("headers")));
        let transport = if url.ends_with("/sse") {
            McpTransport::Sse {
                url: url.to_string(),
                headers,
            }
        } else {
            McpTransport::Http {
                url: url.to_string(),
                headers,
            }
        };
        return Ok((transport, enabled, extra));
    }

    Err(CoreError::InvalidInput(
        "TOML MCP 节点缺少 command 或 url".to_string(),
    ))
}

fn parse_codex_toml(
    raw: &str,
    agent: &AgentProfile,
    scope: &Scope,
    path: &Path,
) -> Result<Vec<McpServerEntry>> {
    let doc: DocumentMut = raw.parse().map_err(CoreError::Toml)?;
    let Some(servers) = doc.get("mcp_servers").and_then(|i| i.as_table()) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for (name, item) in servers.iter() {
        let Some(sub) = item.as_table() else { continue };
        if let Ok((transport, enabled, extra_fields)) = toml_table_to_transport(sub) {
            out.push(McpServerEntry {
                name: name.to_string(),
                agent_id: agent.id.clone(),
                scope: scope.clone(),
                transport,
                enabled,
                disabled_via_stash: false,
                managed: false,
                extra_fields,
                config_path: path.to_path_buf(),
            });
        }
    }
    Ok(out)
}

fn write_codex_toml_entry(
    path: &Path,
    entry: &McpServerEntry,
    toggle_cap: McpToggleCapability,
) -> Result<()> {
    let mut doc: DocumentMut = if path.is_file() {
        let raw = fs::read_to_string(path).map_err(|e| CoreError::io(path, e))?;
        if raw.trim().is_empty() {
            DocumentMut::new()
        } else {
            raw.parse().map_err(CoreError::Toml)?
        }
    } else {
        DocumentMut::new()
    };

    if !doc.contains_key("mcp_servers") {
        let mut t = Table::new();
        t.set_implicit(true);
        doc["mcp_servers"] = Item::Table(t);
    }

    let servers_tbl = doc["mcp_servers"]
        .as_table_mut()
        .ok_or_else(|| CoreError::InvalidInput("TOML 中 mcp_servers 不是表结构".to_string()))?;

    let mut sub = servers_tbl
        .get(&entry.name)
        .and_then(|i| i.as_table())
        .cloned()
        .unwrap_or_else(Table::new);

    // 清理可能与新传输类型冲突的旧键
    for k in ["command", "args", "env", "cwd", "url", "http_headers", "headers"] {
        sub.remove(k);
    }

    match &entry.transport {
        McpTransport::Stdio {
            command,
            args,
            env,
            cwd,
        } => {
            sub["command"] = toml_edit::value(command.as_str());
            if !args.is_empty() {
                let mut arr = Array::new();
                for a in args {
                    arr.push(a.as_str());
                }
                sub["args"] = Item::Value(TomlValue::Array(arr));
            }
            if !env.is_empty() {
                let mut inline = InlineTable::new();
                for (k, v) in env {
                    inline.insert(k.as_str(), TomlValue::from(v.as_str()));
                }
                sub["env"] = Item::Value(TomlValue::InlineTable(inline));
            }
            if let Some(dir) = cwd {
                if !dir.trim().is_empty() {
                    sub["cwd"] = toml_edit::value(dir.as_str());
                }
            }
        }
        McpTransport::Http { url, headers } | McpTransport::Sse { url, headers } => {
            sub["url"] = toml_edit::value(url.as_str());
            if !headers.is_empty() {
                let mut inline = InlineTable::new();
                for (k, v) in headers {
                    inline.insert(k.as_str(), TomlValue::from(v.as_str()));
                }
                sub["http_headers"] = Item::Value(TomlValue::InlineTable(inline));
            }
        }
    }

    if matches!(toggle_cap, McpToggleCapability::NativeEnabled) {
        if !entry.enabled {
            sub["enabled"] = toml_edit::value(false);
        } else {
            sub.remove("enabled");
        }
    }

    // 回填标量扩展字段（保留 bearer_token_env_var 等 Codex 特有字段）
    for (k, v) in &entry.extra_fields {
        if sub.contains_key(k) {
            continue;
        }
        match v {
            Value::String(s) => sub[k] = toml_edit::value(s.as_str()),
            Value::Bool(b) => sub[k] = toml_edit::value(*b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    sub[k] = toml_edit::value(i);
                }
            }
            _ => {}
        }
    }

    servers_tbl.insert(&entry.name, Item::Table(sub));
    atomic_write_bytes(path, doc.to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{discover_agents, EnvPaths};

    #[test]
    fn lossless_roundtrip_across_claude_json_codex_toml_vscode_and_opencode() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());

        // 1. 准备含其他字段的 ~/.claude.json 和带注释的 ~/.codex/config.toml
        fs::create_dir_all(&env.home).unwrap();
        fs::write(
            env.home.join(".claude.json"),
            r#"{
  "theme": "dark",
  "mcpServers": {
    "github": {
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-github"],
      "env": { "GITHUB_TOKEN": "ghp_secret123" }
    }
  }
}"#,
        )
        .unwrap();

        fs::create_dir_all(env.home.join(".codex")).unwrap();
        fs::write(
            env.home.join(".codex").join("config.toml"),
            "# Top comment must survive\nmodel = \"o3\"\n\n[mcp_servers.existing]\ncommand = \"uvx\"\nargs = [\"demo\"]\n",
        )
        .unwrap();

        let agents = discover_agents(&env, &Scope::Global, &[]);
        let claude = agents.iter().find(|a| a.id == "claude-code").unwrap();
        let codex = agents.iter().find(|a| a.id == "codex").unwrap();
        let opencode = agents.iter().find(|a| a.id == "opencode").unwrap();
        let vscode = agents.iter().find(|a| a.id == "vscode").unwrap();

        let claude_mcps = read_native_mcp_file(claude, &Scope::Global).unwrap();
        assert_eq!(claude_mcps.len(), 1);
        assert_eq!(claude_mcps[0].name, "github");

        // 2. 转译写入 Codex TOML：必须保留顶部注释与 model 字段！
        write_native_mcp_entry(codex, &claude_mcps[0]).unwrap();
        let codex_raw = fs::read_to_string(env.home.join(".codex/config.toml")).unwrap();
        assert!(codex_raw.contains("# Top comment must survive"));
        assert!(codex_raw.contains("model = \"o3\""));
        let codex_mcps = read_native_mcp_file(codex, &Scope::Global).unwrap();
        assert_eq!(codex_mcps.len(), 2);

        // 3. 转译写入 OpenCode JSON（command 数组 + environment）并回读验证
        write_native_mcp_entry(opencode, &claude_mcps[0]).unwrap();
        let oc_raw = fs::read_to_string(opencode.mcp_config_path.as_ref().unwrap()).unwrap();
        assert!(oc_raw.contains("\"local\""));
        assert!(oc_raw.contains("\"environment\""));
        let oc_mcps = read_native_mcp_file(opencode, &Scope::Global).unwrap();
        assert_eq!(oc_mcps.len(), 1);
        assert_eq!(oc_mcps[0].transport, claude_mcps[0].transport);

        // 4. 转译写入 VS Code JSON (`servers` 字段) 并回读验证
        write_native_mcp_entry(vscode, &claude_mcps[0]).unwrap();
        let vs_raw = fs::read_to_string(vscode.mcp_config_path.as_ref().unwrap()).unwrap();
        assert!(vs_raw.contains("\"servers\""));
        let vs_mcps = read_native_mcp_file(vscode, &Scope::Global).unwrap();
        assert_eq!(vs_mcps.len(), 1);
        assert_eq!(vs_mcps[0].transport, claude_mcps[0].transport);

        // 5. 移除 Claude 中的 github 后，theme 字段依然保留
        assert!(remove_native_mcp_entry(claude, "github").unwrap());
        let claude_after = fs::read_to_string(env.home.join(".claude.json")).unwrap();
        assert!(claude_after.contains("\"theme\": \"dark\""));
        assert!(!claude_after.contains("\"github\""));
    }

    #[test]
    fn parses_pasted_json_and_toml_snippets() {
        let json_snip = r#"{
            "mcpServers": {
                "fs": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "."] }
            }
        }"#;
        let parsed = parse_mcp_snippet(json_snip, None).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "fs");

        let toml_snip = "[mcp_servers.docs]\nurl = \"https://example.com/mcp\"\n";
        let parsed2 = parse_mcp_snippet(toml_snip, None).unwrap();
        assert_eq!(parsed2.len(), 1);
        assert_eq!(parsed2[0].0, "docs");
        assert!(matches!(parsed2[0].1, McpTransport::Http { .. }));
    }
}
