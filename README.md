# Skills Manager

跨平台（Windows / Linux）纯 Rust 原生 GUI 的 AI Agent Skills 与 MCP 统一管理工具，基于 Rust + [`iced`](https://iced.rs/) 构建，零 WebView 依赖、单二进制分发。

## 核心特性

- **自动发现与接入全平台 Agent**：
  - 内置 14 款主流 Agent 适配器：Claude Code、Claude Desktop、OpenAI Codex、Antigravity、Gemini CLI、Cursor、GitHub Copilot、VS Code、OpenCode、Windsurf、Kiro、Trae、Cline / Roo Code，以及跨工具通用目录 `~/.agents`。
  - 支持在 GUI 内新增/删除自定义 Agent 规则，无需修改代码即可接入新工具。
  - 支持**全局作用域**与**收藏的项目工作区**双作用域，并支持全局 ↔ 项目间互拷。
- **Skills 完整生命周期**：
  - **零侵入快速开关**：通过 `~/.skills-manager/vault/disabled-skills/` 外部隔离仓原子移入/移出实现启用与禁用（Windows 免管理员/开发者模式权限，无沙箱软链坑，还原时精确回到原目录）。
  - **按钮式跨 Agent 一键复制与矩阵总览**：单 Agent 列表每行配快捷操作按钮、支持多选批量复制；跨 Agent 总览矩阵点击 `+` 即可一键复制安装；内置 SHA-256 目录内容指纹比对、跨端差异徽标与冲突弹窗（覆盖自动备份 / 重命名保留 / 跳过）。
  - **多源安装与插件导出**：支持本地目录、`.zip` / `.skill` 归档、Git / GitHub URL（支持 `owner/repo` 与 `/tree/branch/subpath`，优先系统 `git` 并提供 GitHub Archive ZIP 回退）与新建空白模板；只读发现插件内嵌 Skills 并支持一键复制导出。
  - **原生 Markdown 预览**：右侧可折叠详情抽屉直接渲染 `SKILL.md`。
- **MCP 统一管理与协议探活**：
  - **异构无损读写与跨格式转译**：自动在 JSON `mcpServers`、VS Code `servers`、Codex TOML `[mcp_servers.*]`（`toml_edit` 保留注释与无关字段）与 OpenCode `mcp` 格式之间无损转译。
  - **原生字段优先 + 托管暂存兜底开关**：对原生支持 `enabled`/`disabled` 的 Agent 直接改字段，其余 Agent 自动摘出至暂存区，禁用 100% 生效且不破坏配置校验。
  - **可视化表单 + 粘贴 JSON/TOML 导入** + **环境变量/Token 自动脱敏展示**。
  - **实时协议探活**：内置 stdio / Streamable HTTP / SSE MCP 握手（`initialize` + `tools/list`），超时受控、子进程自动回收，直接展示延迟、鉴权状态（401/403）与暴露的 Tools 列表。
- **安全三件套**：
  - 删除 Skill 默认移入系统回收站（符号链接仅移除链接本身，不伤原目标）。
  - 写前原子写入 + 可开关的滚动快照自动备份（默认保留 10/20/50 份）+ 一键手动全量备份 / ZIP 导出与恢复。
  - 支持自定义本机数据目录（无损迁移/加载）、开机自动启动、关闭窗口时退出或最小化到系统托盘，以及可收缩为纯图标栏的侧边栏布局。
  - `notify` 600ms 防抖后台监听外部文件变更，自动静默热刷新。
- **双语双主题**：中英双语一键切换 + 暗/亮色主题跟随系统或手动切换。
- **在线 Skills 商店 & MCP 商店**：
  - **Skills 商店**：聚合 `skills.sh` 开放搜索、内置官方精选与自定义 GitHub/JSON 源，右侧抽屉在线预览 `SKILL.md`（免整库克隆），支持多 Agent 批量下载安装与冲突保护。
  - **MCP 商店**：直连官方 MCP Registry（`registry.modelcontextprotocol.io/v0.1`）与内置精选/自定义 JSON 源，安装引导支持运行方式选择（Remote HTTP/SSE、npm、PyPI、Docker）、环境变量/Headers/参数表单、本机运行时命令预检与跨 Agent 自动转译写入。
- **零侵入来源追踪与后台高速更新引擎**：
  - 安装来源统一记录于数据目录下的 `sources.json`（不污染各 Agent 目录与配置文件），跨 Agent 复制自动继承，存量 `.git` Skills 与 `npx`/`uvx`/`docker` MCP 自动识别并支持手动绑定更新源。
  - 并发去重检查更新（Skills + MCP 并行请求、纯 Rust `.git` 解析、代理探测短缓存），仓库级去重并发下载（GitHub 优先走内存流式 ZIP 选择性解压），更新全程后台非阻塞运行且无全屏闪屏；支持按需联动更新与交互式「待更新项确认清单」；独立「设置」页统一管理外观、开机自启、托盘关闭行为、自定义数据目录、自动/手动快照备份恢复以及网络与商店源。

## 构建与运行

### 前置依赖

- **Rust** 1.80+（含 `cargo`）
- **Windows**：Visual Studio Build Tools（MSVC）或 `x86_64-pc-windows-gnu` 工具链
- **Linux（Ubuntu / Debian 示例）**：
  ```bash
  sudo apt-get install -y libxkbcommon-dev libwayland-dev libgtk-3-dev libx11-dev pkg-config
  ```

### 本地开发与测试

```bash
# 运行全部单元测试
cargo test --workspace

# 启动桌面应用
cargo run -p skills-manager

# 构建发布版单二进制
cargo build --release -p skills-manager
```

## 自动化发布（Windows amd64 / Linux amd64）

仓库已内置两条 GitHub Actions 流水线：

- **持续集成**（`.github/workflows/ci.yml`）：在 `main` 推送、PR 或手动触发时运行 Windows amd64 与 Linux amd64 测试并产出临时构建归档。
- **版本发布**（`.github/workflows/release.yml`）：推送 `v*` 标签（如 `git tag v0.1.1 && git push origin v0.1.1`）或在 GitHub Actions 页面手动触发 `Release` 工作流，自动构建并发布：
  - `skills-manager-<tag>-windows-amd64-setup.exe`（Windows amd64 Inno Setup 安装程序）
  - `skills-manager_<version>_amd64.deb`（Debian / Ubuntu amd64 安装包）
  - `skills-manager-<tag>-linux-amd64.AppImage`（Linux amd64 通用便携包）
  - `SHA256SUMS.txt`

## 工程目录

```text
├── Cargo.toml                      # Cargo Workspace 根配置
├── SPEC.md                         # 完整架构与交互设计规范
├── packaging/
│   ├── windows/                    # Windows 多分辨率 ICO 与 Inno Setup 安装脚本
│   └── linux/                      # .desktop 桌面入口与 .deb / .AppImage 打包脚本
├── .github/workflows/
│   ├── ci.yml                      # Windows / Linux amd64 自动化测试与构建
│   └── release.yml                 # Windows .exe 安装包与 Linux .deb/.AppImage 发布流水线
└── crates/
    ├── core/                       # skills-manager-core（纯业务逻辑，零 GUI 依赖）
    └── gui/                        # skills-manager（iced 原生桌面应用）
```
