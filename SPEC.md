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
│   │       ├── model.rs       # Agent / Scope / Skill / McpServer / Backup / Store / Update 核心模型
│   │       ├── adapters/      # 内置 Agent 适配器与用户自定义 Agent 规则引擎
│   │       ├── managed.rs     # 中心仓托管模式（Global 去重入库、软链/Junction 挂载、MCP 异构投影与实体化回退）
│   │       ├── skills/        # Skills 扫描、哈希、外部隔离仓开关、跨 Agent 复制、本地/Git 安装
│   │       ├── mcp/           # MCP 异构读写（JSON/TOML 无损）、格式转换、原生/暂存开关、协议探活
│   │       ├── registry/      # Skills 商店（skills.sh + 精选 + 自定义源）与 MCP 商店（官方 Registry + 精选 + 自定义源）
│   │       ├── updater/       # 零侵入来源追踪（sources.json）、存量识别、精准更新检查与分类型安全升级
│   │       ├── safety/        # 原子写入、可开关滚动快照、手动 ZIP 备份/恢复、系统回收站
│   │       ├── autostart.rs   # 跨平台开机自启动（Windows 注册表 / Linux XDG / macOS LaunchAgent）
│   │       ├── watcher.rs     # notify 防抖文件监听
│   │       └── store.rs       # 本工具状态、缓存、自定义数据目录引导与无损迁移
│   └── gui/                   # skills-manager：iced 原生桌面应用
│       └── src/
│           ├── main.rs        # 入口、字体配置与窗口启动
│           ├── app.rs         # Elm 状态机（State / Message / update / view / subscription）
│           ├── tray.rs        # 跨平台系统托盘图标与菜单（Windows/macOS/Linux KSNI）
│           ├── i18n.rs        # 中英双语文案映射
│           ├── theme.rs       # 深色/浅色现代开发者工具主题令牌
│           └── views/         # 侧边栏、单 Agent 视图、跨 Agent 矩阵、Skills/MCP 商店、详情抽屉与弹窗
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
- **可选中心仓托管模式（Global 作用域）**：开启前自动生成手动 ZIP 备份并弹出同名差异冲突预览（支持选择规范主版本或按 Agent 后缀分叉共存）；去重放入 `<data_dir>/skills/` 后在各 Agent 目录建立目录链接（优先原生 symlink，Windows 无管理员权限自动回退 NTFS Directory Junction），启停变为增删软链接，删除区分「仅解绑当前 Agent」与「从中心仓彻底删除」；切换数据目录自动重指向全部链接；关闭托管时自动实体化复制还原。
- **跨 Agent 一键复制**：复制前计算目录 SHA-256 哈希；一致跳过；冲突弹窗提供「覆盖（自动备份旧版）/ 重命名共存 / 跳过」；跨 Agent 同名差异在列表与矩阵中可视化标示。
- **安装来源**：本地目录 / `.zip` / `.skill` 导入、Git / GitHub URL 智能扫描安装（优先复用系统 `git`，无 `git` 时回退 GitHub Archive ZIP 下载；支持单仓库多 Skill 勾选与子路径）、新建空白 `SKILL.md` 模板。

## 5. MCP 管理规范

- **统一内部模型**：`McpServer { name, transport: Stdio | Http | Sse, enabled, source, extra_fields }`。
- **无损读写与格式转换**：
  - TOML 使用 `toml_edit` 保留所有注释与无关配置节；
  - JSON 采用合并更新，仅改动目标 MCP 键，完整保留其他设置项；
  - 跨 Agent 复制自动在 `mcpServers` JSON、Codex TOML、VS Code `servers`、OpenCode `mcp` 之间转译。
- **快速开关**：原生支持开关字段的 Agent（Codex `enabled`、Kiro `disabled`、OpenCode `enabled`）改原生字段；其余 Agent 摘出完整原始配置存入 `~/.skills-manager/vault/disabled-mcp/`，启用时原样写回。
- **中心仓托管模式（Global 作用域）**：由于各 Agent 的 MCP 配置格式异构且与非 MCP 设置混存于单一配置文件，托管模式将去重后的规范定义存放于 `<data_dir>/mcp/<name>.json` 并记录绑定关系至 `<data_dir>/managed.json`；启用即自动转译写入目标 Agent 原生配置，禁用即从原生配置移除并保留中心实体，编辑或升级一处自动同步所有已启用 Agent。
- **密钥脱敏**：识别常见敏感键名（`KEY`/`TOKEN`/`SECRET`/`PASSWORD`/`AUTH`/`COOKIE`/`BEARER` 等）默认脱敏展示，支持显隐切换。
- **协议探活**：对 stdio 拉起子进程（超时 10s，退出强杀清理）或对 HTTP/SSE 发请求，执行 MCP JSON-RPC `initialize` → `notifications/initialized` → `tools/list`，返回延迟、服务信息、暴露 Tools 列表或明确识别 OAuth/401 状态。

## 6. 数据安全与交互

