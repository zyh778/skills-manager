use crate::error::{CoreError, Result};
use crate::model::{AppSettings, AppUpdateChannel, AppUpdateCheckResult};
use crate::store::{atomic_write_bytes, AppPaths};
use chrono::{DateTime, Duration, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// 规范化代理地址：若省略协议前缀（如 `127.0.0.1:7897`），默认补全 `http://`
pub fn normalize_proxy_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://") {
        Some(trimmed.to_string())
    } else {
        Some(format!("http://{trimmed}"))
    }
}

/// 解析 Windows Internet Settings `ProxyServer` 字符串：
/// - 单一地址：`127.0.0.1:7897` 或 `http://127.0.0.1:7897` -> `Some("http://127.0.0.1:7897")`
/// - 分协议格式：`http=127.0.0.1:7897;https=127.0.0.1:7898` -> `Some("http://127.0.0.1:7898")`
pub fn parse_windows_proxy_server(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains('=') {
        return normalize_proxy_url(trimmed);
    }

    let mut https_val: Option<&str> = None;
    let mut http_val: Option<&str> = None;
    let mut socks_val: Option<&str> = None;

    for part in trimmed.split(';') {
        let Some((scheme, addr)) = part.trim().split_once('=') else {
            continue;
        };
        let addr = addr.trim();
        if addr.is_empty() {
            continue;
        }
        match scheme.trim().to_ascii_lowercase().as_str() {
            "https" => https_val = Some(addr),
            "http" => http_val = Some(addr),
            "socks" | "socks5" => socks_val = Some(addr),
            _ => {}
        }
    }

    if let Some(addr) = https_val.or(http_val) {
        return normalize_proxy_url(addr);
    }
    if let Some(addr) = socks_val {
        let url = if addr.contains("://") {
            addr.to_string()
        } else {
            format!("socks5://{addr}")
        };
        return Some(url);
    }
    None
}

fn normalize_proxy_override(raw: &str) -> String {
    let mut parts = Vec::new();
    for item in raw.split([';', ',']) {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("<local>") {
            parts.push("localhost".to_string());
            parts.push("127.0.0.1".to_string());
            parts.push("::1".to_string());
        } else {
            parts.push(trimmed.trim_start_matches("*.").to_string());
        }
    }
    parts.join(",")
}

fn has_env_proxy() -> bool {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ]
    .iter()
    .any(|k| std::env::var(k).is_ok_and(|v| !v.trim().is_empty()))
}

#[cfg(windows)]
fn read_os_system_proxy() -> Option<(String, Option<String>)> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut enabled = false;
    let mut server: Option<String> = None;
    let mut override_list: Option<String> = None;
    for line in stdout.lines() {
        let trimmed = line.trim();
        let mut parts = trimmed.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let Some(_reg_type) = parts.next() else { continue };
        let rest: String = parts.collect::<Vec<_>>().join(" ");
        if name.eq_ignore_ascii_case("ProxyEnable") {
            enabled = rest == "0x1" || rest == "1";
        } else if name.eq_ignore_ascii_case("ProxyServer") && !rest.is_empty() {
            server = Some(rest);
        } else if name.eq_ignore_ascii_case("ProxyOverride") && !rest.is_empty() {
            override_list = Some(normalize_proxy_override(&rest));
        }
    }
    if !enabled {
        return None;
    }
    let proxy_url = server.as_deref().and_then(parse_windows_proxy_server)?;
    Some((proxy_url, override_list))
}

#[cfg(target_os = "macos")]
fn read_os_system_proxy() -> Option<(String, Option<String>)> {
    let output = std::process::Command::new("scutil")
        .arg("--proxy")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut https_enable = false;
    let mut https_host = String::new();
    let mut https_port = String::new();
    let mut http_enable = false;
    let mut http_host = String::new();
    let mut http_port = String::new();
    for line in stdout.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "HTTPSEnable" => https_enable = val == "1",
            "HTTPSProxy" => https_host = val.to_string(),
            "HTTPSPort" => https_port = val.to_string(),
            "HTTPEnable" => http_enable = val == "1",
            "HTTPProxy" => http_host = val.to_string(),
            "HTTPPort" => http_port = val.to_string(),
            _ => {}
        }
    }
    if https_enable && !https_host.is_empty() && !https_port.is_empty() {
        return Some((format!("http://{https_host}:{https_port}"), None));
    }
    if http_enable && !http_host.is_empty() && !http_port.is_empty() {
        return Some((format!("http://{http_host}:{http_port}"), None));
    }
    None
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read_os_system_proxy() -> Option<(String, Option<String>)> {
    None
}

