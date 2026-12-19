use iced::theme::Palette;
use iced::widget::{
    button, container, horizontal_rule, rule, scrollable, text, text_editor, text_input, Space,
};
use iced::{font, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector};
use skills_manager_core::ThemePreference;

// === 字体层次（正文 + 粗体标题 + 技术等宽体） ===
#[cfg(target_os = "windows")]
pub const FONT_UI: Font = Font::with_name("Microsoft YaHei UI");

#[cfg(not(target_os = "windows"))]
pub const FONT_UI: Font = Font::DEFAULT;

#[cfg(target_os = "windows")]
pub const FONT_UI_BOLD: Font = Font {
    family: font::Family::Name("Microsoft YaHei UI"),
    weight: font::Weight::Bold,
    stretch: font::Stretch::Normal,
    style: font::Style::Normal,
};

#[cfg(not(target_os = "windows"))]
pub const FONT_UI_BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..Font::DEFAULT
};

#[cfg(target_os = "windows")]
pub const FONT_MONO: Font = Font::with_name("Consolas");

#[cfg(not(target_os = "windows"))]
pub const FONT_MONO: Font = Font::MONOSPACE;

/// 支持完整回退链的 UI 文本（防止韩/日/生僻字/符号在 Basic shaping 下出现方块乱码）
pub fn ui_text<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(content)
        .font(FONT_UI)
        .shaping(text::Shaping::Advanced)
}

/// 支持自动中文字体回退的等宽文本（ASCII/数字保持 Consolas，中文路径与符号自动无缝回退）
pub fn mono_text<'a>(content: impl text::IntoFragment<'a>) -> text::Text<'a> {
    text(content)
        .font(FONT_MONO)
        .shaping(text::Shaping::Advanced)
}

/// 将多行描述规整为单行并按字符数安全截断，保持卡片呼吸感与扫描节奏
pub fn truncate_single_line(raw: &str, max_chars: usize) -> String {
    let mut normalized = String::with_capacity(raw.len().min(max_chars * 4));
    let mut prev_ws = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                normalized.push(' ');
                prev_ws = true;
            }
        } else {
            normalized.push(ch);
            prev_ws = false;
        }
    }
    let trimmed = normalized.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// "Quiet Slate Workbench"（静墨工坊）克制中性设计令牌体系
/// 低饱和中性石墨/暖白层次 + 单色高对比主操作 + 克制钢蓝焦点色，告别荧光与刺眼色块
#[derive(Debug, Clone, Copy)]
pub struct UiTokens {
    pub is_dark: bool,
    // 层级表面
    pub bg_canvas: Color,
    pub bg_sidebar: Color,
    pub bg_surface: Color,
    pub bg_elevated: Color,
    pub bg_recessed: Color,
    pub bg_hover: Color,
    // 边框层次
    pub border: Color,
    pub border_subtle: Color,
    pub border_strong: Color,
    // 文字对比度层次
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    // 单色高对比主按钮令牌（简洁大方，无荧光发光）
    pub primary_bg: Color,
    pub primary_hover: Color,
    pub primary_fg: Color,
    // 克制强调色（仅用于输入框焦点与极简状态提示）
    pub accent: Color,
    pub accent_soft: Color,
    // 低饱和语义状态色
    pub success: Color,
    pub success_soft: Color,
    pub warning: Color,
    pub warning_soft: Color,
    pub danger: Color,
    pub danger_soft: Color,
    // 阴影
    pub shadow_color: Color,
}

