use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 管理作用域：用户全局或特定项目工作区
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "path")]
pub enum Scope {
    Global,
    Project(PathBuf),
}

impl Scope {
    /// 生成文件系统安全的稳定作用域标识（用于外部隔离仓与暂存路径）
    pub fn stable_id(&self) -> String {
        match self {
            Scope::Global => "global".to_string(),
            Scope::Project(path) => {
                let normalized = path.to_string_lossy().replace('\\', "/");
                let mut hasher = Sha256::new();
                hasher.update(normalized.as_bytes());
                let digest = hex::encode(hasher.finalize());
                let base = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("project")
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                    .collect::<String>();
                format!("proj-{}-{}", base, &digest[..10])
            }
        }
    }

    pub fn display_label(&self) -> String {
        match self {
            Scope::Global => "Global".to_string(),
            Scope::Project(path) => path
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| path.display().to_string()),
        }
    }
}

/// MCP 配置文件格式类型
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpFormat {
    /// 标准 JSON `mcpServers` 对象（Claude / Cursor / Antigravity / Gemini / Copilot / Kiro / Windsurf / Trae / Cline）
    JsonMcpServers,
    /// VS Code JSON `servers` 对象
    JsonServers,
    /// Codex TOML `[mcp_servers.<name>]`
    TomlMcpServers,
    /// OpenCode JSON `mcp` 对象（command 数组 + local/remote）
    OpencodeJson,
    /// 自定义 JSON 键路径（如 `["custom", "mcpServers"]`）
    CustomJsonPath(Vec<String>),
}

impl McpFormat {
    pub fn label(&self) -> &'static str {
        match self {
            McpFormat::JsonMcpServers => "JSON (mcpServers)",
            McpFormat::JsonServers => "VS Code JSON (servers)",
            McpFormat::TomlMcpServers => "Codex TOML (mcp_servers)",
            McpFormat::OpencodeJson => "OpenCode JSON (mcp)",
            McpFormat::CustomJsonPath(_) => "Custom JSON Path",
        }
    }
}

/// Agent 对 MCP 禁用字段的原生支持能力
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToggleCapability {
    /// 原生支持 `enabled = true/false`（Codex、OpenCode）
    NativeEnabled,
    /// 原生支持 `disabled = true/false`（Kiro、Cline/Roo）
    NativeDisabled,
    /// 原生不统一或存在校验风险，采用本工具托管暂存区摘出/写回
    ManagedStash,
}

/// 用户自定义 Agent 规格（持久化在 settings.json 中）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomAgentSpec {
    pub id: String,
    pub name: String,
    pub short_tag: String,
    pub skills_dir: Option<PathBuf>,
    pub mcp_config_path: Option<PathBuf>,
    pub mcp_format: McpFormat,
    pub mcp_toggle: McpToggleCapability,
    #[serde(default)]
    pub project_skills_rel: Option<String>,
    #[serde(default)]
    pub project_mcp_rel: Option<String>,
}

/// 运行时解析后的 Agent 描述
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfile {
    pub id: String,
    pub name: String,
    pub short_tag: String,
    pub builtin: bool,
    pub detected: bool,
    /// 主 Skills 安装目录（复制/新建时的默认写入位置）
    pub primary_skills_dir: Option<PathBuf>,
    /// 所有需要扫描的 Skills 目录（包含兼容路径，如 Cursor 的 skills 与 skills-cursor）
    pub skills_dirs: Vec<PathBuf>,
    /// 插件内嵌 Skills 扫描根目录（只读发现，支持一键复制导出）
    pub plugin_dirs: Vec<PathBuf>,
    /// MCP 配置文件路径
    pub mcp_config_path: Option<PathBuf>,
    pub mcp_format: McpFormat,
    pub mcp_toggle: McpToggleCapability,
    /// 该 Agent 的探测依据目录或命令
    pub detect_hint: String,
}

impl AgentProfile {
    pub fn supports_skills(&self) -> bool {
        self.primary_skills_dir.is_some()
    }

    pub fn supports_mcp(&self) -> bool {
        self.mcp_config_path.is_some()
    }
}

/// 托管模式下目录链接的底层类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Symlink,
    Junction,
}

impl LinkKind {
    pub fn label(&self) -> &'static str {
        match self {
            LinkKind::Symlink => "Symlink",
            LinkKind::Junction => "Junction",
        }
    }
}

