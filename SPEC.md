# Skills Manager 设计规范（SPEC）

> 跨平台（Windows / Linux）纯 Rust 原生 GUI 的 AI Agent Skills 与 MCP 统一管理工具。

## 1. 产品目标与核心原则

- **零 WebView 原生体验**：采用 Rust + `iced`（MIT），单二进制分发，内置 `wgpu` 与 `tiny-skia` 软渲染回退，原生 CJK 字体支持。
- **零侵入与安全优先**：保持各 Agent 目录为真实目录，不强行迁移用户原有文件；删除进入系统回收站；配置改写原子落盘并保留滚动快照可一键回滚；后台文件监听防抖热刷新。
- **跨 Agent 一键同步**：将“把某一个 Agent 的 Skill / MCP 复制安装到其他 Agent”压缩为 1~2 次点击，自动完成哈希比对、冲突处理与异构 MCP 格式转译。

## 2. 工程结构（Cargo Workspace）

```text
skills-manager/
├── Cargo.toml                 # Workspace 根配置
├── SPEC.md                    # 本文档
├── README.md                  # 项目说明与构建指南
├── crates/
│   ├── core/                  # skills-manager-core：纯业务逻辑引擎（零 GUI 依赖）
│   │   └── src/
│   │       ├── model.rs       # Agent / Scope / Skill / McpServer / Backup 核心模型
│   │       ├── adapters/      # 内置 Agent 适配器与用户自定义 Agent 规则引擎
│   │       ├── skills/        # Skills 扫描、哈希、外部隔离仓开关、跨 Agent 复制、本地/Git 安装
│   │       ├── mcp/           # MCP 异构读写（JSON/TOML 无损）、格式转换、原生/暂存开关、协议探活
│   │       ├── safety/        # 原子写入、滚动快照备份与回滚、系统回收站
│   │       ├── watcher.rs     # notify 防抖文件监听
│   │       └── store.rs       # 本工具状态与设置持久化（~/.skills-manager/）
│   └── gui/                   # skills-manager：iced 原生桌面应用
│       └── src/
│           ├── main.rs        # 入口、字体配置与窗口启动
│           ├── app.rs         # Elm 状态机（State / Message / update / view / subscription）
│           ├── i18n.rs        # 中英双语文案映射
│           ├── theme.rs       # 深色/浅色现代开发者工具主题令牌
│           └── views/         # 侧边栏、单 Agent 视图、跨 Agent 矩阵、详情抽屉与弹窗
└── .github/workflows/         # Windows + Linux 跨平台 CI 构建
```

## 3. Agent 发现与作用域

- **内置适配器（自动探测本机已安装项）**：
  - Claude Code (`~/.claude/skills`, `~/.claude.json`, `~/.claude/plugins`)
  - Claude Desktop (`%APPDATA%/Claude/claude_desktop_config.json` / `~/.config/Claude/...`)
  - OpenAI Codex (`~/.codex/skills`, `~/.codex/config.toml`)
  - Gemini CLI (`~/.gemini/skills` & `~/.gemini/config/skills`, `~/.gemini/settings.json`)
  - Antigravity (`~/.gemini/config/skills`, `~/.gemini/antigravity/mcp_config.json`, `~/.gemini/config/plugins`)
  - Cursor (`~/.cursor/skills` & `~/.cursor/skills-cursor`, `~/.cursor/mcp.json`, `~/.cursor/plugins`)
  - GitHub Copilot (`~/.copilot/skills`, `~/.copilot/mcp-config.json`)
  - VS Code (`%APPDATA%/Code/User/mcp.json` / `~/.config/Code/User/mcp.json`, `servers` 字段)
  - OpenCode (`~/.config/opencode/skills`, `~/.config/opencode/opencode.json`, `mcp` 字段)
  - Windsurf (`~/.codeium/windsurf/skills`, `~/.codeium/windsurf/mcp_config.json`)
  - Kiro (`~/.kiro/skills`, `~/.kiro/settings/mcp.json`)
  - Trae (`~/.trae/skills`, `~/.trae/mcp.json`)
  - Cline / Roo Code (`mcp_settings.json` / skills)
  - 共享标准目录 `~/.agents` (`~/.agents/skills`, `~/.agents/plugins`)