type CachedOsProxy = (Instant, Option<(String, Option<String>)>);

/// 短周期缓存系统代理探测结果（30 秒），避免批量更新与并发请求时反复拉起 reg.exe / scutil 子进程
fn read_os_system_proxy_cached() -> Option<(String, Option<String>)> {
    static CACHE: OnceLock<Mutex<Option<CachedOsProxy>>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some((ts, cached)) = guard.as_ref() {
            if ts.elapsed() < std::time::Duration::from_secs(30) {
                return cached.clone();
            }
        }
    }
    let fresh = read_os_system_proxy();
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((Instant::now(), fresh.clone()));
    }
    fresh
}

/// 为子进程（git / npm / uv / docker）解析生效代理：
/// 1. 优先使用设置页显式配置的 `http_proxy`
/// 2. 若未配置且进程环境无 `HTTP_PROXY`/`HTTPS_PROXY`，自动继承操作系统系统代理
pub fn resolve_subprocess_proxy(settings: &AppSettings) -> Option<String> {
    if let Some(proxy) = settings
        .http_proxy
        .as_deref()
        .and_then(normalize_proxy_url)
    {
        return Some(proxy);
    }
    if has_env_proxy() {
        return None;
    }
    read_os_system_proxy_cached().map(|(url, _)| url)
}

/// 构建遵循用户代理、环境变量与操作系统系统代理配置的 reqwest 客户端
pub fn build_http_client(settings: &AppSettings, timeout_secs: u64) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(6))
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .pool_max_idle_per_host(12)
        .user_agent("skills-manager/0.2");

    if let Some(proxy_url) = settings.http_proxy.as_deref().and_then(normalize_proxy_url) {
        let proxy = reqwest::Proxy::all(&proxy_url)
            .map_err(|e| CoreError::InvalidInput(format!("无效的代理地址 '{proxy_url}': {e}")))?;
        builder = builder.proxy(proxy);
    } else if !has_env_proxy() {
        if let Some((proxy_url, no_proxy_str)) = read_os_system_proxy_cached() {
            if let Ok(mut proxy) = reqwest::Proxy::all(&proxy_url) {
                if let Some(np) = no_proxy_str.as_deref().filter(|s| !s.is_empty()) {
                    proxy = proxy.no_proxy(reqwest::NoProxy::from_string(np));
                }
                builder = builder.proxy(proxy);
            }
        }
    }

    Ok(builder.build()?)
}

/// 解析有效的 GitHub Token（优先用户设置，其次读取环境变量 GITHUB_TOKEN / GH_TOKEN）
pub fn resolve_github_token(settings: &AppSettings) -> Option<String> {
    if let Some(tok) = settings
        .github_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(tok.to_string());
    }
    for env_key in ["GITHUB_TOKEN", "GH_TOKEN"] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// 发送带可选 GitHub 鉴权头的 GET 请求并返回 JSON
pub async fn github_get_json<T: DeserializeOwned>(
    client: &reqwest::Client,
    settings: &AppSettings,
    url: &str,
) -> Result<T> {
    let mut req = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(token) = resolve_github_token(settings) {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let resp = req.send().await?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        if status.as_u16() == 403 && body.to_ascii_lowercase().contains("rate limit") {
            return Err(CoreError::CommandFailed(
                "GitHub API 速率受限（未认证上限 60 次/小时），请在「设置」中配置可选 GitHub Token"
                    .to_string(),
            ));
        }
        return Err(CoreError::CommandFailed(format!(
            "GitHub API HTTP {status}: {}",
            body.chars().take(180).collect::<String>()
        )));
    }
    Ok(resp.json::<T>().await?)
}

/// 发送带可选 GitHub 鉴权头的 GET 请求并返回纯文本；HTTP 404 返回 `Ok(None)`，网络/限流等异常返回 `Err`
pub async fn github_get_text_opt(
    client: &reqwest::Client,
    settings: &AppSettings,
    url: &str,
) -> Result<Option<String>> {
    let mut req = client.get(url);
    if let Some(token) = resolve_github_token(settings) {
        req = req.header("Authorization", format!("Bearer {token}"));
    }
    let resp = req.send().await?;
    let status = resp.status();
    if status.as_u16() == 404 {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(CoreError::CommandFailed(format!("HTTP {status} ({url})")));
    }
    Ok(Some(resp.text().await?))
}

