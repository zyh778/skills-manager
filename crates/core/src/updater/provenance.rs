use crate::error::Result;
use crate::model::{
    McpRuntimeKind, McpServerEntry, McpSourceKind, McpSourceRecord, McpTransport, Scope,
    SkillEntry, SkillSourceRecord, SourcesRegistry,
};
use crate::skills::installer::parse_git_spec;
use crate::store::{atomic_write_bytes, AppPaths};
use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn skill_source_key(scope: &Scope, agent_id: &str, dir_name: &str) -> String {
    format!(
        "{}::{}::{}",
        scope.stable_id(),
        agent_id,
        dir_name.to_ascii_lowercase()
    )
}

pub fn mcp_source_key(scope: &Scope, agent_id: &str, server_name: &str) -> String {
    format!(
        "{}::{}::{}",
        scope.stable_id(),
        agent_id,
        server_name.to_ascii_lowercase()
    )
}

/// 加载外部零侵入来源追踪数据库（~/.skills-manager/sources.json）
pub fn load_sources(paths: &AppPaths) -> Result<SourcesRegistry> {
    let file = paths.sources_file();
    if !file.exists() {
        return Ok(SourcesRegistry::default());
    }
    let raw = fs::read_to_string(&file).map_err(|e| crate::CoreError::io(&file, e))?;
    match serde_json::from_str::<SourcesRegistry>(&raw) {
        Ok(reg) => Ok(reg),
        Err(_) => Ok(SourcesRegistry::default()),
    }
}

/// 原子持久化来源追踪数据库
pub fn save_sources(paths: &AppPaths, registry: &SourcesRegistry) -> Result<()> {
    paths.ensure_dirs()?;
    let json = serde_json::to_string_pretty(registry)?;
    atomic_write_bytes(&paths.sources_file(), json.as_bytes())
}

/// 记录单个 Skill 的安装/更新来源
pub fn record_skill_source(paths: &AppPaths, record: SkillSourceRecord) -> Result<()> {
    let mut reg = load_sources(paths)?;
    let key = format!(
        "{}::{}::{}",
        record.scope_id,
        record.agent_id,
        record.dir_name.to_ascii_lowercase()
    );
    reg.skills.insert(key, record);
    save_sources(paths, &reg)
}

/// 跨 Agent 复制 Skill 时自动继承来源记录
#[allow(clippy::too_many_arguments)]
pub fn inherit_skill_source(
    paths: &AppPaths,
    from_scope: &Scope,
    from_agent_id: &str,
    from_dir_name: &str,
    to_scope: &Scope,
    to_agent_id: &str,
    to_dir_name: &str,
    installed_hash: &str,
) -> Result<()> {
    let mut reg = load_sources(paths)?;
    let src_key = skill_source_key(from_scope, from_agent_id, from_dir_name);
    if let Some(existing) = reg.skills.get(&src_key).cloned() {
        let mut cloned = existing;
        cloned.scope_id = to_scope.stable_id();
        cloned.agent_id = to_agent_id.to_string();
        cloned.dir_name = to_dir_name.to_string();
        if !installed_hash.is_empty() {
            cloned.installed_content_hash = installed_hash.to_string();
        }
        cloned.updated_at = Utc::now();
        let dst_key = skill_source_key(to_scope, to_agent_id, to_dir_name);
        reg.skills.insert(dst_key, cloned);
        save_sources(paths, &reg)?;
    }
    Ok(())
}

pub fn remove_skill_source(
    paths: &AppPaths,
    scope: &Scope,
    agent_id: &str,
    dir_name: &str,
) -> Result<()> {
    let mut reg = load_sources(paths)?;
    let key = skill_source_key(scope, agent_id, dir_name);
    if reg.skills.remove(&key).is_some() {
        save_sources(paths, &reg)?;
    }
    Ok(())
}