impl UiTokens {
    /// Graphite Studio — 克制中性石墨暗色工作台
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(17, 18, 20),
            bg_sidebar: Color::from_rgb8(21, 22, 25),
            bg_surface: Color::from_rgb8(26, 28, 32),
            bg_elevated: Color::from_rgb8(35, 38, 44),
            bg_recessed: Color::from_rgb8(13, 14, 16),
            bg_hover: Color::from_rgb8(38, 41, 48),
            border: Color::from_rgb8(42, 45, 52),
            border_subtle: Color::from_rgb8(32, 35, 41),
            border_strong: Color::from_rgb8(60, 65, 75),
            text_primary: Color::from_rgb8(236, 238, 242),
            text_secondary: Color::from_rgb8(165, 171, 182),
            text_muted: Color::from_rgb8(130, 137, 150),
            primary_bg: Color::from_rgb8(232, 235, 240),
            primary_hover: Color::from_rgb8(246, 247, 250),
            primary_fg: Color::from_rgb8(18, 20, 24),
            accent: Color::from_rgb8(123, 160, 212),
            accent_soft: Color::from_rgba8(123, 160, 212, 0.11),
            success: Color::from_rgb8(105, 176, 142),
            success_soft: Color::from_rgba8(105, 176, 142, 0.10),
            warning: Color::from_rgb8(204, 161, 98),
            warning_soft: Color::from_rgba8(204, 161, 98, 0.10),
            danger: Color::from_rgb8(212, 114, 110),
            danger_soft: Color::from_rgba8(212, 114, 110, 0.10),
            shadow_color: Color::from_rgba8(0, 0, 0, 0.24),
        }
    }

    /// Alabaster Studio — 清爽纸感亮色工作台
    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color::from_rgb8(245, 246, 248),
            bg_sidebar: Color::from_rgb8(236, 238, 242),
            bg_surface: Color::from_rgb8(255, 255, 255),
            bg_elevated: Color::from_rgb8(240, 242, 246),
            bg_recessed: Color::from_rgb8(232, 235, 240),
            bg_hover: Color::from_rgb8(229, 232, 238),
            border: Color::from_rgb8(220, 224, 232),
            border_subtle: Color::from_rgb8(230, 233, 239),
            border_strong: Color::from_rgb8(194, 200, 212),
            text_primary: Color::from_rgb8(22, 24, 29),
            text_secondary: Color::from_rgb8(76, 83, 96),
            text_muted: Color::from_rgb8(106, 114, 128),
            primary_bg: Color::from_rgb8(24, 26, 32),
            primary_hover: Color::from_rgb8(43, 47, 56),
            primary_fg: Color::from_rgb8(250, 251, 252),
            accent: Color::from_rgb8(54, 94, 153),
            accent_soft: Color::from_rgba8(54, 94, 153, 0.08),
            success: Color::from_rgb8(45, 125, 89),
            success_soft: Color::from_rgba8(45, 125, 89, 0.09),
            warning: Color::from_rgb8(154, 107, 36),
            warning_soft: Color::from_rgba8(154, 107, 36, 0.09),
            danger: Color::from_rgb8(184, 66, 62),
            danger_soft: Color::from_rgba8(184, 66, 62, 0.09),
            shadow_color: Color::from_rgba8(15, 20, 30, 0.05),
        }
    }

    /// Midnight Indigo — 午夜深蓝工作台
    pub fn midnight_blue() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(14, 20, 32),
            bg_sidebar: Color::from_rgb8(18, 26, 41),
            bg_surface: Color::from_rgb8(24, 34, 52),
            bg_elevated: Color::from_rgb8(33, 47, 71),
            bg_recessed: Color::from_rgb8(11, 16, 26),
            bg_hover: Color::from_rgb8(36, 51, 77),
            border: Color::from_rgb8(43, 60, 88),
            border_subtle: Color::from_rgb8(32, 46, 69),
            border_strong: Color::from_rgb8(64, 88, 126),
            text_primary: Color::from_rgb8(234, 241, 252),
            text_secondary: Color::from_rgb8(166, 183, 208),
            text_muted: Color::from_rgb8(125, 145, 174),
            primary_bg: Color::from_rgb8(132, 184, 255),
            primary_hover: Color::from_rgb8(158, 200, 255),
            primary_fg: Color::from_rgb8(12, 20, 34),
            accent: Color::from_rgb8(124, 182, 255),
            accent_soft: Color::from_rgba8(124, 182, 255, 0.13),
            success: Color::from_rgb8(96, 198, 162),
            success_soft: Color::from_rgba8(96, 198, 162, 0.12),
            warning: Color::from_rgb8(232, 186, 108),
            warning_soft: Color::from_rgba8(232, 186, 108, 0.12),
            danger: Color::from_rgb8(235, 121, 124),
            danger_soft: Color::from_rgba8(235, 121, 124, 0.12),
            shadow_color: Color::from_rgba8(0, 0, 0, 0.28),
        }
    }

    /// Pine Forest — 苍松暗绿工作台
    pub fn forest() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(16, 22, 19),
            bg_sidebar: Color::from_rgb8(20, 28, 24),
            bg_surface: Color::from_rgb8(26, 36, 31),
            bg_elevated: Color::from_rgb8(35, 49, 42),
            bg_recessed: Color::from_rgb8(12, 17, 15),
            bg_hover: Color::from_rgb8(39, 54, 46),
            border: Color::from_rgb8(44, 60, 52),
            border_subtle: Color::from_rgb8(33, 45, 39),
            border_strong: Color::from_rgb8(66, 89, 77),
            text_primary: Color::from_rgb8(232, 242, 236),
            text_secondary: Color::from_rgb8(164, 184, 173),
            text_muted: Color::from_rgb8(126, 148, 136),
            primary_bg: Color::from_rgb8(122, 204, 162),
            primary_hover: Color::from_rgb8(146, 218, 180),
            primary_fg: Color::from_rgb8(14, 24, 19),
            accent: Color::from_rgb8(116, 198, 157),
            accent_soft: Color::from_rgba8(116, 198, 157, 0.13),
            success: Color::from_rgb8(116, 204, 154),
            success_soft: Color::from_rgba8(116, 204, 154, 0.12),
            warning: Color::from_rgb8(224, 184, 110),
            warning_soft: Color::from_rgba8(224, 184, 110, 0.12),
            danger: Color::from_rgb8(228, 122, 118),
            danger_soft: Color::from_rgba8(228, 122, 118, 0.12),
            shadow_color: Color::from_rgba8(0, 0, 0, 0.26),
        }
    }

    /// Amber Espresso — 琥珀暖夜工作台
    pub fn amber() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(23, 19, 16),
            bg_sidebar: Color::from_rgb8(29, 24, 20),
            bg_surface: Color::from_rgb8(36, 30, 25),
            bg_elevated: Color::from_rgb8(48, 40, 33),
            bg_recessed: Color::from_rgb8(18, 15, 13),
            bg_hover: Color::from_rgb8(53, 44, 37),
            border: Color::from_rgb8(61, 51, 43),
            border_subtle: Color::from_rgb8(47, 39, 33),
            border_strong: Color::from_rgb8(88, 74, 62),
            text_primary: Color::from_rgb8(244, 236, 226),
            text_secondary: Color::from_rgb8(189, 174, 158),
            text_muted: Color::from_rgb8(148, 134, 119),
            primary_bg: Color::from_rgb8(235, 180, 110),
            primary_hover: Color::from_rgb8(244, 196, 134),
            primary_fg: Color::from_rgb8(28, 21, 15),
            accent: Color::from_rgb8(228, 170, 98),
            accent_soft: Color::from_rgba8(228, 170, 98, 0.13),
            success: Color::from_rgb8(130, 190, 138),
            success_soft: Color::from_rgba8(130, 190, 138, 0.12),
            warning: Color::from_rgb8(235, 184, 102),
            warning_soft: Color::from_rgba8(235, 184, 102, 0.12),
            danger: Color::from_rgb8(228, 120, 112),
            danger_soft: Color::from_rgba8(228, 120, 112, 0.12),
            shadow_color: Color::from_rgba8(0, 0, 0, 0.28),
        }
    }

    /// Violet Dusk — 紫罗兰夜工作台
    pub fn violet() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(20, 18, 30),
            bg_sidebar: Color::from_rgb8(25, 23, 38),
            bg_surface: Color::from_rgb8(32, 30, 48),
            bg_elevated: Color::from_rgb8(44, 41, 66),
            bg_recessed: Color::from_rgb8(15, 14, 24),
            bg_hover: Color::from_rgb8(49, 46, 74),
            border: Color::from_rgb8(54, 50, 78),
            border_subtle: Color::from_rgb8(40, 38, 60),
            border_strong: Color::from_rgb8(80, 75, 114),
            text_primary: Color::from_rgb8(239, 237, 250),
            text_secondary: Color::from_rgb8(177, 173, 204),
            text_muted: Color::from_rgb8(138, 134, 168),
            primary_bg: Color::from_rgb8(178, 162, 255),
            primary_hover: Color::from_rgb8(196, 184, 255),
            primary_fg: Color::from_rgb8(22, 18, 36),
            accent: Color::from_rgb8(168, 152, 252),
            accent_soft: Color::from_rgba8(168, 152, 252, 0.14),
            success: Color::from_rgb8(110, 198, 166),
            success_soft: Color::from_rgba8(110, 198, 166, 0.12),
            warning: Color::from_rgb8(234, 188, 118),
            warning_soft: Color::from_rgba8(234, 188, 118, 0.12),
            danger: Color::from_rgb8(238, 124, 144),
            danger_soft: Color::from_rgba8(238, 124, 144, 0.12),
            shadow_color: Color::from_rgba8(0, 0, 0, 0.28),
        }
    }

    /// Warm Paper — 羊皮暖白工作台
    pub fn warm_paper() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color::from_rgb8(246, 241, 232),
            bg_sidebar: Color::from_rgb8(238, 232, 220),
            bg_surface: Color::from_rgb8(255, 252, 246),
            bg_elevated: Color::from_rgb8(242, 236, 225),
            bg_recessed: Color::from_rgb8(233, 226, 213),
            bg_hover: Color::from_rgb8(232, 224, 210),
            border: Color::from_rgb8(221, 212, 197),
            border_subtle: Color::from_rgb8(231, 223, 210),
            border_strong: Color::from_rgb8(192, 181, 162),
            text_primary: Color::from_rgb8(42, 35, 28),
            text_secondary: Color::from_rgb8(98, 86, 73),
            text_muted: Color::from_rgb8(132, 119, 104),
            primary_bg: Color::from_rgb8(48, 39, 31),
            primary_hover: Color::from_rgb8(71, 59, 48),
            primary_fg: Color::from_rgb8(252, 249, 243),
            accent: Color::from_rgb8(164, 104, 48),
            accent_soft: Color::from_rgba8(164, 104, 48, 0.10),
            success: Color::from_rgb8(52, 128, 88),
            success_soft: Color::from_rgba8(52, 128, 88, 0.10),
            warning: Color::from_rgb8(166, 112, 34),
            warning_soft: Color::from_rgba8(166, 112, 34, 0.10),
            danger: Color::from_rgb8(186, 68, 62),
            danger_soft: Color::from_rgba8(186, 68, 62, 0.10),
            shadow_color: Color::from_rgba8(35, 25, 15, 0.06),
        }
    }

    /// Mint Breeze — 清岚薄荷亮色工作台
    pub fn mint_light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color::from_rgb8(238, 245, 242),
            bg_sidebar: Color::from_rgb8(228, 238, 234),
            bg_surface: Color::from_rgb8(253, 255, 254),
            bg_elevated: Color::from_rgb8(231, 241, 237),
            bg_recessed: Color::from_rgb8(222, 234, 229),
            bg_hover: Color::from_rgb8(218, 231, 226),
            border: Color::from_rgb8(204, 220, 214),
            border_subtle: Color::from_rgb8(218, 231, 226),
            border_strong: Color::from_rgb8(170, 194, 185),
            text_primary: Color::from_rgb8(20, 36, 31),
            text_secondary: Color::from_rgb8(66, 92, 84),
            text_muted: Color::from_rgb8(100, 124, 116),
            primary_bg: Color::from_rgb8(24, 62, 52),
            primary_hover: Color::from_rgb8(34, 84, 71),
            primary_fg: Color::from_rgb8(246, 252, 250),
            accent: Color::from_rgb8(28, 126, 108),
            accent_soft: Color::from_rgba8(28, 126, 108, 0.10),
            success: Color::from_rgb8(36, 128, 88),
            success_soft: Color::from_rgba8(36, 128, 88, 0.10),
            warning: Color::from_rgb8(164, 112, 36),
            warning_soft: Color::from_rgba8(164, 112, 36, 0.10),
            danger: Color::from_rgb8(186, 68, 66),
            danger_soft: Color::from_rgba8(186, 68, 66, 0.10),
            shadow_color: Color::from_rgba8(15, 35, 30, 0.05),
        }
    }

    pub fn resolve(pref: ThemePreference) -> Self {
        match pref {
            ThemePreference::Dark => Self::dark(),
            ThemePreference::Light => Self::light(),
            ThemePreference::MidnightBlue => Self::midnight_blue(),
            ThemePreference::Forest => Self::forest(),
            ThemePreference::Amber => Self::amber(),
            ThemePreference::Violet => Self::violet(),
            ThemePreference::WarmPaper => Self::warm_paper(),
            ThemePreference::MintLight => Self::mint_light(),
            ThemePreference::System => {
                if detect_system_prefers_light() {
                    Self::light()
                } else {
                    Self::dark()
                }
            }
        }
    }

    pub fn iced_theme(self) -> Theme {
        let name = if self.is_dark {
            "Quiet Slate Dark"
        } else {
            "Alabaster Light"
        };
        Theme::custom(
            name.to_string(),
            Palette {
                background: self.bg_canvas,
                text: self.text_primary,
                primary: self.accent,
                success: self.success,
                danger: self.danger,
            },
        )
    }
}

