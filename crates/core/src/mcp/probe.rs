use crate::model::{AppSettings, McpProbeResult, McpServerEntry, McpToolInfo, McpTransport};
use crate::registry::http::build_http_client;
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// 对单个 MCP Server 执行真实协议握手探测（initialize -> tools/list）
pub async fn probe_mcp_server(entry: &McpServerEntry) -> McpProbeResult {
    probe_mcp_server_with_settings(entry, None).await
}

/// 带应用代理/网络配置的 MCP Server 协议握手探测
pub async fn probe_mcp_server_with_settings(
    entry: &McpServerEntry,
    settings: Option<&AppSettings>,
) -> McpProbeResult {
    let start = Instant::now();
    let res = match &entry.transport {
        McpTransport::Stdio {
            command,
            args,
            env,
            cwd,
        } => probe_stdio(command, args, env, cwd.as_deref()).await,
        McpTransport::Http { url, headers } | McpTransport::Sse { url, headers } => {
            probe_http_or_sse(url, headers, settings).await
        }
    };
    let latency_ms = start.elapsed().as_millis() as u64;

    match res {
        Ok(outcome) => McpProbeResult {
            server_name: entry.name.clone(),
            agent_id: entry.agent_id.clone(),
            ok: !outcome.auth_required,
            auth_required: outcome.auth_required,
            latency_ms,
            server_info: outcome.server_info,
            protocol_version: outcome.protocol_version,
            tools: outcome.tools,
            error_message: outcome.note,
            probed_at: Utc::now(),
        },
        Err(err) => McpProbeResult {
            server_name: entry.name.clone(),
            agent_id: entry.agent_id.clone(),
            ok: false,
            auth_required: false,
            latency_ms,
            server_info: None,
            protocol_version: None,
            tools: Vec::new(),
            error_message: Some(err),
            probed_at: Utc::now(),
        },
    }
}

struct ProbeSuccess {
    auth_required: bool,
    server_info: Option<String>,
    protocol_version: Option<String>,
    tools: Vec<McpToolInfo>,
    note: Option<String>,
}

fn spawn_stdio_process(
    command: &str,
    args: &[String],
    env: &BTreeMap<String, String>,
    cwd: Option<&str>,
) -> std::io::Result<tokio::process::Child> {
    let build = |cmd_prog: &str, cmd_args: &[String]| {
        let mut c = Command::new(cmd_prog);
        c.args(cmd_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for (k, v) in env {
            c.env(k, v);
        }
        if let Some(dir) = cwd {
            if !dir.trim().is_empty() {
                c.current_dir(dir);
            }
        }
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        c
    };

    let mut direct = build(command, args);
    match direct.spawn() {
        Ok(child) => Ok(child),
        Err(err) if cfg!(windows) && err.kind() == std::io::ErrorKind::NotFound => {
            // Windows 上 npx/uvx/pnpm 等常为 .cmd/.bat 脚本，回退经 cmd /C 启动
            let mut wrapped = vec!["/C".to_string(), command.to_string()];
            wrapped.extend(args.iter().cloned());
            build("cmd", &wrapped).spawn()
        }
        Err(err) => Err(err),
    }
}

async fn read_jsonrpc_response<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    expected_id: u64,
) -> std::result::Result<Value, String> {
    let mut line = String::new();
    for _ in 0..200 {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .await
            .map_err(|e| format!("读取 stdout 失败: {e}"))?;
        if n == 0 {
            return Err("MCP 进程在返回响应前提前退出".to_string());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // 兼容部分带 Content-Length 头的实现
        if let Some(len_str) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            if let Ok(len) = len_str.trim().parse::<usize>() {
                // 读取空行分隔符
                loop {
                    line.clear();
                    let m = reader
                        .read_line(&mut line)
                        .await
                        .map_err(|e| format!("读取响应头失败: {e}"))?;
                    if m == 0 || line.trim().is_empty() {
                        break;
                    }
                }
                let mut buf = vec![0u8; len];
                use tokio::io::AsyncReadExt;
                reader
                    .read_exact(&mut buf)
                    .await
                    .map_err(|e| format!("读取响应体失败: {e}"))?;
                if let Ok(val) = serde_json::from_slice::<Value>(&buf) {
                    if val.get("id").and_then(|v| v.as_u64()) == Some(expected_id) {
                        return Ok(val);
                    }
                }
                continue;
            }
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            if val.get("id").and_then(|v| v.as_u64()) == Some(expected_id) {
                return Ok(val);
            }
        }
    }
    Err("未在输出流中收到匹配的 JSON-RPC 响应".to_string())
}

