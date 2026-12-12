use crate::model::{AgentProfile, CustomAgentSpec, McpFormat, McpToggleCapability, Scope};
use std::path::{Path, PathBuf};

/// 平台环境变量路径抽象（便于跨平台解析与隔离单元测试）
#[derive(Debug, Clone)]
pub struct EnvPaths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub data_local: PathBuf,
    pub probe_path_bins: bool,
}

impl EnvPaths {
    pub fn detect() -> Option<Self> {
        let home = dirs::home_dir()?;
        let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        let data_local = dirs::data_local_dir().unwrap_or_else(|| config.clone());
        Some(Self {
            home,
            config,
            data_local,
            probe_path_bins: true,
        })
    }

    pub fn for_test(root: &Path) -> Self {
        Self {
            home: root.join("home"),
            config: root.join("config"),
            data_local: root.join("local"),
            probe_path_bins: false,
        }
    }
}

fn command_in_path(cmd: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    let candidates: Vec<String> = if cfg!(windows) {
        vec![
            format!("{cmd}.exe"),
            format!("{cmd}.cmd"),
            format!("{cmd}.bat"),
            cmd.to_string(),
        ]
    } else {
        vec![cmd.to_string()]
    };

    for dir in std::env::split_paths(&path_var) {
        for cand in &candidates {
            if dir.join(cand).is_file() {
                return true;
            }
        }
    }
    false
}

