use crate::theme::UiTokens;
use iced::widget::{container, svg};
use iced::{Color, Element, Length};
use std::sync::OnceLock;

// === 简洁几何品牌矢量与窗口图标 ===
const APP_LOGO_SVG: &[u8] = include_bytes!("../assets/brand/app_logo.svg");
const APP_LOGO_PNG: &[u8] = include_bytes!("../assets/brand/app_logo.png");
const EMPTY_HUB_SVG: &[u8] = include_bytes!("../assets/brand/empty_hub.svg");

// === 全部内置与自定义 Agent 真实品牌矢量图标 (SVG) ===
const ICON_CLAUDE_CODE: &[u8] = include_bytes!("../assets/agents/claude-code.svg");
const ICON_CLAUDE_DESKTOP: &[u8] = include_bytes!("../assets/agents/claude-desktop.svg");
const ICON_CODEX: &[u8] = include_bytes!("../assets/agents/codex.svg");
const ICON_GEMINI_CLI: &[u8] = include_bytes!("../assets/agents/gemini-cli.svg");
const ICON_ANTIGRAVITY: &[u8] = include_bytes!("../assets/agents/antigravity.svg");
const ICON_CURSOR: &[u8] = include_bytes!("../assets/agents/cursor.svg");
const ICON_COPILOT: &[u8] = include_bytes!("../assets/agents/copilot.svg");
const ICON_VSCODE: &[u8] = include_bytes!("../assets/agents/vscode.svg");
const ICON_OPENCODE: &[u8] = include_bytes!("../assets/agents/opencode.svg");
const ICON_WINDSURF: &[u8] = include_bytes!("../assets/agents/windsurf.svg");
const ICON_KIRO: &[u8] = include_bytes!("../assets/agents/kiro.svg");
const ICON_TRAE: &[u8] = include_bytes!("../assets/agents/trae.svg");
const ICON_CLINE_ROO: &[u8] = include_bytes!("../assets/agents/cline-roo.svg");
const ICON_SHARED_AGENTS: &[u8] = include_bytes!("../assets/agents/shared-agents.svg");
const ICON_CUSTOM_AGENT: &[u8] = include_bytes!("../assets/agents/custom-agent.svg");

// === 极简线性矢量 UI 图标 ===
const UI_GLOBE: &[u8] = include_bytes!("../assets/ui/globe.svg");
const UI_FOLDER: &[u8] = include_bytes!("../assets/ui/folder.svg");
const UI_GRID: &[u8] = include_bytes!("../assets/ui/grid.svg");
const UI_HISTORY: &[u8] = include_bytes!("../assets/ui/history.svg");
const UI_REFRESH: &[u8] = include_bytes!("../assets/ui/refresh.svg");
const UI_PLUS: &[u8] = include_bytes!("../assets/ui/plus.svg");
const UI_COPY: &[u8] = include_bytes!("../assets/ui/copy.svg");
const UI_TRASH: &[u8] = include_bytes!("../assets/ui/trash.svg");
const UI_ZAP: &[u8] = include_bytes!("../assets/ui/zap.svg");
const UI_EDIT: &[u8] = include_bytes!("../assets/ui/edit.svg");
const UI_EXTERNAL: &[u8] = include_bytes!("../assets/ui/external.svg");
const UI_SUN: &[u8] = include_bytes!("../assets/ui/sun.svg");
const UI_SHIELD: &[u8] = include_bytes!("../assets/ui/shield.svg");
const UI_CHECK: &[u8] = include_bytes!("../assets/ui/check.svg");
const UI_X: &[u8] = include_bytes!("../assets/ui/x.svg");
const UI_POWER: &[u8] = include_bytes!("../assets/ui/power.svg");
const UI_STORE: &[u8] = include_bytes!("../assets/ui/store.svg");
const UI_PACKAGE: &[u8] = include_bytes!("../assets/ui/package.svg");
const UI_DOWNLOAD: &[u8] = include_bytes!("../assets/ui/download.svg");
const UI_UPGRADE: &[u8] = include_bytes!("../assets/ui/upgrade.svg");
const UI_SETTINGS: &[u8] = include_bytes!("../assets/ui/settings.svg");
const UI_LINK: &[u8] = include_bytes!("../assets/ui/link.svg");
const UI_SIDEBAR_COLLAPSE: &[u8] = include_bytes!("../assets/ui/sidebar-collapse.svg");
const UI_SIDEBAR_EXPAND: &[u8] = include_bytes!("../assets/ui/sidebar-expand.svg");
const UI_ARCHIVE: &[u8] = include_bytes!("../assets/ui/archive.svg");