- **自定义 Agent 规则**：支持在 GUI 中创建/编辑/删除自定义 Agent（名称、Skills 路径、MCP 路径、格式类型 `json_mcp_servers` / `json_servers` / `toml_mcp_servers` / `opencode_json` 与键路径）。
- **双作用域**：
  - `Scope::Global`（默认）：管理用户全局级 Agent。
  - `Scope::Project(PathBuf)`：支持添加/收藏项目目录，扫描项目级 `.claude/`、`.codex/`、`.cursor/`、`.agents/`、`.mcp.json`、`.vscode/mcp.json` 等，并支持全局与项目间互拷。

## 4. Skills 管理规范

- **一等公民**：标准 `SKILL.md` 目录型 Skills（解析 YAML frontmatter `name`/`description` + 随附 `scripts/`、`references/`、`assets/`）。
- **插件内嵌 Skills**：只读扫描 `plugins/` 内嵌的 `SKILL.md`，支持预览与一键复制导出为独立可管理 Skill。
- **符号链接处理**：识别现有 symlink，展示来源徽章；删除时仅删链接不伤目标；复制时按真实内容拷贝。
- **快速开关**：采用**外部隔离仓**（`~/.skills-manager/vault/disabled-skills/<scope_id>/<agent_id>/<skill_name>`），禁用=原子移入隔离仓（跨盘回退 copy+remove），启用=移回原目录。
- **跨 Agent 一键复制**：复制前计算目录 SHA-256 哈希；一致跳过；冲突弹窗提供「覆盖（自动备份旧版）/ 重命名共存 / 跳过」；跨 Agent 同名差异在列表与矩阵中可视化标示。
- **安装来源**：本地目录 / `.zip` / `.skill` 导入、Git / GitHub URL 智能扫描安装（优先复用系统 `git`，无 `git` 时回退 GitHub Archive ZIP 下载；支持单仓库多 Skill 勾选与子路径）、新建空白 `SKILL.md` 模板。

## 5. MCP 管理规范

- **统一内部模型**：`McpServer { name, transport: Stdio | Http | Sse, enabled, source, extra_fields }`。
- **无损读写与格式转换**：
  - TOML 使用 `toml_edit` 保留所有注释与无关配置节；
  - JSON 采用合并更新，仅改动目标 MCP 键，完整保留其他设置项；
  - 跨 Agent 复制自动在 `mcpServers` JSON、Codex TOML、VS Code `servers`、OpenCode `mcp` 之间转译。
- **快速开关**：原生支持开关字段的 Agent（Codex `enabled`、Kiro `disabled`、OpenCode `enabled`）改原生字段；其余 Agent 摘出完整原始配置存入 `~/.skills-manager/vault/disabled-mcp/`，启用时原样写回。
- **密钥脱敏**：识别常见敏感键名（`KEY`/`TOKEN`/`SECRET`/`PASSWORD`/`AUTH`/`COOKIE`/`BEARER` 等）默认脱敏展示，支持显隐切换。
- **协议探活**：对 stdio 拉起子进程（超时 10s，退出强杀清理）或对 HTTP/SSE 发请求，执行 MCP JSON-RPC `initialize` → `notifications/initialized` → `tools/list`，返回延迟、服务信息、暴露 Tools 列表或明确识别 OAuth/401 状态。

## 6. 数据安全与交互

- **删除进回收站**：通过 `trash` crate 移入系统回收站（带彻底删除可选）。
- **原子写入 + 滚动快照**：每次改写配置或覆盖 Skill 前写入 `~/.skills-manager/backups/`（默认保留最近 20 份），支持 GUI 一键恢复。
- **文件监听**：`notify` + 500ms 防抖自动刷新界面状态。
- **界面布局**：左侧栏（Scope + 矩阵总览 + Agent 列表 + 自定义 Agent + 备份/设置）+ 主区（单 Agent 列表 / 跨 Agent 矩阵）+ 右侧可折叠详情抽屉（`SKILL.md` Markdown 预览、MCP 编辑表单/JSON 粘贴、Tools 探活结果）。