/// 检测操作系统当前偏好是否为浅色模式（结果通过 OnceLock 缓存，避免渲染帧重复查询）
fn detect_system_prefers_light() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(query_os_prefers_light)
}

#[cfg(windows)]
fn query_os_prefers_light() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            parse_windows_light_theme_output(&stdout).unwrap_or(false)
        }
        _ => false,
    }
}

#[cfg(target_os = "macos")]
fn query_os_prefers_light() -> bool {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output();
    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            !stdout.to_ascii_lowercase().contains("dark")
        }
        // macOS 在浅色模式下不存在 AppleInterfaceStyle 键，命令返回非零
        Ok(_) => true,
        Err(_) => false,
    }
}

#[cfg(all(not(windows), not(target_os = "macos")))]
fn query_os_prefers_light() -> bool {
    let output = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output();
    if let Ok(out) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            if stdout.contains("prefer-dark") {
                return false;
            }
            if stdout.contains("prefer-light") || stdout.contains("default") {
                return true;
            }
        }
    }
    false
}

#[cfg(any(windows, test))]
fn parse_windows_light_theme_output(stdout: &str) -> Option<bool> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.to_ascii_lowercase().contains("appsuselighttheme") {
            let last = trimmed.split_whitespace().last()?;
            if let Some(hex_str) = last
                .strip_prefix("0x")
                .or_else(|| last.strip_prefix("0X"))
            {
                if let Ok(val) = u32::from_str_radix(hex_str, 16) {
                    return Some(val != 0);
                }
            } else if let Ok(val) = last.parse::<u32>() {
                return Some(val != 0);
            }
        }
    }
    None
}

