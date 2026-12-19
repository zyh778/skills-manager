use crate::error::{CoreError, Result};
use crate::mcp::parse_mcp_snippet;
use crate::model::{
    AppSettings, CustomStoreSource, McpRuntimeKind, McpTransport, StoreMcpFieldSpec,
    StoreMcpInstallOption, StoreMcpItem,
};
use crate::registry::http::{
    build_http_client, read_cache, read_cache_stale, url_encode_component, write_cache,
};
use crate::store::AppPaths;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::fs;

const MCP_REGISTRY_BASE: &str = "https://registry.modelcontextprotocol.io/v0.1";
const MCP_SEARCH_CACHE_TTL_SECS: i64 = 1800; // 30 分钟
const MCP_CUSTOM_CACHE_TTL_SECS: i64 = 1800;
const MCP_DOWNLOADS_CACHE_TTL_SECS: i64 = 21600; // 6 小时

/// MCP 商店聚合查询结果
#[derive(Debug, Clone, Default)]
pub struct McpStoreResponse {
    pub items: Vec<StoreMcpItem>,
    pub next_cursor: Option<String>,
    pub warnings: Vec<String>,
    pub from_cache: bool,
}

/// 内置高频精选 MCP 目录（免搜索可一键挑选，且网络异常时可兜底）
pub fn curated_mcps() -> Vec<StoreMcpItem> {
    vec![
        StoreMcpItem {
            id: "curated/filesystem".into(),
            suggested_name: "filesystem".into(),
            title: "Filesystem MCP Server".into(),
            description: "Secure local filesystem access with configurable allowed directories.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: Some("https://modelcontextprotocol.io".into()),
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["official".into(), "files".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "npm".into(),
                label: "npm (npx)".into(),
                runtime: McpRuntimeKind::Npm,
                required_binary: Some("npx".into()),
                package_identifier: Some("@modelcontextprotocol/server-filesystem".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec!["-y".into(), "@modelcontextprotocol/server-filesystem".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![],
                headers: vec![],
                arguments: vec![StoreMcpFieldSpec {
                    name: "ALLOWED_DIR".into(),
                    description: "允许 MCP 访问的根目录路径（例如 G:\\projects 或 /home/user/workspace）".into(),
                    required: true,
                    secret: false,
                    default_value: None,
                    arg_flag: None,
                }],
            }],
        },
        StoreMcpItem {
            id: "curated/github".into(),
            suggested_name: "github".into(),
            title: "GitHub MCP Server".into(),
            description: "Repository management, file ops, issues, pull requests and code search via GitHub API.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: Some("https://github.com".into()),
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["official".into(), "git".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "npm".into(),
                label: "npm (npx)".into(),
                runtime: McpRuntimeKind::Npm,
                required_binary: Some("npx".into()),
                package_identifier: Some("@modelcontextprotocol/server-github".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec!["-y".into(), "@modelcontextprotocol/server-github".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![StoreMcpFieldSpec {
                    name: "GITHUB_PERSONAL_ACCESS_TOKEN".into(),
                    description: "GitHub Personal Access Token (PAT)".into(),
                    required: true,
                    secret: true,
                    default_value: None,
                    arg_flag: None,
                }],
                headers: vec![],
                arguments: vec![],
            }],
        },
        StoreMcpItem {
            id: "curated/context7".into(),
            suggested_name: "context7".into(),
            title: "Context7 Docs MCP".into(),
            description: "Fetch up-to-date, version-specific library documentation and code examples directly into context.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/upstash/context7".into()),
            website_url: Some("https://context7.com".into()),
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["docs".into(), "remote".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![
                StoreMcpInstallOption {
                    id: "remote-http".into(),
                    label: "Remote HTTP (免安装)".into(),
                    runtime: McpRuntimeKind::RemoteHttp,
                    required_binary: None,
                    package_identifier: None,
                    package_version: None,
                    base_transport: McpTransport::Http {
                        url: "https://mcp.context7.com/mcp".into(),
                        headers: BTreeMap::new(),
                    },
                    env_vars: vec![],
                    headers: vec![StoreMcpFieldSpec {
                        name: "CONTEXT7_API_KEY".into(),
                        description: "可选 Context7 API Key（提升限流额度）".into(),
                        required: false,
                        secret: true,
                        default_value: None,
                        arg_flag: None,
                    }],
                    arguments: vec![],
                },
                StoreMcpInstallOption {
                    id: "npm".into(),
                    label: "npm (npx)".into(),
                    runtime: McpRuntimeKind::Npm,
                    required_binary: Some("npx".into()),
                    package_identifier: Some("@upstash/context7-mcp".into()),
                    package_version: None,
                    base_transport: McpTransport::Stdio {
                        command: "npx".into(),
                        args: vec!["-y".into(), "@upstash/context7-mcp".into()],
                        env: BTreeMap::new(),
                        cwd: None,
                    },
                    env_vars: vec![],
                    headers: vec![],
                    arguments: vec![],
                },
            ],
        },
        StoreMcpItem {
            id: "curated/playwright".into(),
            suggested_name: "playwright".into(),
            title: "Playwright Browser MCP".into(),
            description: "Browser automation, structured accessibility snapshots, clicks and end-to-end UI inspection.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/microsoft/playwright-mcp".into()),
            website_url: Some("https://playwright.dev".into()),
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["browser".into(), "testing".into(), "official".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "npm".into(),
                label: "npm (npx)".into(),
                runtime: McpRuntimeKind::Npm,
                required_binary: Some("npx".into()),
                package_identifier: Some("@playwright/mcp".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec!["-y".into(), "@playwright/mcp".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![],
                headers: vec![],
                arguments: vec![],
            }],
        },
        StoreMcpItem {
            id: "curated/memory".into(),
            suggested_name: "memory".into(),
            title: "Knowledge Graph Memory".into(),
            description: "Persistent entity/relation knowledge graph memory across coding sessions.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: None,
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["official".into(), "memory".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "npm".into(),
                label: "npm (npx)".into(),
                runtime: McpRuntimeKind::Npm,
                required_binary: Some("npx".into()),
                package_identifier: Some("@modelcontextprotocol/server-memory".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec!["-y".into(), "@modelcontextprotocol/server-memory".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![StoreMcpFieldSpec {
                    name: "MEMORY_FILE_PATH".into(),
                    description: "可选：自定义记忆 JSONL 存储文件路径".into(),
                    required: false,
                    secret: false,
                    default_value: None,
                    arg_flag: None,
                }],
                headers: vec![],
                arguments: vec![],
            }],
        },
        StoreMcpItem {
            id: "curated/sequential-thinking".into(),
            suggested_name: "sequential-thinking".into(),
            title: "Sequential Thinking".into(),
            description: "Dynamic and reflective problem-solving through structured thought sequences.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: None,
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["official".into(), "reasoning".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "npm".into(),
                label: "npm (npx)".into(),
                runtime: McpRuntimeKind::Npm,
                required_binary: Some("npx".into()),
                package_identifier: Some("@modelcontextprotocol/server-sequential-thinking".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec![
                        "-y".into(),
                        "@modelcontextprotocol/server-sequential-thinking".into(),
                    ],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![],
                headers: vec![],
                arguments: vec![],
            }],
        },
        StoreMcpItem {
            id: "curated/fetch".into(),
            suggested_name: "fetch".into(),
            title: "Web Fetch MCP (PyPI)".into(),
            description: "Fetch web pages and convert HTML content into clean Markdown for LLM consumption.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: None,
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["official".into(), "web".into(), "python".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "pypi".into(),
                label: "PyPI (uvx)".into(),
                runtime: McpRuntimeKind::Pypi,
                required_binary: Some("uvx".into()),
                package_identifier: Some("mcp-server-fetch".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "uvx".into(),
                    args: vec!["mcp-server-fetch".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![],
                headers: vec![],
                arguments: vec![],
            }],
        },
        StoreMcpItem {
            id: "curated/git".into(),
            suggested_name: "git".into(),
            title: "Git Repository MCP".into(),
            description: "Read, search, diff and inspect local Git repositories safely.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: None,
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["official".into(), "git".into(), "python".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "pypi".into(),
                label: "PyPI (uvx)".into(),
                runtime: McpRuntimeKind::Pypi,
                required_binary: Some("uvx".into()),
                package_identifier: Some("mcp-server-git".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "uvx".into(),
                    args: vec!["mcp-server-git".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![],
                headers: vec![],
                arguments: vec![StoreMcpFieldSpec {
                    name: "repository".into(),
                    description: "可选：默认 Git 仓库路径".into(),
                    required: false,
                    secret: false,
                    default_value: None,
                    arg_flag: Some("--repository".into()),
                }],
            }],
        },
        StoreMcpItem {
            id: "curated/postgres".into(),
            suggested_name: "postgres".into(),
            title: "PostgreSQL MCP Server".into(),
            description: "Read-only schema inspection and SQL query execution against PostgreSQL databases.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: None,
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["official".into(), "database".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "npm".into(),
                label: "npm (npx)".into(),
                runtime: McpRuntimeKind::Npm,
                required_binary: Some("npx".into()),
                package_identifier: Some("@modelcontextprotocol/server-postgres".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec!["-y".into(), "@modelcontextprotocol/server-postgres".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![],
                headers: vec![],
                arguments: vec![StoreMcpFieldSpec {
                    name: "POSTGRES_URL".into(),
                    description: "PostgreSQL 连接串（如 postgresql://localhost/mydb）".into(),
                    required: true,
                    secret: true,
                    default_value: None,
                    arg_flag: None,
                }],
            }],
        },
        StoreMcpItem {
            id: "curated/brave-search".into(),
            suggested_name: "brave-search".into(),
            title: "Brave Web Search MCP".into(),
            description: "Real-time web and local search powered by the Brave Search API.".into(),
            version: "latest".into(),
            repository_url: Some("https://github.com/modelcontextprotocol/servers".into()),
            website_url: Some("https://brave.com/search/api/".into()),
            source_id: "curated".into(),
            source_label: "精选推荐".into(),
            tags: vec!["search".into(), "web".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "npm".into(),
                label: "npm (npx)".into(),
                runtime: McpRuntimeKind::Npm,
                required_binary: Some("npx".into()),
                package_identifier: Some("@modelcontextprotocol/server-brave-search".into()),
                package_version: None,
                base_transport: McpTransport::Stdio {
                    command: "npx".into(),
                    args: vec!["-y".into(), "@modelcontextprotocol/server-brave-search".into()],
                    env: BTreeMap::new(),
                    cwd: None,
                },
                env_vars: vec![StoreMcpFieldSpec {
                    name: "BRAVE_API_KEY".into(),
                    description: "Brave Search API Key".into(),
                    required: true,
                    secret: true,
                    default_value: None,
                    arg_flag: None,
                }],
                headers: vec![],
                arguments: vec![],
            }],
        },
    ]
}

// === 官方 MCP Registry v0.1 反序列化结构 ===

#[derive(Debug, Deserialize)]
struct OfficialRegistryListResp {
    #[serde(default)]
    servers: Vec<OfficialServerEnvelope>,
    #[serde(default)]
    metadata: Option<OfficialListMetadata>,
}

#[derive(Debug, Deserialize)]
struct OfficialListMetadata {
    #[serde(rename = "nextCursor")]
    next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OfficialServerEnvelope {
    server: OfficialServerObj,
}

#[derive(Debug, Deserialize)]
struct OfficialServerObj {
    name: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    version: String,
    #[serde(rename = "websiteUrl", default)]
    website_url: Option<String>,
    #[serde(default)]
    repository: Option<OfficialRepoObj>,
    #[serde(default)]
    packages: Vec<OfficialPackageObj>,
    #[serde(default)]
    remotes: Vec<OfficialRemoteObj>,
}

#[derive(Debug, Deserialize)]
struct OfficialRepoObj {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OfficialPackageObj {
    #[serde(rename = "registryType", default)]
    registry_type: String,
    #[serde(default)]
    identifier: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(rename = "runtimeHint", default)]
    runtime_hint: Option<String>,
    #[serde(default)]
    transport: Option<OfficialTransportObj>,
    #[serde(rename = "runtimeArguments", default)]
    runtime_arguments: Vec<OfficialArgumentObj>,
    #[serde(rename = "packageArguments", default)]
    package_arguments: Vec<OfficialArgumentObj>,
    #[serde(rename = "environmentVariables", default)]
    environment_variables: Vec<OfficialFieldObj>,
}

#[derive(Debug, Deserialize)]
struct OfficialTransportObj {
    #[serde(rename = "type", default)]
    transport_type: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    headers: Vec<OfficialFieldObj>,
}

#[derive(Debug, Deserialize)]
struct OfficialRemoteObj {
    #[serde(rename = "type", default)]
    remote_type: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    headers: Vec<OfficialFieldObj>,
}

#[derive(Debug, Clone, Deserialize)]
struct OfficialFieldObj {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(rename = "isRequired", default)]
    is_required: bool,
    #[serde(rename = "isSecret", default)]
    is_secret: bool,
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    value: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OfficialArgumentObj {
    #[serde(rename = "type", default)]
    arg_type: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    default: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(rename = "isRequired", default)]
    is_required: bool,
    #[serde(rename = "isSecret", default)]
    is_secret: bool,
}

fn suggest_mcp_short_name(registry_name: &str) -> String {
    let tail = registry_name
        .rsplit('/')
        .next()
        .unwrap_or(registry_name)
        .trim();
    let stripped = tail
        .strip_prefix("mcp-server-")
        .or_else(|| tail.strip_prefix("server-"))
        .unwrap_or(tail);
    let cleaned: String = stripped
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let compact = cleaned.trim_matches('-').to_string();
    if compact.is_empty() {
        "mcp-server".to_string()
    } else {
        compact
    }
}

fn map_official_field(f: OfficialFieldObj) -> StoreMcpFieldSpec {
    StoreMcpFieldSpec {
        name: f.name,
        description: f.description.unwrap_or_default(),
        required: f.is_required,
        secret: f.is_secret,
        default_value: f.default.or(f.value),
        arg_flag: None,
    }
}

fn convert_official_server(
    srv: OfficialServerObj,
    source_id: &str,
    source_label: &str,
    mark_official: bool,
) -> StoreMcpItem {
    let mut options: Vec<StoreMcpInstallOption> = Vec::new();
    let mut tags: Vec<String> = Vec::new();

    // 1. Remote endpoints（无需本机依赖，优先列出）
    for (idx, remote) in srv.remotes.into_iter().enumerate() {
        if remote.url.trim().is_empty() {
            continue;
        }
        let is_sse = remote.remote_type.eq_ignore_ascii_case("sse");
        let (runtime, label, base_transport) = if is_sse {
            (
                McpRuntimeKind::RemoteSse,
                "Remote SSE".to_string(),
                McpTransport::Sse {
                    url: remote.url.clone(),
                    headers: BTreeMap::new(),
                },
            )
        } else {
            (
                McpRuntimeKind::RemoteHttp,
                "Remote HTTP".to_string(),
                McpTransport::Http {
                    url: remote.url.clone(),
                    headers: BTreeMap::new(),
                },
            )
        };
        if !tags.iter().any(|t| t == "remote") {
            tags.push("remote".to_string());
        }
        options.push(StoreMcpInstallOption {
            id: format!("remote-{idx}"),
            label,
            runtime,
            required_binary: None,
            package_identifier: None,
            package_version: (!srv.version.is_empty()).then(|| srv.version.clone()),
            base_transport,
            env_vars: vec![],
            headers: remote.headers.into_iter().map(map_official_field).collect(),
            arguments: vec![],
        });
    }

    // 2. Packages (npm / pypi / oci / cargo / nuget)
    for (idx, pkg) in srv.packages.into_iter().enumerate() {
        if pkg.identifier.trim().is_empty() {
            continue;
        }
        let reg_lower = pkg.registry_type.to_ascii_lowercase();
        let pkg_ver = pkg
            .version
            .clone()
            .filter(|v| !v.trim().is_empty() && v != "latest");

        // 若包声明为 http/sse transport 且有固定 url，则作为远端项处理
        if let Some(t) = &pkg.transport {
            if (t.transport_type.eq_ignore_ascii_case("streamable-http")
                || t.transport_type.eq_ignore_ascii_case("sse"))
                && t.url.as_deref().is_some_and(|u| !u.trim().is_empty())
            {
                let url = t.url.clone().unwrap_or_default();
                let is_sse = t.transport_type.eq_ignore_ascii_case("sse");
                options.push(StoreMcpInstallOption {
                    id: format!("pkg-remote-{idx}"),
                    label: if is_sse {
                        "Package SSE".into()
                    } else {
                        "Package HTTP".into()
                    },
                    runtime: if is_sse {
                        McpRuntimeKind::RemoteSse
                    } else {
                        McpRuntimeKind::RemoteHttp
                    },
                    required_binary: None,
                    package_identifier: Some(pkg.identifier.clone()),
                    package_version: pkg_ver,
                    base_transport: if is_sse {
                        McpTransport::Sse {
                            url,
                            headers: BTreeMap::new(),
                        }
                    } else {
                        McpTransport::Http {
                            url,
                            headers: BTreeMap::new(),
                        }
                    },
                    env_vars: pkg
                        .environment_variables
                        .into_iter()
                        .map(map_official_field)
                        .collect(),
                    headers: t.headers.iter().cloned().map(map_official_field).collect(),
                    arguments: vec![],
                });
                continue;
            }
        }

        let (runtime, command, mut base_args, tag) = match reg_lower.as_str() {
            "npm" => {
                let cmd = pkg
                    .runtime_hint
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "npx".to_string());
                let pkg_spec = match &pkg_ver {
                    Some(v) => format!("{}@{v}", pkg.identifier),
                    None => pkg.identifier.clone(),
                };
                let mut args = vec!["-y".to_string()];
                for ra in &pkg.runtime_arguments {
                    if let Some(v) = ra.value.as_deref().filter(|s| !s.is_empty() && *s != "-y") {
                        args.push(v.to_string());
                    }
                }
                args.push(pkg_spec);
                (McpRuntimeKind::Npm, cmd, args, "npm")
            }
            "pypi" => {
                let cmd = pkg
                    .runtime_hint
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "uvx".to_string());
                let pkg_spec = match &pkg_ver {
                    Some(v) => format!("{}=={v}", pkg.identifier),
                    None => pkg.identifier.clone(),
                };
                (McpRuntimeKind::Pypi, cmd, vec![pkg_spec], "pypi")
            }
            "oci" | "docker" => {
                let cmd = pkg
                    .runtime_hint
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "docker".to_string());
                let image_spec = if pkg.identifier.contains(':') {
                    pkg.identifier.clone()
                } else if let Some(v) = &pkg_ver {
                    format!("{}:{v}", pkg.identifier)
                } else {
                    pkg.identifier.clone()
                };
                (
                    McpRuntimeKind::Oci,
                    cmd,
                    vec![
                        "run".to_string(),
                        "-i".to_string(),
                        "--rm".to_string(),
                        image_spec,
                    ],
                    "docker",
                )
            }
            "nuget" => {
                let cmd = pkg
                    .runtime_hint
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "dnx".to_string());
                let pkg_spec = match &pkg_ver {
                    Some(v) => format!("{}@{v}", pkg.identifier),
                    None => pkg.identifier.clone(),
                };
                (McpRuntimeKind::Nuget, cmd, vec![pkg_spec, "--yes".into()], "nuget")
            }
            "cargo" => {
                let cmd = pkg
                    .runtime_hint
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| pkg.identifier.clone());
                (McpRuntimeKind::Cargo, cmd, vec![], "cargo")
            }
            _ => {
                let cmd = pkg
                    .runtime_hint
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| pkg.identifier.clone());
                (McpRuntimeKind::CustomStdio, cmd, vec![], "stdio")
            }
        };

        if !tags.iter().any(|t| t == tag) {
            tags.push(tag.to_string());
        }

        let mut arg_specs = Vec::new();
        for pa in pkg.package_arguments {
            // 固定常量参数直接附加到 base_args，可配置参数暴露给安装表单
            let is_constant = pa.value.is_some()
                && !pa.is_required
                && pa.name.is_none()
                && pa.description.is_none();
            if is_constant {
                if let Some(val) = pa.value {
                    base_args.push(val);
                }
                continue;
            }
            let arg_flag = if pa.arg_type.eq_ignore_ascii_case("named") {
                pa.name.clone()
            } else {
                None
            };
            let display_name = pa
                .name
                .clone()
                .unwrap_or_else(|| "ARG".to_string());
            arg_specs.push(StoreMcpFieldSpec {
                name: display_name,
                description: pa.description.unwrap_or_default(),
                required: pa.is_required,
                secret: pa.is_secret,
                default_value: pa.default.or(pa.value),
                arg_flag,
            });
        }

        let label = match &pkg_ver {
            Some(v) => format!("{} · v{v}", runtime.label()),
            None => runtime.label().to_string(),
        };

        options.push(StoreMcpInstallOption {
            id: format!("pkg-{idx}-{reg_lower}"),
            label,
            runtime,
            required_binary: Some(command.clone()),
            package_identifier: Some(pkg.identifier),
            package_version: pkg_ver,
            base_transport: McpTransport::Stdio {
                command,
                args: base_args,
                env: BTreeMap::new(),
                cwd: None,
            },
            env_vars: pkg
                .environment_variables
                .into_iter()
                .map(map_official_field)
                .collect(),
            headers: vec![],
            arguments: arg_specs,
        });
    }

    let suggested_name = suggest_mcp_short_name(&srv.name);
    let title = srv
        .title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| srv.name.clone());

    StoreMcpItem {
        id: srv.name.clone(),
        suggested_name,
        title,
        description: srv.description,
        version: srv.version,
        repository_url: srv.repository.and_then(|r| r.url),
        website_url: srv.website_url,
        source_id: source_id.to_string(),
        source_label: source_label.to_string(),
        tags,
        install_options: options,
        official_registry_name: mark_official.then_some(srv.name),
        downloads: None,
    }
}