#[derive(Debug, Clone, Copy)]
pub enum UiIcon {
    Globe,
    Folder,
    Grid,
    History,
    Refresh,
    Plus,
    Copy,
    Trash,
    Zap,
    Edit,
    External,
    Sun,
    Shield,
    Check,
    X,
    Power,
    Store,
    Package,
    Download,
    Upgrade,
    Settings,
    Link,
    SidebarCollapse,
    SidebarExpand,
    Archive,
}

/// 将品牌 Logo 解码为 RGBA 像素数据（供窗口与系统托盘图标共用）
pub fn load_tray_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = ::image::load_from_memory(APP_LOGO_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

/// 将品牌 Logo 解码为 OS 窗口/任务栏原生图标
pub fn load_window_icon() -> Option<iced::window::Icon> {
    let (rgba, w, h) = load_tray_icon_rgba()?;
    iced::window::icon::from_rgba(rgba, w, h).ok()
}

/// 侧边栏与欢迎区品牌 Logo（纯矢量 SVG，任意 DPI 清晰锐利，句柄全局缓存）
pub fn app_logo_image<'a, M: 'a>(size: f32) -> Element<'a, M> {
    static HANDLE: OnceLock<svg::Handle> = OnceLock::new();
    let handle = HANDLE
        .get_or_init(|| svg::Handle::from_memory(APP_LOGO_SVG))
        .clone();
    svg(handle)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// 空状态极简透明矢量插画（自适应深浅色背景，句柄全局缓存）
pub fn empty_hub_illustration<'a, M: 'a>(width: f32, tokens: UiTokens) -> Element<'a, M> {
    static HANDLE: OnceLock<svg::Handle> = OnceLock::new();
    let handle = HANDLE
        .get_or_init(|| svg::Handle::from_memory(EMPTY_HUB_SVG))
        .clone();
    let height = width * 0.5;
    let tint = tokens.text_muted;
    svg(handle)
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .style(move |_theme, _status| svg::Style { color: Some(tint) })
        .into()
}