- **删除进回收站**：通过 `trash` crate 移入系统回收站（带彻底删除可选）。
- **原子写入 + 可开关滚动快照 + 手动备份与恢复**：默认每次改写配置或覆盖 Skill 前写入数据目录 `backups/`（可在设置中随时开关自动快照并自定义保留 10/20/50 份），同时支持一键手动全量备份、导出 ZIP 备份包与从备份包一键恢复。
- **自定义数据目录与桌面体验**：支持通过引导配置自定义数据目录（自动无损迁移或加载目标目录）、开机自启动以及关闭窗口时退出或最小化到系统托盘。
- **文件监听**：`notify` + 600ms 防抖自动刷新界面状态。
- **界面布局**：可收缩左侧栏（支持展开态与纯图标折叠态，含 Scope + 矩阵总览 + Skills/MCP 商店 + 已装 Agent 列表 + 底部同排「自定义 Agent」与「设置」）+ 自适应主区（单 Agent 列表 / 跨 Agent 动态列宽矩阵与跨全端统一管理控制条：支持多选批量全端启停、批量探活、批量跨全端统一删除与单行快捷探活/编辑/启停/删除 / Skills 商店 / MCP 商店 / 设置中心 + 顶部非阻塞后台任务条）+ 右侧自适应可折叠详情抽屉。

## 7. Skills 商店与 MCP 商店规范

- **Skills 商店（聚合多源）**：
  - 实时搜索：`skills.sh` 开放搜索 API（关键词检索 + 安装热度）。
  - 内置精选源：预置官方与社区高质量 Skills 仓库，免搜索即可浏览并支持本地缓存离线兜底。
  - 自定义源：支持在商店页顶部管理自定义 GitHub 仓库或 JSON 索引源。
  - 交互流程：右侧抽屉轻量在线拉取 `SKILL.md` 预览（无需整库克隆），安装时支持多选目标 Agent 与作用域，冲突复用现有「覆盖备份 / 重命名 / 跳过」弹窗。
- **MCP 商店（官方 Registry 为主）**：
  - 官方主源：接入 `https://registry.modelcontextprotocol.io/v0.1/servers`（免 Key、结构化 `packages` / `remotes` / 环境变量与版本号）。
  - 内置精选 + 自定义 JSON 源：支持常用高频 MCP 直接挑选与自定义目录源扩展。
  - 安装引导：支持选择运行方式（Remote HTTP/SSE、npm/npx、pypi/uvx、Docker 等）、交互式填写声明的环境变量/Headers/参数（敏感项脱敏）、本机运行时命令（`npx`/`uvx`/`docker`）温和检测、多 Agent 批量异构转译写入，并支持安装后一键探活验证。

## 8. 零侵入来源追踪与更新引擎

- **零侵入元数据**：所有安装来源记录统一保存在 `~/.skills-manager/sources.json`（原子写入），绝不修改 Agent Skill 目录或向 MCP 配置注入非标准字段；跨 Agent 复制自动继承来源记录。
- **存量项兼容**：
  - 存量 Skills 自动识别 `.git` 仓库信息，未记录项按名称给出「疑似商店源建议」（需用户确认绑定，不静默覆盖），详情抽屉支持手动绑定 Git / 商店更新源。
  - 存量 MCP 自动解析 `npx`/`uvx`/`docker` 包名与版本反查 npm / PyPI / 官方 Registry，详情抽屉支持手动关联官方 Registry 条目。
- **Skills 安全更新**：GitHub 源按 Skill 子路径精准查最新 commit（避免多 Skill 仓库误报）；通用 Git 源走 `git ls-remote` + 子目录 SHA-256 二次核验；更新前检测本地哈希，本地已修改项标出提醒并需用户确认（备份覆盖 / 跳过保留）。
- **MCP 分类型安全更新**：
  - 锁定版本 / Registry 追踪项：升级版本号与元数据，100% 保留用户已填写的 `env` / `headers` / 自定义 `args` / `cwd` 与开关状态，写前自动快照备份。
  - 未锁版本 / `@latest`：展示远端最新版本号，支持「升级并锁定到最新版」或「保持浮动并刷新本地包缓存」。
  - Remote MCP：检测 URL / 协议变更，展示变更摘要经用户确认后更新（保留已有 Headers）。
  - 本地脚本 / Git MCP：仅检测提示有更新并可打开目录，不自动拉取或编译。
- **触发时机、跨 Agent 联动与网络配置**：
  - 支持随时手动「检查更新」与设置中可选的「启动后台静默检查（12h 冷却缓存）」。
  - 单 Agent 更新时自动发现其他 Agent 中的同源同名项并支持勾选同步更新；矩阵/顶栏支持去重「一键全部更新」（同一源仅拉取一次）。
  - 商店数据与检查结果缓存至 `~/.skills-manager/cache/`；独立设置中心的「网络与更新」支持配置可选 GitHub Token（防 60 次/小时未认证限流、支持私有库）、可选 HTTP 代理与实时连通性/配额测试，「商店源」集中管理 Skills/MCP 自定义源，「数据与快照」提供缓存统计清理与类型筛选的快照回滚。