async fn probe_stdio(
    command: &str,
    args: &[String],
    env: &BTreeMap<String, String>,
    cwd: Option<&str>,
) -> std::result::Result<ProbeSuccess, String> {
    let mut child = spawn_stdio_process(command, args, env, cwd)
        .map_err(|e| format!("启动进程 '{}' 失败: {e}", command))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法打开子进程 stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法打开子进程 stdout".to_string())?;
    let mut stderr_handle = child.stderr.take();

    let mut reader = BufReader::new(stdout);

    let handshake = async {
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "skills-manager", "version": env!("CARGO_PKG_VERSION") }
            }
        });
        let init_line = format!("{init_req}\n");
        stdin
            .write_all(init_line.as_bytes())
            .await
            .map_err(|e| format!("写入 initialize 请求失败: {e}"))?;
        stdin.flush().await.map_err(|e| e.to_string())?;

        let init_resp = read_jsonrpc_response(&mut reader, 1).await?;
        if let Some(err) = init_resp.get("error") {
            return Err(format!("initialize 返回错误: {err}"));
        }
        let (server_info, protocol_version) = parse_initialize_result(&init_resp);

        let notif = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        });
        let _ = stdin.write_all(format!("{notif}\n").as_bytes()).await;
        let _ = stdin.flush().await;

        let tools_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        });
        stdin
            .write_all(format!("{tools_req}\n").as_bytes())
            .await
            .map_err(|e| format!("写入 tools/list 请求失败: {e}"))?;
        stdin.flush().await.map_err(|e| e.to_string())?;

        let tools_resp = read_jsonrpc_response(&mut reader, 2).await?;
        let tools = parse_tools_result(&tools_resp);

        Ok(ProbeSuccess {
            auth_required: false,
            server_info,
            protocol_version,
            tools,
            note: None,
        })
    };

    let result = tokio::time::timeout(PROBE_TIMEOUT, handshake).await;

    // 无论成功或超时，立刻安全回收子进程，绝不留僵尸进程
    let _ = child.kill().await;
    let _ = child.wait().await;

    match result {
        Ok(Ok(ok)) => Ok(ok),
        Ok(Err(e)) => {
            let mut stderr_note = String::new();
            if let Some(mut se) = stderr_handle.take() {
                use tokio::io::AsyncReadExt;
                let mut buf = Vec::new();
                let _ = tokio::time::timeout(Duration::from_millis(200), se.read_to_end(&mut buf))
                    .await;
                let s = String::from_utf8_lossy(&buf).trim().to_string();
                if !s.is_empty() {
                    stderr_note = format!(" | stderr: {}", s.chars().take(240).collect::<String>());
                }
            }
            Err(format!("{e}{stderr_note}"))
        }
        Err(_) => Err(format!("探测超时 ({}s)", PROBE_TIMEOUT.as_secs())),
    }
}