/// 手动为存量 Skill 绑定 Git / GitHub 更新源
#[allow(clippy::too_many_arguments)]
pub fn bind_skill_git_source(
    paths: &AppPaths,
    scope: &Scope,
    agent_id: &str,
    dir_name: &str,
    raw_git_url: &str,
    subpath_override: Option<String>,
    branch_override: Option<String>,
    store_item_id: Option<String>,
    installed_commit: Option<String>,
    installed_content_hash: &str,
) -> Result<SkillSourceRecord> {
    let spec = parse_git_spec(raw_git_url)?;
    let record = SkillSourceRecord {
        scope_id: scope.stable_id(),
        agent_id: agent_id.to_string(),
        dir_name: dir_name.to_string(),
        git_url: spec.clone_url,
        github_owner_repo: spec.github_owner_repo,
        branch: branch_override.or(spec.branch),
        subpath: subpath_override.or(spec.subpath),
        installed_commit,
        installed_content_hash: installed_content_hash.to_string(),
        store_item_id,
        updated_at: Utc::now(),
    };
    record_skill_source(paths, record.clone())?;
    Ok(record)
}

/// 记录单个 MCP 的来源信息
pub fn record_mcp_source(paths: &AppPaths, record: McpSourceRecord) -> Result<()> {
    let mut reg = load_sources(paths)?;
    let key = format!(
        "{}::{}::{}",
        record.scope_id,
        record.agent_id,
        record.server_name.to_ascii_lowercase()
    );
    reg.mcps.insert(key, record);
    save_sources(paths, &reg)
}

/// 跨 Agent 复制 MCP 时自动继承来源记录
pub fn inherit_mcp_source(
    paths: &AppPaths,
    from_scope: &Scope,
    from_agent_id: &str,
    from_server_name: &str,
    to_scope: &Scope,
    to_agent_id: &str,
    to_server_name: &str,
) -> Result<()> {
    let mut reg = load_sources(paths)?;
    let src_key = mcp_source_key(from_scope, from_agent_id, from_server_name);
    if let Some(existing) = reg.mcps.get(&src_key).cloned() {
        let mut cloned = existing;
        cloned.scope_id = to_scope.stable_id();
        cloned.agent_id = to_agent_id.to_string();
        cloned.server_name = to_server_name.to_string();
        cloned.updated_at = Utc::now();
        let dst_key = mcp_source_key(to_scope, to_agent_id, to_server_name);
        reg.mcps.insert(dst_key, cloned);
        save_sources(paths, &reg)?;
    }
    Ok(())
}

pub fn remove_mcp_source(
    paths: &AppPaths,
    scope: &Scope,
    agent_id: &str,
    server_name: &str,
) -> Result<()> {
    let mut reg = load_sources(paths)?;
    let key = mcp_source_key(scope, agent_id, server_name);
    if reg.mcps.remove(&key).is_some() {
        save_sources(paths, &reg)?;
    }
    Ok(())
}

/// 手动为存量 MCP 关联官方 Registry 条目
pub fn bind_mcp_registry_source(
    paths: &AppPaths,
    scope: &Scope,
    agent_id: &str,
    server_name: &str,
    registry_name: &str,
    entry: &McpServerEntry,
) -> Result<McpSourceRecord> {
    let clean = registry_name.trim().to_string();
    let (inferred_kind, inferred_ver) = infer_mcp_source(entry)
        .map(|(k, v)| (Some(k), v))
        .unwrap_or((None, None));

    let (source, installed_url) = match &entry.transport {
        McpTransport::Http { url, .. } | McpTransport::Sse { url, .. } => (
            McpSourceKind::RemoteRegistry {
                registry_name: clean,
            },
            Some(url.clone()),
        ),
        McpTransport::Stdio { .. } => {
            let (pkg_rt, pkg_id) = match inferred_kind {
                Some(McpSourceKind::NpmPackage { package_name }) => {
                    (Some(McpRuntimeKind::Npm), Some(package_name))
                }
                Some(McpSourceKind::PypiPackage { package_name }) => {
                    (Some(McpRuntimeKind::Pypi), Some(package_name))
                }
                Some(McpSourceKind::DockerImage { image }) => {
                    (Some(McpRuntimeKind::Oci), Some(image))
                }
                _ => (None, None),
            };
            (
                McpSourceKind::OfficialRegistry {
                    registry_name: clean,
                    package_runtime: pkg_rt,
                    package_identifier: pkg_id,
                },
                None,
            )
        }
    };

    let record = McpSourceRecord {
        scope_id: scope.stable_id(),
        agent_id: agent_id.to_string(),
        server_name: server_name.to_string(),
        source,
        installed_version: inferred_ver,
        installed_url,
        updated_at: Utc::now(),
    };
    record_mcp_source(paths, record.clone())?;
    Ok(record)
}