/// 查询官方 MCP Registry v0.1 列表/搜索接口
async fn fetch_official_mcp_registry(
    paths: &AppPaths,
    settings: &AppSettings,
    query: &str,
    cursor: Option<&str>,
    limit: usize,
    force_refresh: bool,
) -> Result<(Vec<StoreMcpItem>, Option<String>, bool)> {
    let q = query.trim();
    // 官方 MCP Registry 对 <3 字符的 search 会返回 422，短词改用普通拉取 + 本地过滤
    let use_remote_search = q.chars().count() >= 3;
    let cache_key = format!(
        "v0.1:{}:{}:{limit}",
        if use_remote_search {
            q.to_ascii_lowercase()
        } else {
            String::new()
        },
        cursor.unwrap_or("")
    );

    if !force_refresh {
        if let Some((cached_items, next_c)) = read_cache::<(Vec<StoreMcpItem>, Option<String>)>(
            paths,
            "mcp_registry",
            &cache_key,
            MCP_SEARCH_CACHE_TTL_SECS,
        ) {
            return Ok((filter_mcp_items(cached_items, q, use_remote_search), next_c, true));
        }
    }

    let client = build_http_client(settings, 18)?;
    let mut url = format!("{MCP_REGISTRY_BASE}/servers?version=latest&limit={limit}");
    if use_remote_search {
        url.push_str("&search=");
        url.push_str(&url_encode_component(q));
    }
    if let Some(c) = cursor.filter(|s| !s.is_empty()) {
        url.push_str("&cursor=");
        url.push_str(&url_encode_component(c));
    }

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            if let Some((stale_items, next_c)) =
                read_cache_stale::<(Vec<StoreMcpItem>, Option<String>)>(
                    paths,
                    "mcp_registry",
                    &cache_key,
                )
            {
                return Ok((
                    filter_mcp_items(stale_items, q, use_remote_search),
                    next_c,
                    true,
                ));
            }
            return Err(CoreError::CommandFailed(format!(
                "MCP Registry HTTP {}",
                r.status()
            )));
        }
        Err(e) => {
            if let Some((stale_items, next_c)) =
                read_cache_stale::<(Vec<StoreMcpItem>, Option<String>)>(
                    paths,
                    "mcp_registry",
                    &cache_key,
                )
            {
                return Ok((
                    filter_mcp_items(stale_items, q, use_remote_search),
                    next_c,
                    true,
                ));
            }
            return Err(CoreError::Http(e));
        }
    };

    let parsed: OfficialRegistryListResp = resp.json().await?;
    let next_cursor = parsed.metadata.and_then(|m| m.next_cursor);
    let items: Vec<StoreMcpItem> = parsed
        .servers
        .into_iter()
        .map(|env| convert_official_server(env.server, "official", "Official Registry", true))
        .filter(|item| !item.install_options.is_empty())
        .collect();

    write_cache(
        paths,
        "mcp_registry",
        &cache_key,
        &(items.clone(), next_cursor.clone()),
    );
    Ok((
        filter_mcp_items(items, q, use_remote_search),
        next_cursor,
        false,
    ))
}