/// 极细分割线
pub fn divider<'a, M: 'a>(tokens: UiTokens) -> Element<'a, M> {
    horizontal_rule(1)
        .style(move |_| rule::Style {
            color: tokens.border_subtle,
            width: 1,
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
        })
        .into()
}

/// 统一的柔和区块小标题 / 表单标签
pub fn section_eyebrow<'a, M: 'a>(label: &'a str, tokens: UiTokens) -> Element<'a, M> {
    text(label)
        .size(11)
        .font(FONT_UI_BOLD)
        .color(tokens.text_muted)
        .into()
}

/// 统一的克制实心复选框（选中为单色高对比底 + 清晰对勾；未选中为精致线框）
pub fn checkbox_indicator<'a, M: 'a>(
    tokens: UiTokens,
    checked: bool,
    check_icon: Element<'a, M>,
) -> Element<'a, M> {
    container(if checked {
        check_icon
    } else {
        Space::with_width(Length::Fixed(11.0)).into()
    })
    .width(Length::Fixed(17.0))
    .height(Length::Fixed(17.0))
    .center_x(Length::Fixed(17.0))
    .center_y(Length::Fixed(17.0))
    .style(move |_| container::Style {
        background: Some(Background::Color(if checked {
            tokens.primary_bg
        } else {
            tokens.bg_recessed
        })),
        border: Border {
            color: if checked {
                tokens.primary_bg
            } else {
                tokens.border_strong
            },
            width: 1.0,
            radius: 4.5.into(),
        },
        ..Default::default()
    })
    .into()
}

