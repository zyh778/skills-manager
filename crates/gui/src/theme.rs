use iced::theme::Palette;
use iced::widget::{button, container, horizontal_rule, rule, scrollable, text, text_editor, text_input, Space};
use iced::{font, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector};
use skills_manager_core::ThemePreference;

// === 字体层次（正文 + 粗体标题 + 技术等宽体） ===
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

/// "Ink & Ember Workbench"（墨韵与炽炭）三层现代设计令牌体系
/// 温暖黑曜石 / 暖纸张基底 + 炽炭橙主强调 + 矿石青辅助强调，告别千篇一律的冷蓝灰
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
    // 品牌与语义色
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_fg: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub brand_secondary: Color,
    pub brand_secondary_soft: Color,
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
    /// Sumi Obsidian — 温润黑曜石暗色工作台
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(17, 16, 14),
            bg_sidebar: Color::from_rgb8(22, 20, 17),
            bg_surface: Color::from_rgb8(29, 26, 22),
            bg_elevated: Color::from_rgb8(38, 34, 29),
            bg_recessed: Color::from_rgb8(14, 13, 11),
            bg_hover: Color::from_rgb8(44, 39, 33),
            border: Color::from_rgb8(50, 45, 38),
            border_subtle: Color::from_rgb8(36, 32, 27),
            border_strong: Color::from_rgb8(74, 66, 56),
            text_primary: Color::from_rgb8(243, 239, 230),
            text_secondary: Color::from_rgb8(184, 175, 160),
            text_muted: Color::from_rgb8(126, 118, 106),
            accent: Color::from_rgb8(240, 116, 56),
            accent_hover: Color::from_rgb8(250, 138, 82),
            accent_fg: Color::from_rgb8(20, 16, 13),
            accent_soft: Color::from_rgba8(240, 116, 56, 0.14),
            accent_border: Color::from_rgba8(240, 116, 56, 0.42),
            brand_secondary: Color::from_rgb8(84, 179, 157),
            brand_secondary_soft: Color::from_rgba8(84, 179, 157, 0.14),
            success: Color::from_rgb8(84, 179, 157),
            success_soft: Color::from_rgba8(84, 179, 157, 0.13),
            warning: Color::from_rgb8(229, 169, 60),
            warning_soft: Color::from_rgba8(229, 169, 60, 0.14),
            danger: Color::from_rgb8(224, 93, 86),
            danger_soft: Color::from_rgba8(224, 93, 86, 0.14),
            shadow_color: Color::from_rgba8(0, 0, 0, 0.42),
        }
    }

    /// Warm Vellum Studio — 暖棉纸亮色工坊
    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color::from_rgb8(244, 240, 232),
            bg_sidebar: Color::from_rgb8(235, 229, 218),
            bg_surface: Color::from_rgb8(252, 250, 245),
            bg_elevated: Color::from_rgb8(255, 254, 250),
            bg_recessed: Color::from_rgb8(228, 221, 209),
            bg_hover: Color::from_rgb8(232, 225, 213),
            border: Color::from_rgb8(214, 205, 190),
            border_subtle: Color::from_rgb8(225, 218, 205),
            border_strong: Color::from_rgb8(184, 173, 155),
            text_primary: Color::from_rgb8(28, 25, 21),
            text_secondary: Color::from_rgb8(84, 77, 67),
            text_muted: Color::from_rgb8(133, 124, 110),
            accent: Color::from_rgb8(209, 83, 30),
            accent_hover: Color::from_rgb8(186, 70, 22),
            accent_fg: Color::from_rgb8(255, 252, 247),
            accent_soft: Color::from_rgba8(209, 83, 30, 0.11),
            accent_border: Color::from_rgba8(209, 83, 30, 0.34),
            brand_secondary: Color::from_rgb8(42, 140, 120),
            brand_secondary_soft: Color::from_rgba8(42, 140, 120, 0.11),
            success: Color::from_rgb8(42, 140, 120),
            success_soft: Color::from_rgba8(42, 140, 120, 0.11),
            warning: Color::from_rgb8(184, 125, 20),
            warning_soft: Color::from_rgba8(184, 125, 20, 0.12),
            danger: Color::from_rgb8(198, 63, 56),
            danger_soft: Color::from_rgba8(198, 63, 56, 0.11),
            shadow_color: Color::from_rgba8(28, 25, 21, 0.08),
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
            "Ink & Ember Dark"
        } else {
            "Warm Vellum Light"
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

/// 极细暖色调分割线（替代 Iced 默认生硬灰线）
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

/// 统一的柔和区块小标题
pub fn section_eyebrow<'a, M: 'a>(label: &'a str, tokens: UiTokens) -> Element<'a, M> {
    text(label)
        .size(11)
        .font(FONT_UI_BOLD)
        .color(tokens.text_muted)
        .into()
}

/// 统一的实心触感复选框（选中为炽炭橙实底 + 高对比度对勾；未选中为凹槽线框）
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
    .width(Length::Fixed(18.0))
    .height(Length::Fixed(18.0))
    .center_x(Length::Fixed(18.0))
    .center_y(Length::Fixed(18.0))
    .style(move |_| container::Style {
        background: Some(Background::Color(if checked {
            tokens.accent
        } else {
            tokens.bg_recessed
        })),
        border: Border {
            color: if checked {
                tokens.accent
            } else {
                tokens.border_strong
            },
            width: 1.0,
            radius: 5.0.into(),
        },
        ..Default::default()
    })
    .into()
}

/// 精密仪器风格 KPI 遥测标签（等宽数字 + 说明）
pub fn kpi_chip<'a, M: 'a>(
    value: String,
    label: &'a str,
    value_color: Color,
    tokens: UiTokens,
) -> Element<'a, M> {
    container(
        iced::widget::row![
            text(value).size(12).font(FONT_MONO).color(value_color),
            text(label).size(11).color(tokens.text_muted),
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center),
    )
    .padding([4, 9])
    .style(move |_| container::Style {
        background: Some(Background::Color(tokens.bg_recessed)),
        border: Border {
            color: tokens.border_subtle,
            width: 1.0,
            radius: 7.0.into(),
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
                tokens.accent_border
            } else {
                tokens.border
            },
            width: if selected { 1.5 } else { 1.0 },
            radius: 11.0.into(),
        },
        shadow: Shadow {
            color: tokens.shadow_color,
            offset: Vector::new(0.0, if selected { 3.0 } else { 1.5 }),
            blur_radius: if selected { 14.0 } else { 6.0 },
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
            radius: 13.0.into(),
        },
        shadow: Shadow {
            color: tokens.shadow_color,
            offset: Vector::new(0.0, 2.0),
            blur_radius: 12.0,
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
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: if tokens.is_dark {
                Color::from_rgba8(0, 0, 0, 0.68)
            } else {
                Color::from_rgba8(28, 25, 21, 0.18)
            },
            offset: Vector::new(0.0, 16.0),
            blur_radius: 42.0,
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
            radius: 11.0.into(),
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
            radius: 9.0.into(),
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
            blur_radius: 20.0,
        },
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, fg: Color) -> impl Fn(&Theme) -> container::Style {
    let border_col = Color { a: 0.30, ..fg };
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
    let border_col = Color { a: 0.24, ..fg };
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

/// 侧边栏与行内可点击项风格
pub fn nav_button_style(
    tokens: UiTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if active {
            tokens.accent_soft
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
                    tokens.accent_border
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

/// 弹窗列表可选候选项卡片样式（清晰区分未选/悬停/已选）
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
                    tokens.accent_border
                } else if hovered {
                    tokens.border_strong
                } else {
                    tokens.border_subtle
                },
                width: 1.0,
                radius: 9.0.into(),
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
                radius: 7.0.into(),
            },
            ..Default::default()
        }
    }
}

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
            tokens.accent_soft
        } else if hovered {
            tokens.bg_hover
        } else {
            tokens.bg_surface
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if disabled {
                tokens.text_muted
            } else if active {
                tokens.accent
            } else if hovered {
                tokens.text_primary
            } else {
                tokens.text_secondary
            },
            border: Border {
                color: if disabled {
                    tokens.border_subtle
                } else if active {
                    tokens.accent_border
                } else if hovered {
                    tokens.border_strong
                } else {
                    tokens.border
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

/// 轻量化内联快捷按钮（全选 / 取消全选等次级控制，不与主操作争抢视觉焦点）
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
                tokens.accent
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

pub fn primary_button_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => tokens.accent_hover,
            button::Status::Disabled => tokens.bg_elevated,
            _ => tokens.accent,
        };
        let text_color = match status {
            button::Status::Disabled => tokens.text_muted,
            _ => tokens.accent_fg,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: match status {
                    button::Status::Disabled => tokens.border,
                    button::Status::Hovered => tokens.accent_hover,
                    _ => tokens.accent,
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: if matches!(status, button::Status::Disabled) {
                Shadow::default()
            } else {
                Shadow {
                    color: Color {
                        a: if tokens.is_dark { 0.25 } else { 0.16 },
                        ..tokens.accent
                    },
                    offset: Vector::new(0.0, 2.0),
                    blur_radius: 8.0,
                }
            },
        }
    }
}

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
                Color::from_rgb8(255, 252, 247)
            } else {
                tokens.danger
            },
            border: Border {
                color: if hovered {
                    tokens.danger
                } else {
                    Color {
                        a: 0.28,
                        ..tokens.danger
                    }
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn status_pill_button_style(
    fg: Color,
    bg_soft: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(if hovered { fg } else { bg_soft })),
            text_color: if hovered {
                Color::from_rgb8(17, 15, 13)
            } else {
                fg
            },
            border: Border {
                color: if hovered {
                    fg
                } else {
                    Color { a: 0.26, ..fg }
                },
                width: 1.0,
                radius: 8.0.into(),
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
                0.30
            } else {
                0.62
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