fn filter_mcp_items(
    items: Vec<StoreMcpItem>,
    query: &str,
    already_remote_filtered: bool,
) -> Vec<StoreMcpItem> {
    if query.is_empty() || already_remote_filtered {
        return items;
    }
    let ql = query.to_ascii_lowercase();
    items
        .into_iter()
        .filter(|it| {
            it.title.to_ascii_lowercase().contains(&ql)
                || it.id.to_ascii_lowercase().contains(&ql)
                || it.suggested_name.to_ascii_lowercase().contains(&ql)
                || it.description.to_ascii_lowercase().contains(&ql)
        })
        .collect()
}

/// 查询官方 MCP Registry 指定服务的最新版本详情（供 MCP 更新检查复用）
pub async fn fetch_official_mcp_latest(
    client: &reqwest::Client,
    registry_name: &str,
) -> Result<Option<StoreMcpItem>> {
    let url = format!(
        "{MCP_REGISTRY_BASE}/servers/{}/versions/latest",
        url_encode_component(registry_name)
    );
    let resp = client.get(&url).send().await?;
    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(CoreError::CommandFailed(format!(
            "MCP Registry HTTP {} ({registry_name})",
            resp.status()
        )));
    }
    let env: OfficialServerEnvelope = resp.json().await?;
    Ok(Some(convert_official_server(
        env.server,
        "official",
        "Official Registry",
        true,
    )))
}