fn any_exists(paths: &[PathBuf]) -> bool {
    paths.iter().any(|p| p.exists())
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in paths {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// 生成内置主流 Agent 在指定作用域下的适配器列表
pub fn builtin_agents(env: &EnvPaths, scope: &Scope) -> Vec<AgentProfile> {
    match scope {
        Scope::Global => builtin_global_agents(env),
        Scope::Project(root) => builtin_project_agents(root),
    }
}

fn builtin_global_agents(env: &EnvPaths) -> Vec<AgentProfile> {
    let h = &env.home;
    let c = &env.config;
    let l = &env.data_local;
    let check_bin = |name: &str| env.probe_path_bins && command_in_path(name);

    let opencode_dot = h.join(".config").join("opencode");
    let opencode_base = if opencode_dot.exists() || !c.join("opencode").exists() {
        opencode_dot
    } else {
        c.join("opencode")
    };

    let cline_mcp = c
        .join("Code")
        .join("User")
        .join("globalStorage")
        .join("saoudrizwan.claude-dev")
        .join("settings")
        .join("cline_mcp_settings.json");

    vec![
        AgentProfile {
            id: "claude-code".into(),
            name: "Claude Code".into(),
            short_tag: "CC".into(),
            builtin: true,
            detected: any_exists(&[h.join(".claude"), h.join(".claude.json")])
                || check_bin("claude"),
            primary_skills_dir: Some(h.join(".claude").join("skills")),
            skills_dirs: vec![h.join(".claude").join("skills")],
            plugin_dirs: vec![h.join(".claude").join("plugins")],
            mcp_config_path: Some(h.join(".claude.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.claude".into(),
        },
        AgentProfile {
            id: "codex".into(),
            name: "OpenAI Codex".into(),
            short_tag: "CX".into(),
            builtin: true,
            detected: any_exists(&[h.join(".codex")]) || check_bin("codex"),
            primary_skills_dir: Some(h.join(".codex").join("skills")),
            skills_dirs: vec![h.join(".codex").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(h.join(".codex").join("config.toml")),
            mcp_format: McpFormat::TomlMcpServers,
            mcp_toggle: McpToggleCapability::NativeEnabled,
            detect_hint: "~/.codex".into(),
        },
        AgentProfile {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            short_tag: "AG".into(),
            builtin: true,
            detected: any_exists(&[
                h.join(".gemini").join("antigravity"),
                h.join(".antigravity"),
                c.join("Antigravity"),
            ]),
            primary_skills_dir: Some(h.join(".gemini").join("config").join("skills")),
            skills_dirs: vec![h.join(".gemini").join("config").join("skills")],
            plugin_dirs: vec![h.join(".gemini").join("config").join("plugins")],
            mcp_config_path: Some(
                h.join(".gemini")
                    .join("antigravity")
                    .join("mcp_config.json"),
            ),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.gemini/antigravity".into(),
        },
        AgentProfile {
            id: "gemini-cli".into(),
            name: "Gemini CLI".into(),
            short_tag: "GM".into(),
            builtin: true,
            detected: any_exists(&[
                h.join(".gemini").join("settings.json"),
                h.join(".gemini").join("skills"),
            ]) || check_bin("gemini"),
            primary_skills_dir: Some(h.join(".gemini").join("skills")),
            skills_dirs: vec![h.join(".gemini").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(h.join(".gemini").join("settings.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.gemini/settings.json".into(),
        },
        AgentProfile {
            id: "cursor".into(),
            name: "Cursor".into(),
            short_tag: "CR".into(),
            builtin: true,
            detected: any_exists(&[h.join(".cursor"), c.join("Cursor")]) || check_bin("cursor"),
            primary_skills_dir: Some(h.join(".cursor").join("skills")),
            skills_dirs: dedup_paths(vec![
                h.join(".cursor").join("skills"),
                h.join(".cursor").join("skills-cursor"),
            ]),
            plugin_dirs: vec![h.join(".cursor").join("plugins")],
            mcp_config_path: Some(h.join(".cursor").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.cursor".into(),
        },
        AgentProfile {
            id: "shared-agents".into(),
            name: "Shared (~/.agents)".into(),
            short_tag: "SH".into(),
            builtin: true,
            detected: any_exists(&[h.join(".agents")]),
            primary_skills_dir: Some(h.join(".agents").join("skills")),
            skills_dirs: vec![h.join(".agents").join("skills")],
            plugin_dirs: vec![h.join(".agents").join("plugins")],
            mcp_config_path: None,
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.agents/skills".into(),
        },
        AgentProfile {
            id: "copilot".into(),
            name: "GitHub Copilot".into(),
            short_tag: "CP".into(),
            builtin: true,
            detected: any_exists(&[h.join(".copilot")]),
            primary_skills_dir: Some(h.join(".copilot").join("skills")),
            skills_dirs: vec![h.join(".copilot").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(h.join(".copilot").join("mcp-config.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.copilot".into(),
        },
        AgentProfile {
            id: "vscode".into(),
            name: "VS Code".into(),
            short_tag: "VS".into(),
            builtin: true,
            detected: any_exists(&[c.join("Code").join("User")]) || check_bin("code"),
            primary_skills_dir: None,
            skills_dirs: vec![],
            plugin_dirs: vec![],
            mcp_config_path: Some(c.join("Code").join("User").join("mcp.json")),
            mcp_format: McpFormat::JsonServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "Code/User/mcp.json".into(),
        },
        AgentProfile {
            id: "claude-desktop".into(),
            name: "Claude Desktop".into(),
            short_tag: "CD".into(),
            builtin: true,
            detected: any_exists(&[c.join("Claude"), l.join("Claude")]),
            primary_skills_dir: None,
            skills_dirs: vec![],
            plugin_dirs: vec![],
            mcp_config_path: Some(c.join("Claude").join("claude_desktop_config.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "Claude/claude_desktop_config.json".into(),
        },
        AgentProfile {
            id: "opencode".into(),
            name: "OpenCode".into(),
            short_tag: "OC".into(),
            builtin: true,
            detected: any_exists(&[opencode_base.clone()]) || check_bin("opencode"),
            primary_skills_dir: Some(opencode_base.join("skills")),
            skills_dirs: vec![opencode_base.join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(opencode_base.join("opencode.json")),
            mcp_format: McpFormat::OpencodeJson,
            mcp_toggle: McpToggleCapability::NativeEnabled,
            detect_hint: "~/.config/opencode".into(),
        },
        AgentProfile {
            id: "windsurf".into(),
            name: "Windsurf".into(),
            short_tag: "WS".into(),
            builtin: true,
            detected: any_exists(&[h.join(".codeium").join("windsurf"), h.join(".windsurf")]),
            primary_skills_dir: Some(h.join(".codeium").join("windsurf").join("skills")),
            skills_dirs: dedup_paths(vec![
                h.join(".codeium").join("windsurf").join("skills"),
                h.join(".windsurf").join("skills"),
            ]),
            plugin_dirs: vec![],
            mcp_config_path: Some(h.join(".codeium").join("windsurf").join("mcp_config.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.codeium/windsurf".into(),
        },
        AgentProfile {
            id: "kiro".into(),
            name: "Kiro".into(),
            short_tag: "KR".into(),
            builtin: true,
            detected: any_exists(&[h.join(".kiro")]),
            primary_skills_dir: Some(h.join(".kiro").join("skills")),
            skills_dirs: vec![h.join(".kiro").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(h.join(".kiro").join("settings").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::NativeDisabled,
            detect_hint: "~/.kiro".into(),
        },
        AgentProfile {
            id: "trae".into(),
            name: "Trae".into(),
            short_tag: "TR".into(),
            builtin: true,
            detected: any_exists(&[h.join(".trae")]),
            primary_skills_dir: Some(h.join(".trae").join("skills")),
            skills_dirs: vec![h.join(".trae").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(h.join(".trae").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: "~/.trae".into(),
        },
        AgentProfile {
            id: "cline-roo".into(),
            name: "Cline / Roo".into(),
            short_tag: "CL".into(),
            builtin: true,
            detected: any_exists(&[h.join(".cline"), h.join(".roo"), cline_mcp.clone()]),
            primary_skills_dir: Some(h.join(".cline").join("skills")),
            skills_dirs: dedup_paths(vec![
                h.join(".cline").join("skills"),
                h.join(".roo").join("skills"),
            ]),
            plugin_dirs: vec![],
            mcp_config_path: Some(cline_mcp),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::NativeDisabled,
            detect_hint: "~/.cline | Cline MCP".into(),
        },
    ]
}

fn builtin_project_agents(root: &Path) -> Vec<AgentProfile> {
    vec![
        AgentProfile {
            id: "claude-code".into(),
            name: "Claude Code".into(),
            short_tag: "CC".into(),
            builtin: true,
            detected: any_exists(&[root.join(".claude"), root.join(".mcp.json")]),
            primary_skills_dir: Some(root.join(".claude").join("skills")),
            skills_dirs: vec![root.join(".claude").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".claude / .mcp.json".into(),
        },
        AgentProfile {
            id: "codex".into(),
            name: "OpenAI Codex".into(),
            short_tag: "CX".into(),
            builtin: true,
            detected: any_exists(&[root.join(".codex")]),
            primary_skills_dir: Some(root.join(".codex").join("skills")),
            skills_dirs: vec![root.join(".codex").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".codex").join("config.toml")),
            mcp_format: McpFormat::TomlMcpServers,
            mcp_toggle: McpToggleCapability::NativeEnabled,
            detect_hint: ".codex".into(),
        },
        AgentProfile {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            short_tag: "AG".into(),
            builtin: true,
            detected: any_exists(&[root.join(".agent"), root.join(".antigravity")]),
            primary_skills_dir: Some(root.join(".agent").join("skills")),
            skills_dirs: dedup_paths(vec![
                root.join(".agent").join("skills"),
                root.join(".antigravity").join("skills"),
            ]),
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".antigravity").join("mcp_config.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".agent / .antigravity".into(),
        },
        AgentProfile {
            id: "gemini-cli".into(),
            name: "Gemini CLI".into(),
            short_tag: "GM".into(),
            builtin: true,
            detected: any_exists(&[root.join(".gemini")]),
            primary_skills_dir: Some(root.join(".gemini").join("skills")),
            skills_dirs: vec![root.join(".gemini").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".gemini").join("settings.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".gemini".into(),
        },
        AgentProfile {
            id: "cursor".into(),
            name: "Cursor".into(),
            short_tag: "CR".into(),
            builtin: true,
            detected: any_exists(&[root.join(".cursor")]),
            primary_skills_dir: Some(root.join(".cursor").join("skills")),
            skills_dirs: vec![root.join(".cursor").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".cursor").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".cursor".into(),
        },
        AgentProfile {
            id: "shared-agents".into(),
            name: "Shared (.agents)".into(),
            short_tag: "SH".into(),
            builtin: true,
            detected: any_exists(&[root.join(".agents")]),
            primary_skills_dir: Some(root.join(".agents").join("skills")),
            skills_dirs: vec![root.join(".agents").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: None,
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".agents/skills".into(),
        },
        AgentProfile {
            id: "copilot".into(),
            name: "GitHub Copilot".into(),
            short_tag: "CP".into(),
            builtin: true,
            detected: any_exists(&[root.join(".github").join("skills"), root.join(".copilot")]),
            primary_skills_dir: Some(root.join(".github").join("skills")),
            skills_dirs: vec![root.join(".github").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".copilot").join("mcp-config.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".github/skills".into(),
        },
        AgentProfile {
            id: "vscode".into(),
            name: "VS Code".into(),
            short_tag: "VS".into(),
            builtin: true,
            detected: any_exists(&[root.join(".vscode").join("mcp.json")]),
            primary_skills_dir: None,
            skills_dirs: vec![],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".vscode").join("mcp.json")),
            mcp_format: McpFormat::JsonServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".vscode/mcp.json".into(),
        },
        AgentProfile {
            id: "opencode".into(),
            name: "OpenCode".into(),
            short_tag: "OC".into(),
            builtin: true,
            detected: any_exists(&[root.join(".opencode"), root.join("opencode.json")]),
            primary_skills_dir: Some(root.join(".opencode").join("skills")),
            skills_dirs: vec![root.join(".opencode").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join("opencode.json")),
            mcp_format: McpFormat::OpencodeJson,
            mcp_toggle: McpToggleCapability::NativeEnabled,
            detect_hint: ".opencode / opencode.json".into(),
        },
        AgentProfile {
            id: "windsurf".into(),
            name: "Windsurf".into(),
            short_tag: "WS".into(),
            builtin: true,
            detected: any_exists(&[root.join(".windsurf")]),
            primary_skills_dir: Some(root.join(".windsurf").join("skills")),
            skills_dirs: vec![root.join(".windsurf").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".windsurf").join("mcp_config.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".windsurf".into(),
        },
        AgentProfile {
            id: "kiro".into(),
            name: "Kiro".into(),
            short_tag: "KR".into(),
            builtin: true,
            detected: any_exists(&[root.join(".kiro")]),
            primary_skills_dir: Some(root.join(".kiro").join("skills")),
            skills_dirs: vec![root.join(".kiro").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".kiro").join("settings").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::NativeDisabled,
            detect_hint: ".kiro".into(),
        },
        AgentProfile {
            id: "trae".into(),
            name: "Trae".into(),
            short_tag: "TR".into(),
            builtin: true,
            detected: any_exists(&[root.join(".trae")]),
            primary_skills_dir: Some(root.join(".trae").join("skills")),
            skills_dirs: vec![root.join(".trae").join("skills")],
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".trae").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::ManagedStash,
            detect_hint: ".trae".into(),
        },
        AgentProfile {
            id: "cline-roo".into(),
            name: "Cline / Roo".into(),
            short_tag: "CL".into(),
            builtin: true,
            detected: any_exists(&[root.join(".clinerules"), root.join(".roo")]),
            primary_skills_dir: Some(root.join(".roo").join("skills")),
            skills_dirs: dedup_paths(vec![
                root.join(".roo").join("skills"),
                root.join(".clinerules").join("skills"),
            ]),
            plugin_dirs: vec![],
            mcp_config_path: Some(root.join(".roo").join("mcp.json")),
            mcp_format: McpFormat::JsonMcpServers,
            mcp_toggle: McpToggleCapability::NativeDisabled,
            detect_hint: ".roo / .clinerules".into(),
        },
    ]
}

/// 将用户自定义 Agent 规则展开为运行时 AgentProfile
pub fn resolve_custom_agent(spec: &CustomAgentSpec, scope: &Scope) -> AgentProfile {
    match scope {
        Scope::Global => {
            let skills_dirs = spec.skills_dir.clone().into_iter().collect::<Vec<_>>();
            let detected = spec.skills_dir.as_ref().is_some_and(|p| p.exists())
                || spec.mcp_config_path.as_ref().is_some_and(|p| p.exists())
                || true; // 自定义 Agent 默认视为显式启用
            AgentProfile {
                id: spec.id.clone(),
                name: spec.name.clone(),
                short_tag: spec.short_tag.clone(),
                builtin: false,
                detected,
                primary_skills_dir: spec.skills_dir.clone(),
                skills_dirs,
                plugin_dirs: vec![],
                mcp_config_path: spec.mcp_config_path.clone(),
                mcp_format: spec.mcp_format.clone(),
                mcp_toggle: spec.mcp_toggle,
                detect_hint: "Custom".into(),
            }
        }
        Scope::Project(root) => {
            let primary_skills = spec
                .project_skills_rel
                .as_ref()
                .filter(|s| !s.trim().is_empty())
                .map(|rel| root.join(rel));
            let mcp_path = spec
                .project_mcp_rel
                .as_ref()
                .filter(|s| !s.trim().is_empty())
                .map(|rel| root.join(rel));
            let detected = primary_skills.as_ref().is_some_and(|p| p.exists())
                || mcp_path.as_ref().is_some_and(|p| p.exists());
            AgentProfile {
                id: spec.id.clone(),
                name: spec.name.clone(),
                short_tag: spec.short_tag.clone(),
                builtin: false,
                detected,
                primary_skills_dir: primary_skills.clone(),
                skills_dirs: primary_skills.into_iter().collect(),
                plugin_dirs: vec![],
                mcp_config_path: mcp_path,
                mcp_format: spec.mcp_format.clone(),
                mcp_toggle: spec.mcp_toggle,
                detect_hint: "Custom (Project)".into(),
            }
        }
    }
}