fn cached_ui_icon_handle(icon: UiIcon) -> svg::Handle {
    static HANDLES: OnceLock<[svg::Handle; 25]> = OnceLock::new();
    let table = HANDLES.get_or_init(|| {
        [
            svg::Handle::from_memory(UI_GLOBE),
            svg::Handle::from_memory(UI_FOLDER),
            svg::Handle::from_memory(UI_GRID),
            svg::Handle::from_memory(UI_HISTORY),
            svg::Handle::from_memory(UI_REFRESH),
            svg::Handle::from_memory(UI_PLUS),
            svg::Handle::from_memory(UI_COPY),
            svg::Handle::from_memory(UI_TRASH),
            svg::Handle::from_memory(UI_ZAP),
            svg::Handle::from_memory(UI_EDIT),
            svg::Handle::from_memory(UI_EXTERNAL),
            svg::Handle::from_memory(UI_SUN),
            svg::Handle::from_memory(UI_SHIELD),
            svg::Handle::from_memory(UI_CHECK),
            svg::Handle::from_memory(UI_X),
            svg::Handle::from_memory(UI_POWER),
            svg::Handle::from_memory(UI_STORE),
            svg::Handle::from_memory(UI_PACKAGE),
            svg::Handle::from_memory(UI_DOWNLOAD),
            svg::Handle::from_memory(UI_UPGRADE),
            svg::Handle::from_memory(UI_SETTINGS),
            svg::Handle::from_memory(UI_LINK),
            svg::Handle::from_memory(UI_SIDEBAR_COLLAPSE),
            svg::Handle::from_memory(UI_SIDEBAR_EXPAND),
            svg::Handle::from_memory(UI_ARCHIVE),
        ]
    });
    let idx = match icon {
        UiIcon::Globe => 0,
        UiIcon::Folder => 1,
        UiIcon::Grid => 2,
        UiIcon::History => 3,
        UiIcon::Refresh => 4,
        UiIcon::Plus => 5,
        UiIcon::Copy => 6,
        UiIcon::Trash => 7,
        UiIcon::Zap => 8,
        UiIcon::Edit => 9,
        UiIcon::External => 10,
        UiIcon::Sun => 11,
        UiIcon::Shield => 12,
        UiIcon::Check => 13,
        UiIcon::X => 14,
        UiIcon::Power => 15,
        UiIcon::Store => 16,
        UiIcon::Package => 17,
        UiIcon::Download => 18,
        UiIcon::Upgrade => 19,
        UiIcon::Settings => 20,
        UiIcon::Link => 21,
        UiIcon::SidebarCollapse => 22,
        UiIcon::SidebarExpand => 23,
        UiIcon::Archive => 24,
    };
    table[idx].clone()
}

/// 渲染极简矢量 UI 图标（使用预缓存句柄，动画高刷零额外开销）
pub fn ui_icon<'a, M: 'a>(icon: UiIcon, size: f32, color: Color) -> Element<'a, M> {
    svg(cached_ui_icon_handle(icon))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}

struct AgentVisualSpec {
    slot: usize,
    /// None 表示保留官方全彩 SVG 原色；Some 表示单色官方矢量按前景色着墨
    tint: Option<Color>,
}

fn cached_agent_svg_handle(slot: usize) -> svg::Handle {
    static HANDLES: OnceLock<[svg::Handle; 15]> = OnceLock::new();
    let table = HANDLES.get_or_init(|| {
        [
            svg::Handle::from_memory(ICON_CLAUDE_CODE),
            svg::Handle::from_memory(ICON_CLAUDE_DESKTOP),
            svg::Handle::from_memory(ICON_CODEX),
            svg::Handle::from_memory(ICON_GEMINI_CLI),
            svg::Handle::from_memory(ICON_ANTIGRAVITY),
            svg::Handle::from_memory(ICON_CURSOR),
            svg::Handle::from_memory(ICON_COPILOT),
            svg::Handle::from_memory(ICON_VSCODE),
            svg::Handle::from_memory(ICON_OPENCODE),
            svg::Handle::from_memory(ICON_WINDSURF),
            svg::Handle::from_memory(ICON_KIRO),
            svg::Handle::from_memory(ICON_TRAE),
            svg::Handle::from_memory(ICON_CLINE_ROO),
            svg::Handle::from_memory(ICON_SHARED_AGENTS),
            svg::Handle::from_memory(ICON_CUSTOM_AGENT),
        ]
    });
    table[slot.min(table.len() - 1)].clone()
}