/// 发送带可选 GitHub 鉴权头的 GET 请求并返回纯文本
pub async fn github_get_text(
    client: &reqwest::Client,
    settings: &AppSettings,
    url: &str,
) -> Result<String> {
    match github_get_text_opt(client, settings, url).await? {
        Some(text) => Ok(text),
        None => Err(CoreError::CommandFailed(format!("HTTP 404 ({url})"))),
    }
}

/// 磁盘缓存封装结构
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedPayload<T> {
    saved_at: DateTime<Utc>,
    data: T,
}

fn cache_file_path(paths: &AppPaths, namespace: &str, key: &str) -> PathBuf {
    let mut hasher = Sha256::new();
    hasher.update(namespace.as_bytes());
    hasher.update([0u8]);
    hasher.update(key.as_bytes());
    let digest = hex::encode(hasher.finalize());
    paths
        .cache_dir()
        .join(format!("{namespace}_{}.json", &digest[..16]))
}

/// 读取未过期的磁盘缓存
pub fn read_cache<T: DeserializeOwned>(
    paths: &AppPaths,
    namespace: &str,
    key: &str,
    max_age_secs: i64,
) -> Option<T> {
    let file = cache_file_path(paths, namespace, key);
    let raw = fs::read_to_string(file).ok()?;
    let payload: CachedPayload<T> = serde_json::from_str(&raw).ok()?;
    if Utc::now() - payload.saved_at <= Duration::seconds(max_age_secs) {
        Some(payload.data)
    } else {
        None
    }
}

/// 读取任意年龄的磁盘缓存（用于网络异常时的离线兜底）
pub fn read_cache_stale<T: DeserializeOwned>(
    paths: &AppPaths,
    namespace: &str,
    key: &str,
) -> Option<T> {
    let file = cache_file_path(paths, namespace, key);
    let raw = fs::read_to_string(file).ok()?;
    let payload: CachedPayload<T> = serde_json::from_str(&raw).ok()?;
    Some(payload.data)
}

/// 原子写入磁盘缓存
pub fn write_cache<T: Serialize>(paths: &AppPaths, namespace: &str, key: &str, data: &T) {
    let _ = paths.ensure_dirs();
    let payload = CachedPayload {
        saved_at: Utc::now(),
        data,
    };
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        let _ = atomic_write_bytes(&cache_file_path(paths, namespace, key), &bytes);
    }
}

/// RFC 3986 URL 路径/查询组件百分比编码
pub fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        let b = *byte;
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// GitHub API 连通性与限流配额探测结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubQuotaProbeResult {
    pub ok: bool,
    pub authenticated: bool,
    pub remaining: u32,
    pub limit: u32,
    pub reset_at: Option<DateTime<Utc>>,
    pub latency_ms: u64,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GithubRateLimitResp {
    resources: GithubRateLimitResources,
}

#[derive(Debug, Deserialize)]
struct GithubRateLimitResources {
    core: GithubRateLimitCore,
}

#[derive(Debug, Deserialize)]
struct GithubRateLimitCore {
    limit: u32,
    remaining: u32,
    reset: i64,
}

/// 探测当前代理与 GitHub Token 连通性及 API 剩余限流额度
pub async fn probe_github_connection(settings: &AppSettings) -> GithubQuotaProbeResult {
    let t0 = std::time::Instant::now();
    let token = resolve_github_token(settings);
    let authenticated = token.is_some();

    let client = match build_http_client(settings, 12) {
        Ok(c) => c,
        Err(e) => {
            return GithubQuotaProbeResult {
                ok: false,
                authenticated,
                remaining: 0,
                limit: 0,
                reset_at: None,
                latency_ms: t0.elapsed().as_millis() as u64,
                message: e.to_string(),
            };
        }
    };

    let mut req = client
        .get("https://api.github.com/rate_limit")
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(tok) = &token {
        req = req.header("Authorization", format!("Bearer {tok}"));
    }

    match req.send().await {
        Ok(resp) => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            let status = resp.status();
            if status.is_success() {
                match resp.json::<GithubRateLimitResp>().await {
                    Ok(parsed) => {
                        let core = parsed.resources.core;
                        let reset_at = DateTime::<Utc>::from_timestamp(core.reset, 0);
                        GithubQuotaProbeResult {
                            ok: true,
                            authenticated: core.limit > 60 || authenticated,
                            remaining: core.remaining,
                            limit: core.limit,
                            reset_at,
                            latency_ms,
                            message: format!(
                                "连接成功 ({latency_ms}ms) · 配额 {}/{}",
                                core.remaining, core.limit
                            ),
                        }
                    }
                    Err(e) => GithubQuotaProbeResult {
                        ok: false,
                        authenticated,
                        remaining: 0,
                        limit: 0,
                        reset_at: None,
                        latency_ms,
                        message: format!("响应解析失败: {e}"),
                    },
                }
            } else if status.as_u16() == 401 {
                GithubQuotaProbeResult {
                    ok: false,
                    authenticated,
                    remaining: 0,
                    limit: 0,
                    reset_at: None,
                    latency_ms,
                    message: "GitHub Token 无效或已过期 (HTTP 401)".to_string(),
                }
            } else {
                GithubQuotaProbeResult {
                    ok: false,
                    authenticated,
                    remaining: 0,
                    limit: 0,
                    reset_at: None,
                    latency_ms,
                    message: format!("GitHub API 返回 HTTP {status}"),
                }
            }
        }
        Err(e) => GithubQuotaProbeResult {
            ok: false,
            authenticated,
            remaining: 0,
            limit: 0,
            reset_at: None,
            latency_ms: t0.elapsed().as_millis() as u64,
            message: format!("网络连接失败: {e}"),
        },
    }
}

