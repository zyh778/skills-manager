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

/// Skill 来源属性
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillOrigin {
    /// Agent 原生目录中的实体 Skill
    Native,
    /// 插件内嵌只读 Skill（允许查看和一键复制导出为独立 Skill）
    PluginReadOnly { plugin_name: String },
    /// 现有符号链接 Skill（保护目标文件不被误删）
    Symlink { target: PathBuf },
}

impl SkillOrigin {
    pub fn is_read_only(&self) -> bool {
        matches!(self, SkillOrigin::PluginReadOnly { .. })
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

/// 主题偏好
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Dark,
    Light,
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
}

fn default_max_backups() -> usize {
    20
}

fn default_true() -> bool {
    true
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
        }
    }
}

/// 完整工作区快照（一次扫描的聚合视图）
#[derive(Debug, Clone, Default)]
pub struct WorkspaceSnapshot {
    pub scope: Option<Scope>,
    pub agents: Vec<AgentProfile>,
    pub skills: Vec<SkillEntry>,
    pub mcp_servers: Vec<McpServerEntry>,
    pub warnings: Vec<String>,
}
