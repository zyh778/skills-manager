# Skills Manager

跨平台（Windows / Linux）纯 Rust 原生 GUI 的 AI Agent Skills 与 MCP 统一管理工具，基于 Rust + [`iced`](https://iced.rs/) 构建。

## 核心特性

- **自动发现与接入全平台 Agent**：内置 Claude Code、Claude Desktop、Codex、Gemini CLI、Antigravity、Cursor、GitHub Copilot、VS Code、OpenCode、Windsurf、Kiro、Trae、Cline/Roo、`~/.agents` 等适配器，并支持在界面中自定义接入新 Agent。
- **全局 & 项目双作用域**：默认管理用户全局 Agent，同时可收藏任意项目工作区目录，支持全局与项目间互拷。
- **Skills 完整生命周期**：
  - 外部隔离仓实现零侵入快速启用/禁用（免 Windows 管理员权限、无沙箱软链坑）
  - 按钮式跨 Agent 一键复制与矩阵总览一键安装，带 SHA-256 哈希比对与冲突保护
  - 本地目录/ZIP 导入、Git/GitHub URL 多 Skill 扫描安装、空白模板新建
  - 只读扫描插件内嵌 Skills 并支持一键复制导出
- **MCP 统一管理与协议探活**：
  - 无损读写 JSON / TOML 异构配置，跨 Agent 一键复制自动转译格式
  - 原生字段优先 + 托管暂存兜底双模开关，环境变量密钥自动脱敏
  - 表单编辑 + 粘贴 JSON/TOML 片段导入
  - 内置 MCP JSON-RPC 协议探活（stdio / HTTP / SSE），一键查看连通性与暴露的 Tools 列表
- **安全三件套**：系统回收站删除、原子写入 + 滚动快照一键回滚、后台文件监听防抖热刷新。

## 构建与运行

```bash
# 运行桌面端
cargo run -p skills-manager

# 运行全部测试
cargo test --workspace
```

完整架构设计请参阅 [SPEC.md](SPEC.md)。