/// 查找同一作用域下其他 Agent 中同源同名的 Skill 副本（供按需联动更新使用）
pub fn find_linked_skill_peers<'a>(
    registry: &SourcesRegistry,
    scope: &Scope,
    skills: &'a [SkillEntry],
    primary: &SkillEntry,
) -> Vec<&'a SkillEntry> {
    let primary_key = skill_source_key(scope, &primary.agent_id, &primary.dir_name);
    let primary_rec = registry.skills.get(&primary_key);
    let canonical = primary.canonical_key();

    skills
        .iter()
        .filter(|sk| {
            !sk.origin.is_read_only()
                && sk.agent_id != primary.agent_id
                && sk.canonical_key() == canonical
        })
        .filter(|sk| {
            let peer_key = skill_source_key(scope, &sk.agent_id, &sk.dir_name);
            match (primary_rec, registry.skills.get(&peer_key)) {
                (Some(a), Some(b)) => {
                    a.git_url.eq_ignore_ascii_case(&b.git_url) && a.subpath == b.subpath
                }
                // 若另一 Agent 尚无来源记录但内容哈希完全一致，也视为同源副本
                (Some(_), None) => {
                    !primary.content_hash.is_empty() && sk.content_hash == primary.content_hash
                }
                _ => false,
            }
        })
        .collect()
}

/// 查找同一作用域下其他 Agent 中同源同名的 MCP 副本（供按需联动更新使用）
pub fn find_linked_mcp_peers<'a>(
    registry: &SourcesRegistry,
    scope: &Scope,
    mcps: &'a [McpServerEntry],
    primary: &McpServerEntry,
) -> Vec<&'a McpServerEntry> {
    let primary_key = mcp_source_key(scope, &primary.agent_id, primary.server_name());
    let primary_rec = registry.mcps.get(&primary_key).map(|r| r.source.clone());
    let primary_inferred = primary_rec.or_else(|| infer_mcp_source(primary).map(|(k, _)| k));
    let canonical = primary.canonical_key();

    mcps.iter()
        .filter(|m| m.agent_id != primary.agent_id && m.canonical_key() == canonical)
        .filter(|m| {
            let peer_key = mcp_source_key(scope, &m.agent_id, &m.name);
            let peer_src = registry
                .mcps
                .get(&peer_key)
                .map(|r| r.source.clone())
                .or_else(|| infer_mcp_source(m).map(|(k, _)| k));
            match (&primary_inferred, &peer_src) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            }
        })
        .collect()
}

trait McpNameHelper {
    fn server_name(&self) -> &str;
}
impl McpNameHelper for McpServerEntry {
    fn server_name(&self) -> &str {
        &self.name
    }
}

/// 纯 Rust 极速解析 `.git/` 元信息（免拉起 3 次 git 子进程）；仅在特殊 worktree 或缺失时回退 git 命令
fn detect_local_git_fast(git_dir: &Path) -> Option<(String, Option<String>, Option<String>)> {
    if !git_dir.is_dir() {
        return None;
    }

    // 1. 解析 .git/config 中的 [remote "origin"] url
    let config_raw = std::fs::read_to_string(git_dir.join("config")).ok()?;
    let mut in_origin = false;
    let mut remote_url: Option<String> = None;
    for line in config_raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed[1..trimmed.len() - 1].trim();
            in_origin = section == r#"remote "origin""#;
            continue;
        }
        if in_origin {
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim().eq_ignore_ascii_case("url") {
                    let val = v.trim();
                    if !val.is_empty() {
                        remote_url = Some(val.to_string());
                        break;
                    }
                }
            }
        }
    }
    let remote = remote_url?;

    // 2. 解析 .git/HEAD -> 分支名与当前提交 SHA（兼容 loose ref 与 packed-refs）
    let head_raw = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head_trim = head_raw.trim();
    let (branch, commit) = if let Some(ref_path) = head_trim.strip_prefix("ref:") {
        let ref_rel = ref_path.trim();
        let branch_name = ref_rel
            .strip_prefix("refs/heads/")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
        let loose = std::fs::read_to_string(git_dir.join(ref_rel))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let sha = loose.or_else(|| {
            let packed = std::fs::read_to_string(git_dir.join("packed-refs")).ok()?;
            for line in packed.lines() {
                let l = line.trim();
                if l.is_empty() || l.starts_with('#') || l.starts_with('^') {
                    continue;
                }
                let mut parts = l.split_whitespace();
                let Some(s) = parts.next() else { continue };
                let Some(r) = parts.next() else { continue };
                if r == ref_rel {
                    return Some(s.to_string());
                }
            }
            None
        });
        (branch_name, sha)
    } else if head_trim.len() >= 7 && head_trim.bytes().all(|b| b.is_ascii_hexdigit()) {
        (None, Some(head_trim.to_string()))
    } else {
        (None, None)
    };

    Some((remote, branch, commit))
}

