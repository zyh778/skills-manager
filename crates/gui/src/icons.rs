use crate::theme::UiTokens;
use iced::widget::{container, image, svg};
use iced::{Background, Border, Color, Element, Length};
use std::sync::OnceLock;

// === Nano Banana 绘制的品牌与插画素材 ===
const APP_LOGO_PNG: &[u8] = include_bytes!("../assets/brand/app_logo.png");
const EMPTY_HUB_PNG: &[u8] = include_bytes!("../assets/brand/empty_hub.png");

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
}

fn decoded_logo_handle() -> &'static image::Handle {
    static HANDLE: OnceLock<image::Handle> = OnceLock::new();
    HANDLE.get_or_init(|| {
        let img = ::image::load_from_memory(APP_LOGO_PNG)
            .expect("invalid app_logo.png")
            .into_rgba8();
        let (w, h) = img.dimensions();
        image::Handle::from_rgba(w, h, img.into_raw())
    })
}

fn decoded_empty_hub_handle() -> &'static image::Handle {
    static HANDLE: OnceLock<image::Handle> = OnceLock::new();
    HANDLE.get_or_init(|| {
        let img = ::image::load_from_memory(EMPTY_HUB_PNG)
            .expect("invalid empty_hub.png")
            .into_rgba8();
        let (w, h) = img.dimensions();
        image::Handle::from_rgba(w, h, img.into_raw())
    })
}

/// 将 Nano Banana 主 Logo 解码为 OS 窗口/任务栏原生图标
pub fn load_window_icon() -> Option<iced::window::Icon> {
    let img = ::image::load_from_memory(APP_LOGO_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    iced::window::icon::from_rgba(img.into_raw(), w, h).ok()
}

/// 侧边栏与欢迎区品牌 Logo 图片组件（Nano Banana 绘制，OnceLock 零重复解码）
pub fn app_logo_image<'a, M: 'a>(size: f32) -> Element<'a, M> {
    image(decoded_logo_handle().clone())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// 空状态 / 概览装饰插画组件（Nano Banana 绘制，OnceLock 零重复解码）
pub fn empty_hub_illustration<'a, M: 'a>(width: f32) -> Element<'a, M> {
    let height = width * 9.0 / 16.0;
    image(decoded_empty_hub_handle().clone())
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

/// 渲染极简矢量 UI 图标
pub fn ui_icon<'a, M: 'a>(icon: UiIcon, size: f32, color: Color) -> Element<'a, M> {
    let bytes = match icon {
        UiIcon::Globe => UI_GLOBE,
        UiIcon::Folder => UI_FOLDER,
        UiIcon::Grid => UI_GRID,
        UiIcon::History => UI_HISTORY,
        UiIcon::Refresh => UI_REFRESH,
        UiIcon::Plus => UI_PLUS,
        UiIcon::Copy => UI_COPY,
        UiIcon::Trash => UI_TRASH,
        UiIcon::Zap => UI_ZAP,
        UiIcon::Edit => UI_EDIT,
        UiIcon::External => UI_EXTERNAL,
        UiIcon::Sun => UI_SUN,
        UiIcon::Shield => UI_SHIELD,
        UiIcon::Check => UI_CHECK,
        UiIcon::X => UI_X,
        UiIcon::Power => UI_POWER,
    };

    svg(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_theme, _status| svg::Style { color: Some(color) })
        .into()
}

struct AgentVisualSpec {
    bytes: &'static [u8],
    /// None 表示保留官方全彩 SVG 原色；Some 表示单色官方矢量按品牌/主题色着墨
    tint: Option<Color>,
    /// 图标圆角徽标底色（柔和品牌微光底）
    badge_bg: Color,
    badge_border: Color,
}