async fn fetch_custom_mcp_source(
    paths: &AppPaths,
    settings: &AppSettings,
    source: &CustomStoreSource,
    force_refresh: bool,
) -> Result<Vec<StoreMcpItem>> {
    let cache_key = format!("custom_mcp:{}:{}", source.id, source.location);
    if !force_refresh {
        if let Some(cached) = read_cache::<Vec<StoreMcpItem>>(
            paths,
            "custom_mcp",
            &cache_key,
            MCP_CUSTOM_CACHE_TTL_SECS,
        ) {
            return Ok(cached);
        }
    }

    let raw = if source.location.starts_with("http://") || source.location.starts_with("https://") {
        let client = build_http_client(settings, 20)?;
        let resp = client.get(&source.location).send().await?;
        if !resp.status().is_success() {
            return Err(CoreError::CommandFailed(format!(
                "自定义 MCP 源 '{}' HTTP {}",
                source.name,
                resp.status()
            )));
        }
        resp.text().await?
    } else {
        fs::read_to_string(&source.location).map_err(|e| CoreError::io(&source.location, e))?
    };

    let source_id = format!("custom:{}", source.id);
    let items = parse_custom_mcp_feed_text(&raw, &source_id, &source.name)?;
    write_cache(paths, "custom_mcp", &cache_key, &items);
    Ok(items)
}