/// 轻量探测存量 Skill 目录本身是否为 Git 仓库（含 .git；优先纯 Rust 读取，失败再回退 git 子进程）
pub fn detect_local_git_skill(skill_dir: &Path) -> Option<(String, Option<String>, Option<String>)> {
    let dot_git = skill_dir.join(".git");
    if !dot_git.exists() {
        return None;
    }
    if let Some(fast) = detect_local_git_fast(&dot_git) {
        return Some(fast);
    }
    let remote = run_git_sync(skill_dir, &["config", "--get", "remote.origin.url"])?;
    let branch = run_git_sync(skill_dir, &["rev-parse", "--abbrev-ref", "HEAD"])
        .filter(|b| b != "HEAD");
    let commit = run_git_sync(skill_dir, &["rev-parse", "HEAD"]);
    Some((remote, branch, commit))
}

fn run_git_sync(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// 从存量 MCP 配置的 command / args 自动推断包来源与当前锁定版本号
pub fn infer_mcp_source(entry: &McpServerEntry) -> Option<(McpSourceKind, Option<String>)> {
    let McpTransport::Stdio { command, args, .. } = &entry.transport else {
        return None;
    };

    let cmd_base = Path::new(command)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(command)
        .to_ascii_lowercase();

    // 1. npx / pnpx / bunx / npm exec
    if matches!(cmd_base.as_str(), "npx" | "pnpx" | "bunx")
        || (cmd_base == "npm" && args.first().map(String::as_str) == Some("exec"))
    {
        let start_idx = if cmd_base == "npm" { 1 } else { 0 };
        if let Some(pkg_token) = extract_npm_package_arg(&args[start_idx..]) {
            let (pkg_name, ver) = split_npm_package_version(&pkg_token);
            if !pkg_name.is_empty() {
                return Some((McpSourceKind::NpmPackage { package_name: pkg_name }, ver));
            }
        }
    }

    // 2. uvx / uv tool run / pipx run
    if cmd_base == "uvx"
        || (cmd_base == "uv"
            && args.len() >= 2
            && args[0] == "tool"
            && args[1] == "run")
        || (cmd_base == "pipx" && args.first().map(String::as_str) == Some("run"))
    {
        let start_idx = match cmd_base.as_str() {
            "uvx" => 0,
            "uv" => 2,
            _ => 1,
        };
        if let Some(pkg_token) = extract_pypi_package_arg(&args[start_idx..]) {
            let (pkg_name, ver) = split_pypi_package_version(&pkg_token);
            if !pkg_name.is_empty() {
                return Some((
                    McpSourceKind::PypiPackage {
                        package_name: pkg_name,
                    },
                    ver,
                ));
            }
        }
    }

    // 3. docker run ... <image[:tag]>
    if cmd_base == "docker" && args.first().map(String::as_str) == Some("run") {
        if let Some(img_token) = extract_docker_image_arg(&args[1..]) {
            let (img, tag) = split_docker_image_tag(&img_token);
            if !img.is_empty() {
                return Some((McpSourceKind::DockerImage { image: img }, tag));
            }
        }
    }

    // 4. 本地脚本/二进制指向 Git 仓库（node / python / 绝对路径）
    let mut candidate_paths: Vec<PathBuf> = Vec::new();
    let cmd_path = PathBuf::from(command);
    if cmd_path.is_absolute() && cmd_path.exists() {
        candidate_paths.push(cmd_path);
    }
    for a in args {
        if a.starts_with('-') {
            continue;
        }
        let p = PathBuf::from(a);
        if p.is_absolute() && p.exists() {
            candidate_paths.push(p);
        }
    }
    for path in candidate_paths {
        if let Some(repo_root) = find_enclosing_git_repo(&path, 5) {
            return Some((
                McpSourceKind::LocalGit {
                    repo_path: repo_root,
                },
                None,
            ));
        }
    }

    None
}

fn find_enclosing_git_repo(start: &Path, max_up: usize) -> Option<PathBuf> {
    let mut cur = if start.is_file() {
        start.parent()?
    } else {
        start
    };
    for _ in 0..=max_up {
        if cur.join(".git").exists() {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
    None
}

pub(crate) fn extract_npm_package_arg(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            return args.get(i + 1).cloned();
        }
        if matches!(a, "-p" | "--package") {
            return args.get(i + 1).cloned();
        }
        if let Some(rest) = a.strip_prefix("--package=") {
            return Some(rest.to_string());
        }
        if a.starts_with('-') {
            // 带参数值的常见 npx 旗标跳过其值
            if matches!(a, "-c" | "--call" | "--cache" | "--registry") {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        return Some(a.to_string());
    }
    None
}

pub(crate) fn split_npm_package_version(spec: &str) -> (String, Option<String>) {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return (String::new(), None);
    }
    // 处理 scoped package 如 @scope/pkg@1.2.3 或 @scope/pkg
    let search_start = if trimmed.starts_with('@') {
        trimmed.find('/').map(|i| i + 1).unwrap_or(0)
    } else {
        0
    };
    if let Some(rel_at) = trimmed[search_start..].rfind('@') {
        let idx = search_start + rel_at;
        let name = trimmed[..idx].to_string();
        let ver = trimmed[idx + 1..].trim();
        let pinned = (!ver.is_empty() && !ver.eq_ignore_ascii_case("latest"))
            .then(|| ver.to_string());
        (name, pinned)
    } else {
        (trimmed.to_string(), None)
    }
}

pub(crate) fn extract_pypi_package_arg(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--from" {
            return args.get(i + 1).cloned();
        }
        if let Some(rest) = a.strip_prefix("--from=") {
            return Some(rest.to_string());
        }
        if a.starts_with('-') {
            if matches!(a, "--with" | "--python" | "-p" | "--index-url" | "-i") {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        return Some(a.to_string());
    }
    None
}

pub(crate) fn split_pypi_package_version(spec: &str) -> (String, Option<String>) {
    let trimmed = spec.trim();
    if let Some((name, ver)) = trimmed.split_once("==") {
        let v = ver.trim();
        let pinned = (!v.is_empty() && !v.eq_ignore_ascii_case("latest"))
            .then(|| v.to_string());
        return (name.trim().to_string(), pinned);
    }
    if let Some((name, ver)) = trimmed.split_once('@') {
        let v = ver.trim();
        if !v.contains("://") {
            let pinned = (!v.is_empty() && !v.eq_ignore_ascii_case("latest"))
                .then(|| v.to_string());
            return (name.trim().to_string(), pinned);
        }
    }
    (trimmed.to_string(), None)
}

pub(crate) fn extract_docker_image_arg(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a.starts_with('-') {
            if matches!(
                a,
                "-e" | "--env"
                    | "-v"
                    | "--volume"
                    | "-p"
                    | "--publish"
                    | "--name"
                    | "--network"
                    | "-w"
                    | "--workdir"
                    | "-u"
                    | "--user"
                    | "--mount"
                    | "--env-file"
            ) {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        return Some(a.to_string());
    }
    None
}

pub(crate) fn split_docker_image_tag(spec: &str) -> (String, Option<String>) {
    let trimmed = spec.trim();
    // 忽略 registry 端口中的冒号（只看最后一个 '/' 之后的 ':'）
    let after_slash = trimmed.rfind('/').map(|i| i + 1).unwrap_or(0);
    if let Some(rel_colon) = trimmed[after_slash..].rfind(':') {
        let idx = after_slash + rel_colon;
        let img = trimmed[..idx].to_string();
        let tag = trimmed[idx + 1..].trim();
        let pinned = (!tag.is_empty() && !tag.eq_ignore_ascii_case("latest"))
            .then(|| tag.to_string());
        (img, pinned)
    } else {
        (trimmed.to_string(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn make_stdio_mcp(command: &str, args: &[&str]) -> McpServerEntry {
        McpServerEntry {
            name: "demo".into(),
            agent_id: "claude-code".into(),
            scope: Scope::Global,
            transport: McpTransport::Stdio {
                command: command.into(),
                args: args.iter().map(|s| (*s).to_string()).collect(),
                env: BTreeMap::new(),
                cwd: None,
            },
            enabled: true,
            disabled_via_stash: false,
            managed: false,
            extra_fields: BTreeMap::new(),
            config_path: PathBuf::from("mcp.json"),
        }
    }

    #[test]
    fn infers_npm_pypi_and_docker_mcp_packages_accurately() {
        let m1 = make_stdio_mcp("npx", &["-y", "@modelcontextprotocol/server-github@1.2.3"]);
        assert_eq!(
            infer_mcp_source(&m1),
            Some((
                McpSourceKind::NpmPackage {
                    package_name: "@modelcontextprotocol/server-github".into()
                },
                Some("1.2.3".into())
            ))
        );

        let m2 = make_stdio_mcp("npx", &["-y", "@modelcontextprotocol/server-memory"]);
        assert_eq!(
            infer_mcp_source(&m2),
            Some((
                McpSourceKind::NpmPackage {
                    package_name: "@modelcontextprotocol/server-memory".into()
                },
                None
            ))
        );

        let m3 = make_stdio_mcp("uvx", &["mcp-server-fetch==0.6.1"]);
        assert_eq!(
            infer_mcp_source(&m3),
            Some((
                McpSourceKind::PypiPackage {
                    package_name: "mcp-server-fetch".into()
                },
                Some("0.6.1".into())
            ))
        );

        let m4 = make_stdio_mcp(
            "docker",
            &["run", "-i", "--rm", "-e", "TOKEN=1", "ghcr.io/org/mcp:2.0.0"],
        );
        assert_eq!(
            infer_mcp_source(&m4),
            Some((
                McpSourceKind::DockerImage {
                    image: "ghcr.io/org/mcp".into()
                },
                Some("2.0.0".into())
            ))
        );
    }

    #[test]
    fn provenance_roundtrip_and_cross_agent_inheritance() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));
        let rec = bind_skill_git_source(
            &paths,
            &Scope::Global,
            "claude-code",
            "pdf",
            "https://github.com/anthropics/skills/tree/main/skills/pdf",
            None,
            None,
            Some("anthropics/skills/pdf".into()),
            Some("abc123".into()),
            "hash-v1",
        )
        .unwrap();
        assert_eq!(rec.subpath.as_deref(), Some("skills/pdf"));

        inherit_skill_source(
            &paths,
            &Scope::Global,
            "claude-code",
            "pdf",
            &Scope::Global,
            "codex",
            "pdf",
            "hash-v1",
        )
        .unwrap();

        let loaded = load_sources(&paths).unwrap();
        let codex_key = skill_source_key(&Scope::Global, "codex", "pdf");
        let inherited = loaded.skills.get(&codex_key).unwrap();
        assert_eq!(inherited.git_url, "https://github.com/anthropics/skills.git");
        assert_eq!(inherited.subpath.as_deref(), Some("skills/pdf"));
        assert_eq!(inherited.installed_commit.as_deref(), Some("abc123"));
    }

    #[test]
    fn fast_git_detector_reads_loose_and_packed_refs_without_spawning_git() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("my-skill");
        let git_dir = repo.join(".git");
        std::fs::create_dir_all(git_dir.join("refs/heads")).unwrap();
        std::fs::write(
            git_dir.join("config"),
            "[core]\n\trepositoryformatversion = 0\n[remote \"origin\"]\n\turl = https://github.com/demo/repo.git\n",
        )
        .unwrap();
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(
            git_dir.join("refs/heads/main"),
            "0123456789abcdef0123456789abcdef01234567\n",
        )
        .unwrap();

        let (remote, branch, sha) = detect_local_git_fast(&git_dir).unwrap();
        assert_eq!(remote, "https://github.com/demo/repo.git");
        assert_eq!(branch.as_deref(), Some("main"));
        assert_eq!(
            sha.as_deref(),
            Some("0123456789abcdef0123456789abcdef01234567")
        );

        std::fs::remove_file(git_dir.join("refs/heads/main")).unwrap();
        std::fs::write(
            git_dir.join("packed-refs"),
            "# pack-refs\nfedcba9876543210fedcba9876543210fedcba98 refs/heads/main\n",
        )
        .unwrap();
        let (_, _, sha2) = detect_local_git_fast(&git_dir).unwrap();
        assert_eq!(
            sha2.as_deref(),
            Some("fedcba9876543210fedcba9876543210fedcba98")
        );
    }
}