fn agent_visual_spec(agent_id: &str, tokens: UiTokens, dimmed: bool) -> AgentVisualSpec {
    let mono_fg = if dimmed {
        tokens.text_muted
    } else if tokens.is_dark {
        Color::from_rgb8(241, 245, 249)
    } else {
        Color::from_rgb8(15, 23, 42)
    };

    match agent_id {
        "claude-code" => AgentVisualSpec {
            bytes: ICON_CLAUDE_CODE,
            tint: None,
            badge_bg: Color::from_rgba8(217, 119, 87, 0.14),
            badge_border: Color::from_rgba8(217, 119, 87, 0.35),
        },
        "claude-desktop" => AgentVisualSpec {
            bytes: ICON_CLAUDE_DESKTOP,
            tint: Some(if dimmed {
                tokens.text_muted
            } else {
                Color::from_rgb8(217, 119, 87)
            }),
            badge_bg: Color::from_rgba8(217, 119, 87, 0.14),
            badge_border: Color::from_rgba8(217, 119, 87, 0.32),
        },
        "codex" => AgentVisualSpec {
            bytes: ICON_CODEX,
            tint: Some(if dimmed {
                tokens.text_muted
            } else if tokens.is_dark {
                Color::from_rgb8(16, 185, 129)
            } else {
                Color::from_rgb8(13, 148, 104)
            }),
            badge_bg: Color::from_rgba8(16, 185, 129, 0.13),
            badge_border: Color::from_rgba8(16, 185, 129, 0.32),
        },
        "gemini-cli" => AgentVisualSpec {
            bytes: ICON_GEMINI_CLI,
            tint: None,
            badge_bg: Color::from_rgba8(66, 133, 244, 0.14),
            badge_border: Color::from_rgba8(99, 102, 241, 0.34),
        },
        "antigravity" => AgentVisualSpec {
            bytes: ICON_ANTIGRAVITY,
            tint: None,
            badge_bg: Color::from_rgba8(99, 102, 241, 0.14),
            badge_border: Color::from_rgba8(129, 140, 248, 0.35),
        },
        "cursor" => AgentVisualSpec {
            bytes: ICON_CURSOR,
            tint: Some(mono_fg),
            badge_bg: tokens.bg_elevated,
            badge_border: tokens.border_strong,
        },
        "copilot" => AgentVisualSpec {
            bytes: ICON_COPILOT,
            tint: Some(mono_fg),
            badge_bg: Color::from_rgba8(148, 163, 184, 0.14),
            badge_border: tokens.border_strong,
        },
        "vscode" => AgentVisualSpec {
            bytes: ICON_VSCODE,
            tint: None,
            badge_bg: Color::from_rgba8(0, 122, 204, 0.14),
            badge_border: Color::from_rgba8(0, 122, 204, 0.34),
        },
        "opencode" => AgentVisualSpec {
            bytes: ICON_OPENCODE,
            tint: Some(mono_fg),
            badge_bg: Color::from_rgba8(129, 140, 248, 0.13),
            badge_border: Color::from_rgba8(129, 140, 248, 0.30),
        },
        "windsurf" => AgentVisualSpec {
            bytes: ICON_WINDSURF,
            tint: Some(if dimmed {
                tokens.text_muted
            } else {
                Color::from_rgb8(9, 182, 162)
            }),
            badge_bg: Color::from_rgba8(9, 182, 162, 0.14),
            badge_border: Color::from_rgba8(9, 182, 162, 0.34),
        },
        "kiro" => AgentVisualSpec {
            bytes: ICON_KIRO,
            tint: Some(if dimmed {
                tokens.text_muted
            } else if tokens.is_dark {
                Color::from_rgb8(167, 139, 250)
            } else {
                Color::from_rgb8(124, 58, 237)
            }),
            badge_bg: Color::from_rgba8(144, 70, 255, 0.14),
            badge_border: Color::from_rgba8(144, 70, 255, 0.34),
        },
        "trae" => AgentVisualSpec {
            bytes: ICON_TRAE,
            tint: None,
            badge_bg: Color::from_rgba8(50, 240, 140, 0.12),
            badge_border: Color::from_rgba8(50, 240, 140, 0.30),
        },
        "cline-roo" => AgentVisualSpec {
            bytes: ICON_CLINE_ROO,
            tint: Some(if dimmed {
                tokens.text_muted
            } else {
                tokens.accent
            }),
            badge_bg: tokens.accent_soft,
            badge_border: tokens.accent_border,
        },
        "shared-agents" => AgentVisualSpec {
            bytes: ICON_SHARED_AGENTS,
            tint: Some(if dimmed {
                tokens.text_muted
            } else {
                tokens.brand_secondary
            }),
            badge_bg: tokens.brand_secondary_soft,
            badge_border: tokens.brand_secondary,
        },
        _ => AgentVisualSpec {
            bytes: ICON_CUSTOM_AGENT,
            tint: Some(if dimmed {
                tokens.text_muted
            } else {
                tokens.accent
            }),
            badge_bg: tokens.accent_soft,
            badge_border: tokens.accent_border,
        },
    }
}

/// 渲染带圆角品牌底托的真实 Agent 品牌图标（用于侧边栏、标题栏、矩阵表头、复制弹窗）
pub fn agent_brand_badge<'a, M: 'a>(
    agent_id: &str,
    tokens: UiTokens,
    box_size: f32,
    dimmed: bool,
) -> Element<'a, M> {
    let spec = agent_visual_spec(agent_id, tokens, dimmed);
    let glyph_size = (box_size * 0.62).max(12.0);
    let tint = spec.tint;
    let icon = svg(svg::Handle::from_memory(spec.bytes))
        .width(Length::Fixed(glyph_size))
        .height(Length::Fixed(glyph_size))
        .style(move |_theme, _status| svg::Style { color: tint });

    let bg = if dimmed {
        tokens.bg_surface
    } else {
        spec.badge_bg
    };
    let border_col = if dimmed {
        tokens.border
    } else {
        spec.badge_border
    };
    let radius = (box_size * 0.28).clamp(5.0, 10.0);

    container(icon)
        .width(Length::Fixed(box_size))
        .height(Length::Fixed(box_size))
        .center_x(Length::Fixed(box_size))
        .center_y(Length::Fixed(box_size))
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: border_col,
                width: 1.0,
                radius: radius.into(),
            },
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_pngs_and_all_agent_svgs_are_valid() {
        assert!(load_window_icon().is_some());
        let _ = decoded_logo_handle();
        let _ = decoded_empty_hub_handle();

        for svg_bytes in [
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
        ] {
            let text = std::str::from_utf8(svg_bytes).expect("SVG must be valid UTF-8");
            assert!(text.contains("<svg"), "missing <svg tag");
        }
    }
}