/// Skill 来源属性
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillOrigin {
    /// Agent 原生目录中的实体 Skill
    Native,
    /// 插件内嵌只读 Skill（允许查看和一键复制导出为独立 Skill）
    PluginReadOnly { plugin_name: String },
    /// 现有外部符号链接 Skill（保护目标文件不被误删）
    Symlink { target: PathBuf },
    /// 中心仓托管 Skill（实体位于 `<data_dir>/skills/`，Agent 目录通过软链/Junction 挂载）
    Managed {
        target: PathBuf,
        #[serde(default)]
        link_kind: Option<LinkKind>,
    },
}

impl SkillOrigin {
    pub fn is_read_only(&self) -> bool {
        matches!(self, SkillOrigin::PluginReadOnly { .. })
    }

    pub fn is_managed(&self) -> bool {
        matches!(self, SkillOrigin::Managed { .. })
    }

    pub fn is_link_like(&self) -> bool {
        matches!(self, SkillOrigin::Symlink { .. } | SkillOrigin::Managed { .. })
    }
}

/// 已扫描的 Skill 条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillEntry {
    /// 目录名（用作 Agent 内唯一标识与跨 Agent 匹配键）
    pub dir_name: String,
    /// 解析自 SKILL.md frontmatter 的展示名称
    pub display_name: String,
    /// 简要描述
    pub description: String,
    /// 所属 Agent ID
    pub agent_id: String,
    /// 所属作用域
    pub scope: Scope,
    /// 当前实际所在目录（禁用状态下为隔离仓目录）
    pub path: PathBuf,
    /// 启用时应还原到的目标父目录（便于禁用后准确迁回）
    pub active_parent_dir: PathBuf,
    /// 是否处于启用状态
    pub enabled: bool,
    /// 来源属性
    pub origin: SkillOrigin,
    /// 目录内容的 SHA-256 哈希指纹
    pub content_hash: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub has_scripts: bool,
    pub has_references: bool,
    pub has_assets: bool,
    pub modified_at: Option<DateTime<Utc>>,
}

impl SkillEntry {
    /// 跨 Agent 矩阵与唯一键标识（统一按小写目录名匹配）
    pub fn canonical_key(&self) -> String {
        self.dir_name.to_ascii_lowercase()
    }

    pub fn skill_md_path(&self) -> PathBuf {
        self.path.join("SKILL.md")
    }
}

/// MCP 传输协议模型
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
pub enum McpTransport {
    Stdio {
        command: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
        #[serde(default)]
        cwd: Option<String>,
    },
    Http {
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
    Sse {
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
}

impl McpTransport {
    pub fn kind_label(&self) -> &'static str {
        match self {
            McpTransport::Stdio { .. } => "stdio",
            McpTransport::Http { .. } => "http",
            McpTransport::Sse { .. } => "sse",
        }
    }

    pub fn summary(&self) -> String {
        match self {
            McpTransport::Stdio { command, args, .. } => {
                if args.is_empty() {
                    command.clone()
                } else {
                    format!("{} {}", command, args.join(" "))
                }
            }
            McpTransport::Http { url, .. } | McpTransport::Sse { url, .. } => url.clone(),
        }
    }
}

/// 统一 MCP Server 条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerEntry {
    pub name: String,
    pub agent_id: String,
    pub scope: Scope,
    pub transport: McpTransport,
    pub enabled: bool,
    /// 是否通过托管暂存区实现禁用
    pub disabled_via_stash: bool,
    /// 是否由中心托管仓统一管理（位于 `<data_dir>/mcp/`）
    #[serde(default)]
    pub managed: bool,
    /// 保留的原始扩展字段，写回时避免丢失 Agent 特有配置
    #[serde(default)]
    pub extra_fields: BTreeMap<String, serde_json::Value>,
    pub config_path: PathBuf,
}

impl McpServerEntry {
    pub fn canonical_key(&self) -> String {
        self.name.to_ascii_lowercase()
    }
}

/// MCP 协议探测出的单个工具信息
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
}

/// MCP 连通性探测结果
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpProbeResult {
    pub server_name: String,
    pub agent_id: String,
    pub ok: bool,
    pub auth_required: bool,
    pub latency_ms: u64,
    pub server_info: Option<String>,
    pub protocol_version: Option<String>,
    pub tools: Vec<McpToolInfo>,
    pub error_message: Option<String>,
    pub probed_at: DateTime<Utc>,
}

/// 快照备份类型
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupKind {
    McpConfig,
    SkillDirectory,
    /// 手动创建的完整工作区快照包（ZIP 归档，支持跨机导入与一键恢复）
    ManualBundle,
}