/// 现代胶囊式拨动开关（支持 0.0..=1.0 平滑位移与色彩过渡）
pub fn animated_pill_switch<'a, M: 'a>(tokens: UiTokens, progress: f32) -> Element<'a, M> {
    let p = progress.clamp(0.0, 1.0);
    let thumb_color = crate::anim::lerp_color(tokens.text_secondary, tokens.primary_fg, p);
    let track_bg = crate::anim::lerp_color(tokens.bg_recessed, tokens.accent, p);
    let track_border = crate::anim::lerp_color(tokens.border_strong, tokens.accent, p);

    let thumb = container(Space::with_width(Length::Fixed(14.0)))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(thumb_color)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        });

    let left_offset = 16.0 * p;
    let inner = iced::widget::row![
        Space::with_width(Length::Fixed(left_offset)),
        thumb,
        Space::with_width(Length::Fill),
    ]
    .align_y(iced::Alignment::Center);

    container(inner)
        .width(Length::Fixed(38.0))
        .height(Length::Fixed(22.0))
        .padding([3, 4])
        .center_y(Length::Fixed(22.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(track_bg)),
            border: Border {
                color: track_border,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        })
        .into()
}

/// 现代胶囊式拨动开关（静态布尔快捷入口）
#[allow(dead_code)]
pub fn pill_switch<'a, M: 'a>(tokens: UiTokens, checked: bool) -> Element<'a, M> {
    animated_pill_switch(tokens, if checked { 1.0 } else { 0.0 })
}