fn agent_visual_spec(agent_id: &str, tokens: UiTokens, dimmed: bool) -> AgentVisualSpec {
    let mono_fg = if dimmed {
        tokens.text_muted
    } else {
        tokens.text_primary
    };
    let neutral_fg = if dimmed {
        tokens.text_muted
    } else {
        tokens.text_secondary
    };

    match agent_id {
        "claude-code" => AgentVisualSpec {
            slot: 0,
            tint: dimmed.then_some(tokens.text_muted),
        },
        "claude-desktop" => AgentVisualSpec {
            slot: 1,
            tint: Some(mono_fg),
        },
        "codex" => AgentVisualSpec {
            slot: 2,
            tint: Some(mono_fg),
        },
        "gemini-cli" => AgentVisualSpec {
            slot: 3,
            tint: dimmed.then_some(tokens.text_muted),
        },
        "antigravity" => AgentVisualSpec {
            slot: 4,
            tint: dimmed.then_some(tokens.text_muted),
        },
        "cursor" => AgentVisualSpec {
            slot: 5,
            tint: Some(mono_fg),
        },
        "copilot" => AgentVisualSpec {
            slot: 6,
            tint: Some(mono_fg),
        },
        "vscode" => AgentVisualSpec {
            slot: 7,
            tint: dimmed.then_some(tokens.text_muted),
        },
        "opencode" => AgentVisualSpec {
            slot: 8,
            tint: Some(mono_fg),
        },
        "windsurf" => AgentVisualSpec {
            slot: 9,
            tint: Some(mono_fg),
        },
        "kiro" => AgentVisualSpec {
            slot: 10,
            tint: Some(if dimmed {
                tokens.text_muted
            } else if tokens.is_dark {
                Color::from_rgb8(168, 146, 238)
            } else {
                Color::from_rgb8(116, 62, 218)
            }),
        },
        "trae" => AgentVisualSpec {
            slot: 11,
            tint: if dimmed {
                Some(tokens.text_muted)
            } else if tokens.is_dark {
                None
            } else {
                Some(Color::from_rgb8(16, 152, 84))
            },
        },
        "cline-roo" => AgentVisualSpec {
            slot: 12,
            tint: Some(mono_fg),
        },
        "shared-agents" => AgentVisualSpec {
            slot: 13,
            tint: Some(neutral_fg),
        },
        _ => AgentVisualSpec {
            slot: 14,
            tint: Some(neutral_fg),
        },
    }
}

/// 直接渲染干净的 Agent 原始矢量图标（无多余彩色方框背景与边框，仅做居中对齐占位）
pub fn agent_brand_badge<'a, M: 'a>(
    agent_id: &str,
    tokens: UiTokens,
    icon_size: f32,
    dimmed: bool,
) -> Element<'a, M> {
    let spec = agent_visual_spec(agent_id, tokens, dimmed);
    let tint = spec.tint;
    let icon = svg(cached_agent_svg_handle(spec.slot))
        .width(Length::Fixed(icon_size))
        .height(Length::Fixed(icon_size))
        .style(move |_theme, _status| svg::Style { color: tint });

    container(icon)
        .width(Length::Fixed(icon_size))
        .height(Length::Fixed(icon_size))
        .center_x(Length::Fixed(icon_size))
        .center_y(Length::Fixed(icon_size))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_assets_and_all_agent_svgs_are_valid() {
        assert!(load_window_icon().is_some());

        for svg_bytes in [
            APP_LOGO_SVG,
            EMPTY_HUB_SVG,
            ICON_CLAUDE_CODE,
            ICON_CLAUDE_DESKTOP,
            ICON_CODEX,
            ICON_GEMINI_CLI,
            ICON_ANTIGRAVITY,
            ICON_CURSOR,
            ICON_COPILOT,
            ICON_VSCODE,
            ICON_OPENCODE,
            ICON_WINDSURF,
            ICON_KIRO,
            ICON_TRAE,
            ICON_CLINE_ROO,
            ICON_SHARED_AGENTS,
            ICON_CUSTOM_AGENT,
            UI_STORE,
            UI_PACKAGE,
            UI_DOWNLOAD,
            UI_UPGRADE,
            UI_SETTINGS,
            UI_LINK,
            UI_SIDEBAR_COLLAPSE,
            UI_SIDEBAR_EXPAND,
            UI_ARCHIVE,
        ] {
            let text = std::str::from_utf8(svg_bytes).expect("SVG must be valid UTF-8");
            assert!(text.contains("<svg"), "missing <svg tag");
        }
    }
}