/// 滚动快照备份记录
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupEntry {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub kind: BackupKind,
    pub agent_id: String,
    pub description: String,
    pub original_path: PathBuf,
    pub backup_path: PathBuf,
}

/// 界面语言
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    ZhCn,
    EnUs,
}

/// 主题偏好（支持跟随系统、静墨深色、素纸浅色及多种精选配色方案）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Dark,
    Light,
    MidnightBlue,
    Forest,
    Amber,
    Violet,
    WarmPaper,
    MintLight,
}

/// 应用自身更新通道
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppUpdateChannel {
    #[default]
    Stable,
    Prerelease,
}

/// 应用自身 GitHub Release 更新检查结果
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub has_update: bool,
    pub release_url: Option<String>,
    pub release_name: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub checked_at: DateTime<Utc>,
    pub error: Option<String>,
}

/// 关闭主窗口时的行为
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    /// 彻底关闭退出应用
    #[default]
    Exit,
    /// 隐藏窗口并最小化到系统托盘
    MinimizeToTray,
}

/// 自定义商店源类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomSourceKind {
    /// GitHub 仓库（支持 owner/repo 或 /tree/branch/subpath）
    GithubRepo,
    /// 远端 HTTP(S) 或本地 JSON 索引源
    JsonFeed,
}

impl CustomSourceKind {
    pub fn label(&self) -> &'static str {
        match self {
            CustomSourceKind::GithubRepo => "GitHub Repo",
            CustomSourceKind::JsonFeed => "JSON Feed",
        }
    }
}

/// 用户自定义的 Skills 或 MCP 商店源
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomStoreSource {
    pub id: String,
    pub name: String,
    pub kind: CustomSourceKind,
    pub location: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// 应用持久化配置
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default)]
    pub pinned_projects: Vec<PathBuf>,
    #[serde(default)]
    pub custom_agents: Vec<CustomAgentSpec>,
    #[serde(default = "default_max_backups")]
    pub max_backups: usize,
    #[serde(default)]
    pub show_uninstalled_agents: bool,
    #[serde(default = "default_true")]
    pub mask_secrets: bool,
    /// 可选 GitHub Personal Access Token（提升 API 限流并支持私有 Skills 仓库）
    #[serde(default)]
    pub github_token: Option<String>,
    /// 可选 HTTP/HTTPS/SOCKS 代理地址（留空时自动跟随系统与环境变量）
    #[serde(default)]
    pub http_proxy: Option<String>,
    /// 启动时后台静默检查更新（带冷却缓存）
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// 启动自动检查更新的冷却时长（小时）
    #[serde(default = "default_update_cooldown_hours")]
    pub update_check_cooldown_hours: u64,
    /// 用户自定义 Skills 商店源
    #[serde(default)]
    pub custom_skill_sources: Vec<CustomStoreSource>,
    /// 用户自定义 MCP 商店源
    #[serde(default)]
    pub custom_mcp_sources: Vec<CustomStoreSource>,
    /// 侧边栏是否收缩为仅图标模式
    #[serde(default)]
    pub sidebar_collapsed: bool,
    /// 自定义展开态侧边栏宽度（像素），None 表示跟随窗口自适应默认宽度
    #[serde(default)]
    pub sidebar_width: Option<u16>,
    /// 保留历史字段以兼容旧配置反序列化（滚动快照功能已移除）
    #[serde(default)]
    pub auto_backup: bool,
    /// 是否开机自启动
    #[serde(default)]
    pub auto_start: bool,
    /// 关闭主窗口时彻底退出还是最小化到托盘
    #[serde(default)]
    pub close_behavior: CloseBehavior,
    /// 启动时自动检查应用自身新版本
    #[serde(default = "default_true")]
    pub app_auto_check_updates: bool,
    /// 应用自身更新通道（Stable / Prerelease）
    #[serde(default)]
    pub app_update_channel: AppUpdateChannel,
    /// 上次检查应用更新的时间
    #[serde(default)]
    pub app_last_update_check: Option<DateTime<Utc>>,
}

fn default_max_backups() -> usize {
    20
}

fn default_true() -> bool {
    true
}

fn default_update_cooldown_hours() -> u64 {
    12
}