fn expand_env_placeholders(raw: &str) -> String {
    // 单遍扫描展开 ${ENV_VAR}：不重扫已展开内容（杜绝自引用死循环），且缺失变量不阻断后续占位符
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0usize;
    while cursor < raw.len() {
        let rest = &raw[cursor..];
        let Some(rel_start) = rest.find("${") else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..rel_start]);
        let after_open = &rest[rel_start + 2..];
        let Some(rel_end) = after_open.find('}') else {
            out.push_str(&rest[rel_start..]);
            break;
        };
        let var_name = &after_open[..rel_end];
        if !var_name.is_empty() {
            if let Ok(val) = std::env::var(var_name) {
                out.push_str(&val);
            } else {
                out.push_str(&rest[rel_start..rel_start + 2 + rel_end + 1]);
            }
        } else {
            out.push_str("${}");
        }
        cursor += rel_start + 2 + rel_end + 1;
    }
    out
}

fn parse_sse_or_json_body(body: &str, expected_id: u64) -> Option<Value> {
    let trimmed = body.trim();
    if trimmed.starts_with('{') {
        return serde_json::from_str(trimmed).ok();
    }
    for line in trimmed.lines() {
        if let Some(data) = line.strip_prefix("data:").map(|s| s.trim()) {
            if let Ok(val) = serde_json::from_str::<Value>(data) {
                if val.get("id").and_then(|v| v.as_u64()) == Some(expected_id)
                    || val.get("result").is_some()
                {
                    return Some(val);
                }
            }
        }
    }
    None
}

async fn probe_http_or_sse(
    url: &str,
    headers: &BTreeMap<String, String>,
    settings: Option<&AppSettings>,
) -> std::result::Result<ProbeSuccess, String> {
    let client = match settings {
        Some(cfg) => build_http_client(cfg, PROBE_TIMEOUT.as_secs()).map_err(|e| e.to_string())?,
        None => reqwest::Client::builder()
            .timeout(PROBE_TIMEOUT)
            .user_agent(concat!("skills-manager/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())?,
    };

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "skills-manager", "version": env!("CARGO_PKG_VERSION") }
        }
    });

    let apply_headers = |mut rb: reqwest::RequestBuilder, session_id: Option<&str>| {
        rb = rb
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json");
        if let Some(sid) = session_id {
            rb = rb.header("Mcp-Session-Id", sid);
        }
        for (k, v) in headers {
            rb = rb.header(k.as_str(), expand_env_placeholders(v));
        }
        rb
    };

    let resp = apply_headers(client.post(url), None)
        .json(&init_req)
        .send()
        .await
        .map_err(|e| format!("HTTP 请求失败: {e}"))?;

    let status = resp.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Ok(ProbeSuccess {
            auth_required: true,
            server_info: None,
            protocol_version: None,
            tools: Vec::new(),
            note: Some(format!("服务端返回 HTTP {status}，需要 OAuth 或 Token 鉴权")),
        });
    }
    if !status.is_success() {
        return Err(format!("服务端返回异常状态码 HTTP {status}"));
    }

    let session_id = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let body = resp.text().await.map_err(|e| e.to_string())?;
    let init_val = parse_sse_or_json_body(&body, 1)
        .ok_or_else(|| "无法从 HTTP/SSE 响应解析 initialize JSON-RPC 结果".to_string())?;
    if let Some(err) = init_val.get("error") {
        return Err(format!("initialize 返回错误: {err}"));
    }
    let (server_info, protocol_version) = parse_initialize_result(&init_val);

    // 发送 notifications/initialized（忽略非致命错误）
    let _ = apply_headers(client.post(url), session_id.as_deref())
        .json(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .send()
        .await;

    // 请求 tools/list
    let tools_resp = apply_headers(client.post(url), session_id.as_deref())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {}
        }))
        .send()
        .await
        .map_err(|e| format!("tools/list 请求失败: {e}"))?;

    let tools_body = tools_resp.text().await.unwrap_or_default();
    let tools = parse_sse_or_json_body(&tools_body, 2)
        .map(|v| parse_tools_result(&v))
        .unwrap_or_default();

    Ok(ProbeSuccess {
        auth_required: false,
        server_info,
        protocol_version,
        tools,
        note: None,
    })
}

