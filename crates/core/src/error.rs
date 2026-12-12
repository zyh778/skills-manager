use std::path::PathBuf;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("IO 错误 ({path}): {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("IO 错误: {0}")]
    IoPlain(#[from] std::io::Error),

    #[error("JSON 解析或序列化错误: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TOML 解析错误: {0}")]
    Toml(#[from] toml_edit::TomlError),

    #[error("YAML Frontmatter 解析错误: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),

    #[error("ZIP 归档错误: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("HTTP 请求失败: {0}")]
    Http(#[from] reqwest::Error),

    #[error("回收站删除失败: {0}")]
    Trash(String),

    #[error("未找到指定的 Agent: {0}")]
    AgentNotFound(String),

    #[error("未找到指定的 Skill: {0}")]
    SkillNotFound(String),

    #[error("未找到指定的 MCP 服务: {0}")]
    McpNotFound(String),

    #[error("目标已存在同名项: {0}")]
    AlreadyExists(String),

    #[error("无效参数或配置: {0}")]
    InvalidInput(String),

    #[error("只读资源不允许直接修改: {0}")]
    ReadOnly(String),

    #[error("外部命令执行失败: {0}")]
    CommandFailed(String),

    #[error("MCP 协议探测失败: {0}")]
    ProbeFailed(String),
}

impl CoreError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