impl AppSettings {
    /// 滚动自动快照已移除，恒返回 0（仅保留显式手动备份与恢复）
    pub fn effective_auto_backup_limit(&self) -> usize {
        0
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: Language::ZhCn,
            theme: ThemePreference::System,
            pinned_projects: Vec::new(),
            custom_agents: Vec::new(),
            max_backups: default_max_backups(),
            show_uninstalled_agents: false,
            mask_secrets: true,
            github_token: None,
            http_proxy: None,
            auto_check_updates: true,
            update_check_cooldown_hours: default_update_cooldown_hours(),
            custom_skill_sources: Vec::new(),
            custom_mcp_sources: Vec::new(),
            sidebar_collapsed: false,
            sidebar_width: None,
            auto_backup: false,
            auto_start: false,
            close_behavior: CloseBehavior::Exit,
            app_auto_check_updates: true,
            app_update_channel: AppUpdateChannel::Stable,
            app_last_update_check: None,
        }
    }
}

/// 商店中的单个 Skill 条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreSkillItem {
    pub id: String,
    pub dir_name: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub repo: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub subpath: Option<String>,
    pub git_url: String,
    #[serde(default)]
    pub skill_md_url: Option<String>,
    #[serde(default)]
    pub installs: Option<u64>,
    pub source_id: String,
    pub source_label: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub homepage_url: Option<String>,
}

/// Skills 商店在线轻量预览结果
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreSkillPreview {
    pub item_id: String,
    pub resolved_branch: Option<String>,
    pub resolved_subpath: Option<String>,
    pub display_name: String,
    pub description: String,
    pub markdown: String,
}

/// MCP 商店安装参数 / 环境变量 / 请求头声明
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreMcpFieldSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub secret: bool,
    #[serde(default)]
    pub default_value: Option<String>,
    /// 若为命名参数（如 `--root`），保存前缀名；位置参数则为 None
    #[serde(default)]
    pub arg_flag: Option<String>,
}

/// MCP 运行时分发类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpRuntimeKind {
    Npm,
    Pypi,
    Oci,
    Cargo,
    Nuget,
    RemoteHttp,
    RemoteSse,
    CustomStdio,
}

impl McpRuntimeKind {
    pub fn label(&self) -> &'static str {
        match self {
            McpRuntimeKind::Npm => "npm (npx)",
            McpRuntimeKind::Pypi => "PyPI (uvx)",
            McpRuntimeKind::Oci => "Docker / OCI",
            McpRuntimeKind::Cargo => "Cargo",
            McpRuntimeKind::Nuget => "NuGet (dnx)",
            McpRuntimeKind::RemoteHttp => "Remote HTTP",
            McpRuntimeKind::RemoteSse => "Remote SSE",
            McpRuntimeKind::CustomStdio => "Stdio",
        }
    }
}

/// 单个 MCP 的一种可选安装方式
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreMcpInstallOption {
    pub id: String,
    pub label: String,
    pub runtime: McpRuntimeKind,
    pub required_binary: Option<String>,
    pub package_identifier: Option<String>,
    pub package_version: Option<String>,
    pub base_transport: McpTransport,
    #[serde(default)]
    pub env_vars: Vec<StoreMcpFieldSpec>,
    #[serde(default)]
    pub headers: Vec<StoreMcpFieldSpec>,
    #[serde(default)]
    pub arguments: Vec<StoreMcpFieldSpec>,
}

/// 商店中的单个 MCP 服务条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreMcpItem {
    pub id: String,
    pub suggested_name: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub repository_url: Option<String>,
    #[serde(default)]
    pub website_url: Option<String>,
    pub source_id: String,
    pub source_label: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub install_options: Vec<StoreMcpInstallOption>,
    #[serde(default)]
    pub official_registry_name: Option<String>,
    /// 月度下载量或热度安装数（用于按下载量降序排序）
    #[serde(default)]
    pub downloads: Option<u64>,
}

/// Skill 来源追踪记录（持久化于 ~/.skills-manager/sources.json）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSourceRecord {
    pub scope_id: String,
    pub agent_id: String,
    pub dir_name: String,
    pub git_url: String,
    #[serde(default)]
    pub github_owner_repo: Option<(String, String)>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub subpath: Option<String>,
    #[serde(default)]
    pub installed_commit: Option<String>,
    #[serde(default)]
    pub installed_content_hash: String,
    #[serde(default)]
    pub store_item_id: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// MCP 来源类型（用于版本检查与分类型安全更新）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum McpSourceKind {
    OfficialRegistry {
        registry_name: String,
        #[serde(default)]
        package_runtime: Option<McpRuntimeKind>,
        #[serde(default)]
        package_identifier: Option<String>,
    },
    NpmPackage {
        package_name: String,
    },
    PypiPackage {
        package_name: String,
    },
    DockerImage {
        image: String,
    },
    RemoteRegistry {
        registry_name: String,
    },
    LocalGit {
        repo_path: PathBuf,
    },
}

