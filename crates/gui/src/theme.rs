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

    pub fn resolve(pref: ThemePreference) -> Self {
        match pref {
            ThemePreference::Dark => Self::dark(),
            ThemePreference::Light => Self::light(),
            ThemePreference::System => {
                if matches!(Theme::default(), Theme::Light) {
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
                color: if checked {
                    tokens.border_strong
                } else if hovered {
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