/// GitHub Release 信息结构（用于应用自身更新检测）
#[derive(Debug, Deserialize)]
struct GithubReleaseEntry {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<DateTime<Utc>>,
}

/// 比较 semver 版本字符串，若 `latest` 严格高于 `current` 返回 `true`
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    fn parse(v: &str) -> Option<(Vec<u64>, Option<String>)> {
        let trimmed = v.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = match trimmed.split_once('-') {
            Some((c, p)) => (c, Some(p.to_ascii_lowercase())),
            None => (trimmed, None),
        };
        let nums: Vec<u64> = core
            .split('.')
            .map(|seg| seg.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()?;
        if nums.is_empty() {
            return None;
        }
        Some((nums, pre))
    }

    let Some((cur_nums, cur_pre)) = parse(current) else {
        return false;
    };
    let Some((lat_nums, lat_pre)) = parse(latest) else {
        return false;
    };
    let len = cur_nums.len().max(lat_nums.len());
    for i in 0..len {
        let a = *cur_nums.get(i).unwrap_or(&0);
        let b = *lat_nums.get(i).unwrap_or(&0);
        if b != a {
            return b > a;
        }
    }
    match (cur_pre, lat_pre) {
        (Some(_), None) => true,  // 正式版高于同号预发布版
        (None, Some(_)) => false, // 预发布版不高于同号正式版
        (Some(a), Some(b)) => b > a,
        (None, None) => false,
    }
}

/// 检查 Skills Manager 应用自身 GitHub Release 更新（复用代理与可选 GitHub Token）
pub async fn check_app_update(
    settings: &AppSettings,
    repo_slug: &str,
    current_version: &str,
    channel: AppUpdateChannel,
) -> AppUpdateCheckResult {
    let checked_at = Utc::now();
    let base_err = |msg: String| AppUpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: None,
        has_update: false,
        release_url: None,
        release_name: None,
        release_notes: None,
        published_at: None,
        checked_at,
        error: Some(msg),
    };

    let client = match build_http_client(settings, 12) {
        Ok(c) => c,
        Err(e) => return base_err(e.to_string()),
    };

    let url = match channel {
        AppUpdateChannel::Stable => {
            format!("https://api.github.com/repos/{repo_slug}/releases/latest")
        }
        AppUpdateChannel::Prerelease => {
            format!("https://api.github.com/repos/{repo_slug}/releases?per_page=10")
        }
    };

    let mut req = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(token) = resolve_github_token(settings) {
        req = req.header("Authorization", format!("Bearer {token}"));
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return base_err(format!("网络连接失败: {e}")),
    };
    let status = resp.status();
    if status.as_u16() == 404 {
        // 尚无已发布 Release，视为当前已是最新
        return AppUpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(current_version.to_string()),
            has_update: false,
            release_url: Some(format!("https://github.com/{repo_slug}/releases")),
            release_name: None,
            release_notes: None,
            published_at: None,
            checked_at,
            error: None,
        };
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        if status.as_u16() == 403 && body.to_ascii_lowercase().contains("rate limit") {
            return base_err(
                "GitHub API 速率受限，可在「设置 → 网络与更新」中配置可选 GitHub Token".to_string(),
            );
        }
        return base_err(format!("GitHub API 返回 HTTP {status}"));
    }

    let release_opt: Option<GithubReleaseEntry> = match channel {
        AppUpdateChannel::Stable => match resp.json::<GithubReleaseEntry>().await {
            Ok(rel) if !rel.draft && !rel.prerelease => Some(rel),
            Ok(_) => None,
            Err(e) => return base_err(format!("解析发布信息失败: {e}")),
        },
        AppUpdateChannel::Prerelease => match resp.json::<Vec<GithubReleaseEntry>>().await {
            Ok(list) => list.into_iter().find(|r| !r.draft),
            Err(e) => return base_err(format!("解析发布列表失败: {e}")),
        },
    };

    let Some(rel) = release_opt else {
        return AppUpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: Some(current_version.to_string()),
            has_update: false,
            release_url: Some(format!("https://github.com/{repo_slug}/releases")),
            release_name: None,
            release_notes: None,
            published_at: None,
            checked_at,
            error: None,
        };
    };

    let clean_ver = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_semver(current_version, &clean_ver);
    AppUpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: Some(clean_ver),
        has_update,
        release_url: rel
            .html_url
            .or_else(|| Some(format!("https://github.com/{repo_slug}/releases"))),
        release_name: rel.name.filter(|s| !s.trim().is_empty()),
        release_notes: rel.body.filter(|s| !s.trim().is_empty()),
        published_at: rel.published_at,
        checked_at,
        error: None,
    }
}