/// 兼容三种自定义 MCP JSON 格式：
/// 1. 官方 MCP Registry `{ "servers": [{ "server": ... }] }`
/// 2. 直接序列化 `StoreMcpItem` 数组或 `{ "mcps": [...] }`
/// 3. 标准 Agent `mcpServers` / `servers` 配置文件片段
pub fn parse_custom_mcp_feed_text(
    raw: &str,
    source_id: &str,
    source_label: &str,
) -> Result<Vec<StoreMcpItem>> {
    // 1. 尝试官方 Registry 响应格式
    if let Ok(official) = serde_json::from_str::<OfficialRegistryListResp>(raw) {
        if !official.servers.is_empty() {
            return Ok(official
                .servers
                .into_iter()
                .map(|e| convert_official_server(e.server, source_id, source_label, false))
                .collect());
        }
    }

    // 2. 尝试 StoreMcpItem 列表或 { mcps: [...] }
    if let Ok(mut list) = serde_json::from_str::<Vec<StoreMcpItem>>(raw) {
        for item in &mut list {
            item.source_id = source_id.to_string();
            item.source_label = source_label.to_string();
        }
        return Ok(list);
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(arr) = val.get("mcps").and_then(|v| v.as_array()) {
            let mut out = Vec::new();
            for entry in arr {
                if let Ok(mut item) = serde_json::from_value::<StoreMcpItem>(entry.clone()) {
                    item.source_id = source_id.to_string();
                    item.source_label = source_label.to_string();
                    out.push(item);
                }
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }
    }

    // 3. 回退：兼容直接粘贴的 mcpServers / servers JSON 片段
    let parsed = parse_mcp_snippet(raw, None)?;
    let mut out = Vec::new();
    for (name, transport, _) in parsed {
        let (runtime, binary, env_vars, headers) = match &transport {
            McpTransport::Stdio { command, env, .. } => {
                let rt = match command.to_ascii_lowercase().as_str() {
                    "npx" | "npm" => McpRuntimeKind::Npm,
                    "uvx" | "uv" | "python" | "python3" => McpRuntimeKind::Pypi,
                    "docker" => McpRuntimeKind::Oci,
                    _ => McpRuntimeKind::CustomStdio,
                };
                let envs = env
                    .iter()
                    .map(|(k, v)| StoreMcpFieldSpec {
                        name: k.clone(),
                        description: String::new(),
                        required: false,
                        secret: crate::mcp::is_sensitive_key(k),
                        default_value: (!v.is_empty()).then(|| v.clone()),
                        arg_flag: None,
                    })
                    .collect();
                (rt, Some(command.clone()), envs, vec![])
            }
            McpTransport::Http { headers, .. } => {
                let hdrs = headers
                    .iter()
                    .map(|(k, v)| StoreMcpFieldSpec {
                        name: k.clone(),
                        description: String::new(),
                        required: false,
                        secret: crate::mcp::is_sensitive_key(k),
                        default_value: (!v.is_empty()).then(|| v.clone()),
                        arg_flag: None,
                    })
                    .collect();
                (McpRuntimeKind::RemoteHttp, None, vec![], hdrs)
            }
            McpTransport::Sse { headers, .. } => {
                let hdrs = headers
                    .iter()
                    .map(|(k, v)| StoreMcpFieldSpec {
                        name: k.clone(),
                        description: String::new(),
                        required: false,
                        secret: crate::mcp::is_sensitive_key(k),
                        default_value: (!v.is_empty()).then(|| v.clone()),
                        arg_flag: None,
                    })
                    .collect();
                (McpRuntimeKind::RemoteSse, None, vec![], hdrs)
            }
        };

        let summary = transport.summary();
        out.push(StoreMcpItem {
            id: format!("{source_id}/{name}"),
            suggested_name: name.clone(),
            title: name,
            description: summary,
            version: "custom".into(),
            repository_url: None,
            website_url: None,
            source_id: source_id.to_string(),
            source_label: source_label.to_string(),
            tags: vec!["custom".into()],
            official_registry_name: None,
            downloads: None,
            install_options: vec![StoreMcpInstallOption {
                id: "default".into(),
                label: runtime.label().to_string(),
                runtime,
                required_binary: binary,
                package_identifier: None,
                package_version: None,
                base_transport: transport,
                env_vars,
                headers,
                arguments: vec![],
            }],
        });
    }
    Ok(out)
}

/// 聚合查询 MCP 商店（官方 Registry + 内置精选 + 已启用的自定义源）
pub async fn query_mcp_store(
    paths: &AppPaths,
    settings: &AppSettings,
    query: &str,
    source_filter: Option<&str>,
    cursor: Option<&str>,
    force_refresh: bool,
) -> McpStoreResponse {
    let q = query.trim();
    let q_lower = q.to_ascii_lowercase();
    let mut response = McpStoreResponse::default();
    let mut merged: HashMap<String, StoreMcpItem> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    let include_curated =
        cursor.is_none() && (source_filter.is_none() || source_filter == Some("curated"));
    let include_official = source_filter.is_none() || source_filter == Some("official");

    if include_curated {
        for item in curated_mcps() {
            if q_lower.is_empty()
                || item.title.to_ascii_lowercase().contains(&q_lower)
                || item.suggested_name.to_ascii_lowercase().contains(&q_lower)
                || item.description.to_ascii_lowercase().contains(&q_lower)
                || item
                    .tags
                    .iter()
                    .any(|t| t.to_ascii_lowercase().contains(&q_lower))
            {
                let key = item.id.to_ascii_lowercase();
                order.push(key.clone());
                merged.insert(key, item);
            }
        }
    }

    if include_official {
        match fetch_official_mcp_registry(paths, settings, q, cursor, 60, force_refresh).await {
            Ok((items, next_cursor, cached)) => {
                response.next_cursor = next_cursor;
                response.from_cache = response.from_cache || cached;
                for item in items {
                    let key = item.id.to_ascii_lowercase();
                    if let std::collections::hash_map::Entry::Vacant(e) = merged.entry(key) {
                        order.push(e.key().clone());
                        e.insert(item);
                    }
                }
            }
            Err(e) => {
                response.warnings.push(format!(
                    "官方 MCP Registry 暂时不可用（已展示本地精选/缓存）: {e}"
                ));
            }
        }
    }

    if cursor.is_none() {
        for src in settings.custom_mcp_sources.iter().filter(|s| s.enabled) {
            let sid = format!("custom:{}", src.id);
            if let Some(f) = source_filter {
                if f != sid {
                    continue;
                }
            }
            match fetch_custom_mcp_source(paths, settings, src, force_refresh).await {
                Ok(items) => {
                    for item in items {
                        if q_lower.is_empty()
                            || item.title.to_ascii_lowercase().contains(&q_lower)
                            || item.suggested_name.to_ascii_lowercase().contains(&q_lower)
                            || item.description.to_ascii_lowercase().contains(&q_lower)
                        {
                            let key = item.id.to_ascii_lowercase();
                            if let std::collections::hash_map::Entry::Vacant(e) = merged.entry(key)
                            {
                                order.push(e.key().clone());
                                e.insert(item);
                            }
                        }
                    }
                }
                Err(e) => {
                    response
                        .warnings
                        .push(format!("自定义 MCP 源 '{}' 加载失败: {e}", src.name));
                }
            }
        }
    }

    let mut items: Vec<StoreMcpItem> = order
        .into_iter()
        .filter_map(|k| merged.remove(&k))
        .collect();

    // 为具备 npm / PyPI 包标识的条目并发拉取（并缓存）近 30 天下载量，便于按下载量降序排序
    enrich_mcp_downloads(paths, settings, &mut items, force_refresh).await;
    sort_mcp_store_items(&mut items);

    response.items = items;
    response
}

/// 按下载量降序排序 MCP 商店条目（下载量相同时精选优先，再按标题字母序）
pub fn sort_mcp_store_items(items: &mut [StoreMcpItem]) {
    items.sort_by(|a, b| {
        let a_curated = a.source_id == "curated";
        let b_curated = b.source_id == "curated";
        b.downloads
            .unwrap_or(0)
            .cmp(&a.downloads.unwrap_or(0))
            .then_with(|| b_curated.cmp(&a_curated))
            .then_with(|| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()))
    });
}