/// 克制的 2px 不定长扫光活动条（用于后台同步/更新/首次扫描加载提示）
pub fn activity_bar<'a, M: 'a>(tokens: UiTokens, phase: f32, color: Color) -> Element<'a, M> {
    let p = phase.rem_euclid(1.0);
    // 扫光段平滑从左滑出到右，中段微幅伸展
    let span = 0.24 + 0.12 * (p * std::f32::consts::PI).sin();
    let start = (-span + p * (1.0 + span)).clamp(0.0, 1.0);
    let end = (start + span).clamp(start, 1.0);

    let left = (start * 1000.0).round() as u16;
    let active = ((end - start) * 1000.0).round().max(1.0) as u16;
    let right = 1000u16.saturating_sub(left.saturating_add(active));

    let mut bar = iced::widget::row![].width(Length::Fill).height(Length::Fixed(2.0));
    if left > 0 {
        bar = bar.push(Space::with_width(Length::FillPortion(left)));
    }
    bar = bar.push(
        container(Space::with_width(Length::Fill))
            .width(Length::FillPortion(active))
            .height(Length::Fixed(2.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(color)),
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: 999.0.into(),
                },
                ..Default::default()
            }),
    );
    if right > 0 {
        bar = bar.push(Space::with_width(Length::FillPortion(right)));
    }

    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(2.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.border_subtle)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        })
        .into()
}

/// 2px 倒计时细线（用于成功状态条自动收起时的视觉反馈）
pub fn countdown_hairline<'a, M: 'a>(
    tokens: UiTokens,
    remaining_fraction: f32,
    color: Color,
) -> Element<'a, M> {
    let frac = remaining_fraction.clamp(0.0, 1.0);
    let filled = (frac * 1000.0).round() as u16;
    let empty = 1000u16.saturating_sub(filled);

    let mut bar = iced::widget::row![].width(Length::Fill).height(Length::Fixed(2.0));
    if filled > 0 {
        let soft = Color {
            a: (color.a * 0.65).clamp(0.15, 1.0),
            ..color
        };
        bar = bar.push(
            container(Space::with_width(Length::Fill))
                .width(Length::FillPortion(filled))
                .height(Length::Fixed(2.0))
                .style(move |_| container::Style {
                    background: Some(Background::Color(soft)),
                    border: Border {
                        color: Color::TRANSPARENT,
                        width: 0.0,
                        radius: 999.0.into(),
                    },
                    ..Default::default()
                }),
        );
    }
    if empty > 0 {
        bar = bar.push(Space::with_width(Length::FillPortion(empty)));
    }

    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(2.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(Color {
                a: 0.25,
                ..tokens.border_subtle
            })),
            ..Default::default()
        })
        .into()
}

/// 轻柔呼吸状态圆点（用于后台更新/探测等运行中状态）
pub fn pulsing_dot<'a, M: 'a>(color: Color, phase: f32) -> Element<'a, M> {
    let wave = 0.5 - 0.5 * (phase.rem_euclid(1.0) * std::f32::consts::TAU).cos();
    let dot_color = Color {
        a: (0.38 + 0.62 * wave).clamp(0.2, 1.0),
        ..color
    };
    container(Space::with_width(Length::Fixed(7.0)))
        .width(Length::Fixed(7.0))
        .height(Length::Fixed(7.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(dot_color)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        })
        .into()
}

/// 简洁数字统计芯片（等宽数字 + 克制标签）
pub fn kpi_chip<'a, M: 'a>(
    value: String,
    label: &'a str,
    value_color: Color,
    tokens: UiTokens,
) -> Element<'a, M> {
    container(
        iced::widget::row![
            mono_text(value).size(12).color(value_color),
            text(label).size(11).color(tokens.text_muted),
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center),
    )
    .padding([3, 9])
    .style(move |_| container::Style {
        background: Some(Background::Color(tokens.bg_recessed)),
        border: Border {
            color: tokens.border_subtle,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    })
    .into()
}

pub fn sidebar_style(tokens: UiTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(tokens.bg_sidebar)),
        border: Border {
            color: tokens.border_subtle,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

pub fn surface_card_style(tokens: UiTokens, selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if selected {
            tokens.bg_elevated
        } else {
            tokens.bg_surface
        })),
        border: Border {
            color: if selected {
                tokens.border_strong
            } else {
                tokens.border
            },
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: if tokens.is_dark {
            Shadow::default()
        } else {
            Shadow {
                color: tokens.shadow_color,
                offset: Vector::new(0.0, 1.0),
                blur_radius: 4.0,
            }
        },
        ..Default::default()
    }
}