/// 跨平台轻量探测本机 PATH 中是否具备指定可执行命令（如 npx / uvx / docker）
pub fn detect_binary_available(binary: &str) -> bool {
    let trimmed = binary.trim();
    if trimmed.is_empty() {
        return false;
    }
    let candidate_path = std::path::Path::new(trimmed);
    if candidate_path.is_absolute() || trimmed.contains('/') || trimmed.contains('\\') {
        return candidate_path.is_file();
    }

    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };

    #[cfg(windows)]
    let exts: Vec<String> = {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into());
        let mut list = vec![String::new()];
        for ext in pathext.split(';') {
            let e = ext.trim();
            if !e.is_empty() {
                list.push(e.to_ascii_lowercase());
            }
        }
        list
    };

    for dir in std::env::split_paths(&path_var) {
        #[cfg(windows)]
        {
            for ext in &exts {
                let name = if ext.is_empty() {
                    trimmed.to_string()
                } else {
                    format!("{trimmed}{ext}")
                };
                if dir.join(name).is_file() {
                    return true;
                }
            }
        }
        #[cfg(not(windows))]
        {
            let full = dir.join(trimmed);
            if full.is_file() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_url_components_and_roundtrips_cache() {
        assert_eq!(
            url_encode_component("io.modelcontextprotocol/server-everything"),
            "io.modelcontextprotocol%2Fserver-everything"
        );
        assert_eq!(url_encode_component("hello world"), "hello%20world");

        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));
        write_cache(&paths, "test", "k1", &vec!["alpha".to_string()]);
        let hit: Option<Vec<String>> = read_cache(&paths, "test", "k1", 3600);
        assert_eq!(hit, Some(vec!["alpha".to_string()]));
    }

    #[test]
    fn parses_windows_proxy_server_formats() {
        assert_eq!(
            parse_windows_proxy_server("127.0.0.1:7897"),
            Some("http://127.0.0.1:7897".to_string())
        );
        assert_eq!(
            parse_windows_proxy_server("http://127.0.0.1:7890"),
            Some("http://127.0.0.1:7890".to_string())
        );
        assert_eq!(
            parse_windows_proxy_server("http=127.0.0.1:7890;https=127.0.0.1:7891"),
            Some("http://127.0.0.1:7891".to_string())
        );
        assert_eq!(
            parse_windows_proxy_server("socks=127.0.0.1:1080"),
            Some("socks5://127.0.0.1:1080".to_string())
        );
        assert_eq!(parse_windows_proxy_server(""), None);
        assert_eq!(
            normalize_proxy_override("localhost;*.internal;<local>"),
            "localhost,internal,localhost,127.0.0.1,::1"
        );
    }

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_semver("0.2.0", "0.2.1"));
        assert!(is_newer_semver("0.2.0", "v0.3.0"));
        assert!(is_newer_semver("0.2.0-beta.1", "0.2.0"));
        assert!(!is_newer_semver("0.2.0", "0.2.0"));
        assert!(!is_newer_semver("0.2.0", "0.2.0-beta.1"));
        assert!(!is_newer_semver("0.2.1", "0.2.0"));
    }
}