#[derive(Debug, Deserialize)]
struct NpmDownloadsResp {
    downloads: u64,
}

#[derive(Debug, Deserialize)]
struct PypiStatsResp {
    data: PypiStatsData,
}

#[derive(Debug, Deserialize)]
struct PypiStatsData {
    last_month: u64,
}

fn extract_mcp_package_key(item: &StoreMcpItem) -> Option<(McpRuntimeKind, String)> {
    for opt in &item.install_options {
        if matches!(opt.runtime, McpRuntimeKind::Npm | McpRuntimeKind::Pypi) {
            if let Some(pkg) = opt
                .package_identifier
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some((opt.runtime, pkg.to_string()));
            }
        }
    }
    None
}

async fn enrich_mcp_downloads(
    paths: &AppPaths,
    settings: &AppSettings,
    items: &mut [StoreMcpItem],
    force_refresh: bool,
) {
    let mut to_fetch: Vec<(McpRuntimeKind, String, String)> = Vec::new();
    let mut resolved: HashMap<String, u64> = HashMap::new();
    let mut queued: std::collections::HashSet<String> = std::collections::HashSet::new();

    for item in items.iter() {
        if item.downloads.is_some() {
            continue;
        }
        let Some((rt, pkg)) = extract_mcp_package_key(item) else {
            continue;
        };
        let cache_key = match rt {
            McpRuntimeKind::Npm => format!("npm:{}", pkg.to_ascii_lowercase()),
            McpRuntimeKind::Pypi => format!("pypi:{}", pkg.to_ascii_lowercase()),
            _ => continue,
        };
        if resolved.contains_key(&cache_key) || queued.contains(&cache_key) {
            continue;
        }
        if !force_refresh {
            if let Some(cnt) =
                read_cache::<u64>(paths, "mcp_downloads", &cache_key, MCP_DOWNLOADS_CACHE_TTL_SECS)
            {
                resolved.insert(cache_key, cnt);
                continue;
            }
        }
        if to_fetch.len() < 48 {
            queued.insert(cache_key.clone());
            to_fetch.push((rt, pkg, cache_key));
        }
    }

    if !to_fetch.is_empty() {
        if let Ok(client) = build_http_client(settings, 4) {
            let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(10));
            let mut handles = Vec::with_capacity(to_fetch.len());
            for (rt, pkg, cache_key) in to_fetch {
                let cli = client.clone();
                let permit_sem = sem.clone();
                let paths_cl = paths.clone();
                handles.push(tokio::spawn(async move {
                    let Ok(_permit) = permit_sem.acquire_owned().await else {
                        return None;
                    };
                    let fetched = match rt {
                        McpRuntimeKind::Npm => {
                            let url = format!(
                                "https://api.npmjs.org/downloads/point/last-month/{}",
                                url_encode_component(&pkg)
                            );
                            match cli.get(&url).send().await {
                                Ok(r) if r.status().is_success() => r
                                    .json::<NpmDownloadsResp>()
                                    .await
                                    .ok()
                                    .map(|v| v.downloads),
                                _ => None,
                            }
                        }
                        McpRuntimeKind::Pypi => {
                            let url = format!(
                                "https://pypistats.org/api/packages/{}/recent",
                                url_encode_component(&pkg)
                            );
                            match cli.get(&url).send().await {
                                Ok(r) if r.status().is_success() => r
                                    .json::<PypiStatsResp>()
                                    .await
                                    .ok()
                                    .map(|v| v.data.last_month),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    if let Some(cnt) = fetched {
                        write_cache(&paths_cl, "mcp_downloads", &cache_key, &cnt);
                        Some((cache_key, cnt))
                    } else {
                        read_cache_stale::<u64>(&paths_cl, "mcp_downloads", &cache_key)
                            .map(|cnt| (cache_key, cnt))
                    }
                }));
            }
            for h in handles {
                if let Ok(Some((k, cnt))) = h.await {
                    resolved.insert(k, cnt);
                }
            }
        }
    }

    for item in items.iter_mut() {
        if item.downloads.is_some() {
            continue;
        }
        if let Some((rt, pkg)) = extract_mcp_package_key(item) {
            let cache_key = match rt {
                McpRuntimeKind::Npm => format!("npm:{}", pkg.to_ascii_lowercase()),
                McpRuntimeKind::Pypi => format!("pypi:{}", pkg.to_ascii_lowercase()),
                _ => continue,
            };
            if let Some(cnt) = resolved.get(&cache_key).copied() {
                item.downloads = Some(cnt);
            }
        }
    }
}

/// 将商店 MCP 安装选项与用户在向导表单中填写的 env/headers/args 合并为最终 McpTransport
pub fn materialize_mcp_transport(
    option: &StoreMcpInstallOption,
    env_values: &BTreeMap<String, String>,
    header_values: &BTreeMap<String, String>,
    arg_values: &BTreeMap<String, String>,
) -> McpTransport {
    match &option.base_transport {
        McpTransport::Stdio {
            command,
            args,
            env,
            cwd,
        } => {
            let mut final_args = args.clone();
            for spec in &option.arguments {
                let val = arg_values
                    .get(&spec.name)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| spec.default_value.clone().filter(|s| !s.trim().is_empty()));
                if let Some(v) = val {
                    if let Some(flag) = &spec.arg_flag {
                        final_args.push(flag.clone());
                    }
                    final_args.push(v);
                }
            }
            let mut final_env = env.clone();
            for spec in &option.env_vars {
                let val = env_values
                    .get(&spec.name)
                    .map(|s| s.trim().to_string())
                    .or_else(|| spec.default_value.clone());
                if let Some(v) = val {
                    if !v.is_empty() || spec.required {
                        final_env.insert(spec.name.clone(), v);
                    }
                }
            }
            // 同时合入用户可能额外添加的 env 键
            for (k, v) in env_values {
                if !final_env.contains_key(k) && !v.trim().is_empty() {
                    final_env.insert(k.clone(), v.trim().to_string());
                }
            }
            McpTransport::Stdio {
                command: command.clone(),
                args: final_args,
                env: final_env,
                cwd: cwd.clone(),
            }
        }
        McpTransport::Http { url, headers } => {
            let final_headers = merge_headers(headers, &option.headers, header_values);
            McpTransport::Http {
                url: url.clone(),
                headers: final_headers,
            }
        }
        McpTransport::Sse { url, headers } => {
            let final_headers = merge_headers(headers, &option.headers, header_values);
            McpTransport::Sse {
                url: url.clone(),
                headers: final_headers,
            }
        }
    }
}

fn merge_headers(
    base: &BTreeMap<String, String>,
    specs: &[StoreMcpFieldSpec],
    values: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut final_headers = base.clone();
    for spec in specs {
        let val = values
            .get(&spec.name)
            .map(|s| s.trim().to_string())
            .or_else(|| spec.default_value.clone());
        if let Some(v) = val {
            if !v.is_empty() || spec.required {
                final_headers.insert(spec.name.clone(), v);
            }
        }
    }
    for (k, v) in values {
        if !final_headers.contains_key(k) && !v.trim().is_empty() {
            final_headers.insert(k.clone(), v.trim().to_string());
        }
    }
    final_headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_official_registry_payload_and_materializes_transport() {
        let sample = r#"{
          "servers": [
            {
              "server": {
                "name": "io.github.example/mcp-filesystem",
                "title": "Example FS",
                "description": "Filesystem ops",
                "version": "1.2.0",
                "packages": [
                  {
                    "registryType": "npm",
                    "identifier": "@example/mcp-filesystem",
                    "version": "1.2.0",
                    "runtimeHint": "npx",
                    "transport": { "type": "stdio" },
                    "environmentVariables": [
                      { "name": "WORKSPACE_ROOT", "isRequired": true, "description": "Root path" }
                    ]
                  }
                ],
                "remotes": [
                  {
                    "type": "streamable-http",
                    "url": "https://fs.example.com/mcp",
                    "headers": [
                      { "name": "Authorization", "isSecret": true, "isRequired": true }
                    ]
                  }
                ]
              }
            }
          ]
        }"#;

        let items = parse_custom_mcp_feed_text(sample, "official", "Official").unwrap();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.suggested_name, "mcp-filesystem");
        assert_eq!(item.install_options.len(), 2);
        assert_eq!(item.install_options[0].runtime, McpRuntimeKind::RemoteHttp);
        assert_eq!(item.install_options[1].runtime, McpRuntimeKind::Npm);

        let mut env_vals = BTreeMap::new();
        env_vals.insert("WORKSPACE_ROOT".into(), "/tmp/ws".into());
        let transport = materialize_mcp_transport(
            &item.install_options[1],
            &env_vals,
            &BTreeMap::new(),
            &BTreeMap::new(),
        );
        match transport {
            McpTransport::Stdio {
                command, args, env, ..
            } => {
                assert_eq!(command, "npx");
                assert_eq!(args, vec!["-y", "@example/mcp-filesystem@1.2.0"]);
                assert_eq!(env.get("WORKSPACE_ROOT").map(String::as_str), Some("/tmp/ws"));
            }
            _ => panic!("expected stdio"),
        }
    }

    #[test]
    fn parses_standard_mcp_servers_json_as_custom_feed() {
        let raw = r#"{
          "mcpServers": {
            "my-local": {
              "command": "uvx",
              "args": ["mcp-server-fetch"],
              "env": { "API_TOKEN": "demo" }
            }
          }
        }"#;
        let items = parse_custom_mcp_feed_text(raw, "custom:team", "Team Feed").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].suggested_name, "my-local");
        assert_eq!(items[0].install_options[0].runtime, McpRuntimeKind::Pypi);
    }

    #[test]
    fn sorts_mcp_store_strictly_by_downloads_descending() {
        let mk = |title: &str, source_id: &str, downloads: Option<u64>| StoreMcpItem {
            id: format!("org/{title}"),
            suggested_name: title.into(),
            title: title.into(),
            description: String::new(),
            version: "1.0.0".into(),
            repository_url: None,
            website_url: None,
            source_id: source_id.into(),
            source_label: source_id.into(),
            tags: vec![],
            install_options: vec![],
            official_registry_name: None,
            downloads,
        };
        let mut items = vec![
            mk("low-curated", "curated", Some(10_000)),
            mk("popular-official", "official", Some(900_000)),
            mk("no-stats-official", "official", None),
            mk("no-stats-curated", "curated", None),
            mk("mega-curated", "curated", Some(5_000_000)),
        ];
        sort_mcp_store_items(&mut items);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(
            titles,
            vec![
                "mega-curated",
                "popular-official",
                "low-curated",
                "no-stats-curated",
                "no-stats-official"
            ]
        );
    }
}