/// MCP 来源追踪记录
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpSourceRecord {
    pub scope_id: String,
    pub agent_id: String,
    pub server_name: String,
    pub source: McpSourceKind,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default)]
    pub installed_url: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// 外部零侵入来源追踪数据库
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourcesRegistry {
    #[serde(default)]
    pub skills: BTreeMap<String, SkillSourceRecord>,
    #[serde(default)]
    pub mcps: BTreeMap<String, McpSourceRecord>,
    #[serde(default)]
    pub last_auto_check_at: Option<DateTime<Utc>>,
}

/// Skill 更新状态分类
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillUpdateKind {
    UpdateAvailable,
    UpToDate,
    SuggestedStoreMatch { item: Box<StoreSkillItem> },
    LocalGitAhead,
    Untracked,
    CheckFailed(String),
}

/// 单个已安装 Skill 的更新检查结果
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUpdateStatus {
    pub scope_id: String,
    pub agent_id: String,
    pub dir_name: String,
    pub kind: SkillUpdateKind,
    pub locally_modified: bool,
    pub current_commit: Option<String>,
    pub latest_commit: Option<String>,
    pub latest_message: Option<String>,
    pub source_label: Option<String>,
    pub checked_at: DateTime<Utc>,
}

impl SkillUpdateStatus {
    pub fn has_actionable_update(&self) -> bool {
        matches!(
            self.kind,
            SkillUpdateKind::UpdateAvailable | SkillUpdateKind::LocalGitAhead
        )
    }
}

/// MCP 更新动作类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpUpdateAction {
    UpgradePinnedVersion,
    FloatingLatest,
    RemoteConfigChanged,
    LocalGitHintOnly,
}

/// MCP 更新状态分类
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpUpdateKind {
    UpdateAvailable { action: McpUpdateAction },
    UpToDate,
    Untracked,
    CheckFailed(String),
}

/// 单个已安装 MCP 的更新检查结果
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpUpdateStatus {
    pub scope_id: String,
    pub agent_id: String,
    pub server_name: String,
    pub kind: McpUpdateKind,
    pub current_version: Option<String>,
    pub latest_version: Option<String>,
    pub new_remote_url: Option<String>,
    pub source_label: Option<String>,
    pub inferred_source: Option<McpSourceKind>,
    pub summary: Option<String>,
    pub checked_at: DateTime<Utc>,
}

impl McpUpdateStatus {
    pub fn has_actionable_update(&self) -> bool {
        matches!(self.kind, McpUpdateKind::UpdateAvailable { .. })
    }
}

/// 一次完整工作区更新检查的聚合报告
#[derive(Debug, Clone, Default)]
pub struct WorkspaceUpdateReport {
    /// key: (agent_id, dir_name.to_ascii_lowercase())
    pub skills: BTreeMap<(String, String), SkillUpdateStatus>,
    /// key: (agent_id, server_name.to_ascii_lowercase())
    pub mcps: BTreeMap<(String, String), McpUpdateStatus>,
    pub checked_at: Option<DateTime<Utc>>,
    pub warnings: Vec<String>,
}

/// 托管中心运行概览统计（随工作区扫描实时计算，仅针对 Global 作用域）
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManagedOverview {
    pub enabled: bool,
    pub hub_skill_count: usize,
    pub hub_mcp_count: usize,
    pub symlink_count: usize,
    pub junction_count: usize,
    pub unmanaged_skill_count: usize,
    pub unmanaged_mcp_count: usize,
    pub broken_link_count: usize,
}

/// 完整工作区快照（一次扫描的聚合视图）
#[derive(Debug, Clone, Default)]
pub struct WorkspaceSnapshot {
    pub scope: Option<Scope>,
    pub agents: Vec<AgentProfile>,
    pub skills: Vec<SkillEntry>,
    pub mcp_servers: Vec<McpServerEntry>,
    /// 托管模式开启且为 Global 作用域时，托管仓中当前未绑定到任何 Agent 的 Skill
    pub hub_only_skills: Vec<SkillEntry>,
    /// 托管模式开启且为 Global 作用域时，托管仓中当前未绑定到任何 Agent 的 MCP
    pub hub_only_mcps: Vec<McpServerEntry>,
    /// 托管模式概览遥测
    pub managed: ManagedOverview,
    pub warnings: Vec<String>,
}