pub fn hero_panel_style(tokens: UiTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(tokens.bg_surface)),
        border: Border {
            color: tokens.border,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: if tokens.is_dark {
            Shadow::default()
        } else {
            Shadow {
                color: tokens.shadow_color,
                offset: Vector::new(0.0, 1.5),
                blur_radius: 6.0,
            }
        },
        ..Default::default()
    }
}

pub fn modal_card_style(tokens: UiTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(tokens.bg_surface)),
        border: Border {
            color: tokens.border_strong,
            width: 1.0,
            radius: 14.0.into(),
        },
        shadow: Shadow {
            color: if tokens.is_dark {
                Color::from_rgba8(0, 0, 0, 0.58)
            } else {
                Color::from_rgba8(15, 20, 30, 0.14)
            },
            offset: Vector::new(0.0, 14.0),
            blur_radius: 36.0,
        },
        ..Default::default()
    }
}

pub fn list_well_style(tokens: UiTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(tokens.bg_recessed)),
        border: Border {
            color: tokens.border_subtle,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn recessed_track_style(tokens: UiTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(tokens.bg_recessed)),
        border: Border {
            color: tokens.border_subtle,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn drawer_style(tokens: UiTokens) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(tokens.bg_sidebar)),
        border: Border {
            color: tokens.border,
            width: 1.0,
            radius: 0.0.into(),
        },
        shadow: Shadow {
            color: tokens.shadow_color,
            offset: Vector::new(-4.0, 0.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, fg: Color) -> impl Fn(&Theme) -> container::Style {
    let border_col = Color { a: 0.22, ..fg };
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_col,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill_badge_style(bg: Color, fg: Color) -> impl Fn(&Theme) -> container::Style {
    let border_col = Color { a: 0.18, ..fg };
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_col,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

/// 侧边栏与行内可点击项风格（克制中性高亮，无荧光底框）
pub fn nav_button_style(
    tokens: UiTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if active {
            tokens.bg_elevated
        } else if hovered {
            tokens.bg_hover
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active || hovered {
                tokens.text_primary
            } else {
                tokens.text_secondary
            },
            border: Border {
                color: if active {
                    tokens.border_strong
                } else {
                    Color::TRANSPARENT
                },
                width: if active { 1.0 } else { 0.0 },
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

/// 弹窗列表可选候选项卡片样式
pub fn selectable_row_style(
    tokens: UiTokens,
    checked: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if checked {
            tokens.bg_elevated
        } else if hovered {
            tokens.bg_hover
        } else {
            tokens.bg_surface
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: tokens.text_primary,
            border: Border {
                color: if checked || hovered {
                    tokens.border_strong
                } else {
                    tokens.border_subtle
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn segmented_button_style(
    tokens: UiTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if active {
            tokens.bg_elevated
        } else if hovered {
            tokens.bg_hover
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                tokens.text_primary
            } else if hovered {
                tokens.text_secondary
            } else {
                tokens.text_muted
            },
            border: Border {
                color: if active {
                    tokens.border_strong
                } else {
                    Color::TRANSPARENT
                },
                width: if active { 1.0 } else { 0.0 },
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

/// 通用简洁中性按钮（列表行内动作、工具栏次级操作、筛选开关）
pub fn subtle_button_style(
    tokens: UiTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let disabled = matches!(status, button::Status::Disabled);
        let bg = if disabled {
            tokens.bg_recessed
        } else if active {
            tokens.bg_elevated
        } else if hovered {
            tokens.bg_hover
        } else {
            tokens.bg_surface
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if disabled {
                tokens.text_muted
            } else if active || hovered {
                tokens.text_primary
            } else {
                tokens.text_secondary
            },
            border: Border {
                color: if disabled {
                    tokens.border_subtle
                } else if active || hovered {
                    tokens.border_strong
                } else {
                    tokens.border
                },
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

/// 轻量化内联快捷按钮（全选 / 取消全选 / 弹窗关闭）
pub fn ghost_action_button_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let disabled = matches!(status, button::Status::Disabled);
        button::Style {
            background: Some(Background::Color(if hovered && !disabled {
                tokens.bg_hover
            } else {
                Color::TRANSPARENT
            })),
            text_color: if disabled {
                Color {
                    a: 0.45,
                    ..tokens.text_muted
                }
            } else if hovered {
                tokens.text_primary
            } else {
                tokens.text_secondary
            },
            border: Border {
                color: if hovered && !disabled {
                    tokens.border
                } else {
                    tokens.border_subtle
                },
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

/// 简洁大方的高对比单色主操作按钮（无荧光橙、无彩色光晕）
pub fn primary_button_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => tokens.primary_hover,
            button::Status::Disabled => tokens.bg_elevated,
            _ => tokens.primary_bg,
        };
        let text_color = match status {
            button::Status::Disabled => tokens.text_muted,
            _ => tokens.primary_fg,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: match status {
                    button::Status::Disabled => tokens.border,
                    button::Status::Hovered => tokens.primary_hover,
                    _ => tokens.primary_bg,
                },
                width: 1.0,
                radius: 7.0.into(),
            },
            shadow: Shadow::default(),
        }
    }
}

/// 列表行内危险图标按钮（常态与中性按钮保持静谧统一，仅在悬停时柔和显现警示红）
pub fn ghost_danger_button_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hovered {
                tokens.danger_soft
            } else {
                tokens.bg_surface
            })),
            text_color: if hovered {
                tokens.danger
            } else {
                tokens.text_muted
            },
            border: Border {
                color: if hovered {
                    Color {
                        a: 0.45,
                        ..tokens.danger
                    }
                } else {
                    tokens.border
                },
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

/// 明确破坏性确认按钮（用于删除确认弹窗等单一危险动作）
pub fn danger_button_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hovered {
                tokens.danger
            } else {
                tokens.danger_soft
            })),
            text_color: if hovered {
                Color::from_rgb8(252, 252, 252)
            } else {
                tokens.danger
            },
            border: Border {
                color: if hovered {
                    tokens.danger
                } else {
                    Color {
                        a: 0.30,
                        ..tokens.danger
                    }
                },
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

/// 克制状态单元格按钮（用于跨 Agent 矩阵已启用/有差异单元格，低饱和不刺眼）
pub fn status_pill_button_style(
    fg: Color,
    bg_soft: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let hover_bg = Color {
            a: (bg_soft.a * 2.0).min(0.24),
            ..fg
        };
        button::Style {
            background: Some(Background::Color(if hovered { hover_bg } else { bg_soft })),
            text_color: fg,
            border: Border {
                color: Color {
                    a: if hovered { 0.48 } else { 0.20 },
                    ..fg
                },
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn modern_input_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused);
        let hovered = matches!(status, text_input::Status::Hovered);
        text_input::Style {
            background: Background::Color(tokens.bg_recessed),
            border: Border {
                color: if focused {
                    tokens.accent
                } else if hovered {
                    tokens.border_strong
                } else {
                    tokens.border
                },
                width: if focused { 1.5 } else { 1.0 },
                radius: 8.0.into(),
            },
            icon: tokens.text_muted,
            placeholder: tokens.text_muted,
            value: tokens.text_primary,
            selection: tokens.accent_soft,
        }
    }
}

pub fn modern_editor_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_, status| {
        let focused = matches!(status, text_editor::Status::Focused);
        let hovered = matches!(status, text_editor::Status::Hovered);
        text_editor::Style {
            background: Background::Color(tokens.bg_recessed),
            border: Border {
                color: if focused {
                    tokens.accent
                } else if hovered {
                    tokens.border_strong
                } else {
                    tokens.border
                },
                width: if focused { 1.5 } else { 1.0 },
                radius: 8.0.into(),
            },
            icon: tokens.text_muted,
            placeholder: tokens.text_muted,
            value: tokens.text_primary,
            selection: tokens.accent_soft,
        }
    }
}

pub fn thin_scrollable_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut style = scrollable::default(theme, status);
        let rail_scroller = Color {
            a: if matches!(status, scrollable::Status::Active) {
                0.28
            } else {
                0.56
            },
            ..tokens.border_strong
        };
        style.vertical_rail.background = None;
        style.vertical_rail.border = Border::default();
        style.vertical_rail.scroller.color = rail_scroller;
        style.vertical_rail.scroller.border = Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        };
        style.horizontal_rail.background = None;
        style.horizontal_rail.border = Border::default();
        style.horizontal_rail.scroller.color = rail_scroller;
        style.horizontal_rail.scroller.border = Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 999.0.into(),
        };
        style
    }
}

#[cfg(test)]
mod theme_tests {
    use super::parse_windows_light_theme_output;

    #[test]
    fn parses_windows_apps_use_light_theme_registry_output() {
        let light = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\r\n    AppsUseLightTheme    REG_DWORD    0x1\r\n";
        let dark = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\r\n    AppsUseLightTheme    REG_DWORD    0x0\r\n";
        assert_eq!(parse_windows_light_theme_output(light), Some(true));
        assert_eq!(parse_windows_light_theme_output(dark), Some(false));
        assert_eq!(parse_windows_light_theme_output("ERROR: not found"), None);
    }
}