fn parse_initialize_result(resp: &Value) -> (Option<String>, Option<String>) {
    let result = resp.get("result");
    let protocol_version = result
        .and_then(|r| r.get("protocolVersion"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let server_info = result.and_then(|r| r.get("serverInfo")).and_then(|info| {
        let name = info.get("name").and_then(|v| v.as_str())?;
        let ver = info.get("version").and_then(|v| v.as_str());
        Some(match ver {
            Some(v) => format!("{name} v{v}"),
            None => name.to_string(),
        })
    });
    (server_info, protocol_version)
}

fn parse_tools_result(resp: &Value) -> Vec<McpToolInfo> {
    let Some(arr) = resp
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_string();
            let description = item
                .get("description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Some(McpToolInfo { name, description })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Scope;
    use std::path::PathBuf;

    #[tokio::test]
    async fn probes_real_stdio_mock_mcp_server_and_lists_tools() {
        // 使用本机自带 node 跑一个极简内存 JSON-RPC stdio MCP mock 服务，端到端验证握手与 tools/list！
        let js = r#"
const readline = require('readline');
const rl = readline.createInterface({ input: process.stdin });
rl.on('line', (line) => {
  const msg = JSON.parse(line);
  if (msg.method === 'initialize') {
    process.stdout.write(JSON.stringify({
      jsonrpc: '2.0', id: msg.id,
      result: { protocolVersion: '2024-11-05', serverInfo: { name: 'mock-mcp', version: '1.2.3' }, capabilities: { tools: {} } }
    }) + '\n');
  } else if (msg.method === 'tools/list') {
    process.stdout.write(JSON.stringify({
      jsonrpc: '2.0', id: msg.id,
      result: { tools: [
        { name: 'ping', description: 'Ping the mock server' },
        { name: 'echo', description: 'Echo input text' }
      ] }
    }) + '\n');
  }
});
"#;
        let entry = McpServerEntry {
            name: "mock".into(),
            agent_id: "claude-code".into(),
            scope: Scope::Global,
            transport: McpTransport::Stdio {
                command: "node".into(),
                args: vec!["-e".into(), js.into()],
                env: BTreeMap::new(),
                cwd: None,
            },
            enabled: true,
            disabled_via_stash: false,
            managed: false,
            extra_fields: BTreeMap::new(),
            config_path: PathBuf::from("mock.json"),
        };

        let result = probe_mcp_server(&entry).await;
        assert!(result.ok, "probe failed: {:?}", result.error_message);
        assert_eq!(result.server_info.as_deref(), Some("mock-mcp v1.2.3"));
        assert_eq!(result.tools.len(), 2);
        assert_eq!(result.tools[0].name, "ping");
        assert_eq!(result.tools[1].name, "echo");
    }

    #[test]
    fn expand_env_placeholders_handles_missing_and_self_referential_vars() {
        std::env::set_var("SKM_TEST_PRESENT_9182", "secret_val");
        std::env::set_var("SKM_TEST_SELF_9182", "prefix_${SKM_TEST_SELF_9182}_suffix");

        // 缺失变量不应阻断后续合法占位符展开
        let out = expand_env_placeholders("${SKM_TEST_MISSING_9182}:${SKM_TEST_PRESENT_9182}");
        assert_eq!(out, "${SKM_TEST_MISSING_9182}:secret_val");

        // 自引用环境变量不能陷入死循环（在独立线程中限时验证）
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let expanded = expand_env_placeholders("${SKM_TEST_SELF_9182}");
            let _ = tx.send(expanded);
        });
        let expanded = rx
            .recv_timeout(std::time::Duration::from_millis(500))
            .expect("expand_env_placeholders hung in infinite loop on self-referential env var");
        assert_eq!(expanded, "prefix_${SKM_TEST_SELF_9182}_suffix");

        std::env::remove_var("SKM_TEST_PRESENT_9182");
        std::env::remove_var("SKM_TEST_SELF_9182");
    }
}
