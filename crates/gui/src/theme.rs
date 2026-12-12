use iced::theme::Palette;
use iced::widget::{button, container, scrollable, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};
use skills_manager_core::ThemePreference;

/// 三层现代设计令牌体系（Primitive -> Semantic -> Component）
/// 灵感源自 Linear / Raycast / Zed 的深邃分层开发者控制台视觉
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
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(9, 12, 18),
            bg_sidebar: Color::from_rgb8(13, 17, 26),
            bg_surface: Color::from_rgb8(18, 24, 36),
            bg_elevated: Color::from_rgb8(24, 32, 48),
            bg_recessed: Color::from_rgb8(11, 15, 23),
            bg_hover: Color::from_rgb8(31, 41, 61),
            border: Color::from_rgb8(34, 44, 64),
            border_subtle: Color::from_rgb8(26, 34, 50),
            border_strong: Color::from_rgb8(54, 68, 96),
            text_primary: Color::from_rgb8(241, 245, 249),
            text_secondary: Color::from_rgb8(186, 199, 218),
            text_muted: Color::from_rgb8(118, 134, 158),
            accent: Color::from_rgb8(56, 189, 248),
            accent_hover: Color::from_rgb8(96, 206, 252),
            accent_soft: Color::from_rgba8(56, 189, 248, 0.14),
            accent_border: Color::from_rgba8(56, 189, 248, 0.36),
            brand_secondary: Color::from_rgb8(129, 140, 248),
            brand_secondary_soft: Color::from_rgba8(129, 140, 248, 0.14),
            success: Color::from_rgb8(52, 211, 153),
            success_soft: Color::from_rgba8(16, 185, 129, 0.15),
            warning: Color::from_rgb8(251, 191, 36),
            warning_soft: Color::from_rgba8(245, 158, 11, 0.15),
            danger: Color::from_rgb8(248, 113, 113),
            danger_soft: Color::from_rgba8(239, 68, 68, 0.15),
            shadow_color: Color::from_rgba8(0, 0, 0, 0.38),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color::from_rgb8(244, 247, 251),
            bg_sidebar: Color::from_rgb8(236, 241, 248),
            bg_surface: Color::from_rgb8(255, 255, 255),
            bg_elevated: Color::from_rgb8(248, 250, 253),
            bg_recessed: Color::from_rgb8(231, 237, 245),
            bg_hover: Color::from_rgb8(226, 233, 244),
            border: Color::from_rgb8(216, 224, 236),
            border_subtle: Color::from_rgb8(226, 232, 242),
            border_strong: Color::from_rgb8(186, 198, 218),
            text_primary: Color::from_rgb8(15, 23, 42),
            text_secondary: Color::from_rgb8(51, 65, 85),
            text_muted: Color::from_rgb8(100, 116, 139),
            accent: Color::from_rgb8(2, 132, 199),
            accent_hover: Color::from_rgb8(3, 105, 161),
            accent_soft: Color::from_rgba8(2, 132, 199, 0.11),
            accent_border: Color::from_rgba8(2, 132, 199, 0.32),
            brand_secondary: Color::from_rgb8(79, 70, 229),
            brand_secondary_soft: Color::from_rgba8(79, 70, 229, 0.11),
            success: Color::from_rgb8(5, 150, 105),
            success_soft: Color::from_rgba8(5, 150, 105, 0.12),
            warning: Color::from_rgb8(217, 119, 6),
            warning_soft: Color::from_rgba8(217, 119, 6, 0.13),
            danger: Color::from_rgb8(220, 38, 38),
            danger_soft: Color::from_rgba8(220, 38, 38, 0.11),
            shadow_color: Color::from_rgba8(15, 23, 42, 0.08),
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
            "SkillsManager Dark"
        } else {
            "SkillsManager Light"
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
                tokens.accent
            } else {
                tokens.border
            },
            width: if selected { 1.5 } else { 1.0 },
            radius: 10.0.into(),
        },
        shadow: Shadow {
            color: tokens.shadow_color,
            offset: Vector::new(0.0, 2.0),
            blur_radius: if selected { 14.0 } else { 8.0 },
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
        shadow: Shadow {
            color: tokens.shadow_color,
            offset: Vector::new(0.0, 3.0),
            blur_radius: 14.0,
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
                Color::from_rgba8(0, 0, 0, 0.62)
            } else {
                Color::from_rgba8(15, 23, 42, 0.18)
            },
            offset: Vector::new(0.0, 12.0),
            blur_radius: 36.0,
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
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, border_color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill_badge_style(bg: Color, border_color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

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
            text_color: if active {
                tokens.text_primary
            } else if hovered {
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
        let bg = if active {
            tokens.accent_soft
        } else if hovered {
            tokens.bg_hover
        } else {
            tokens.bg_surface
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                tokens.accent
            } else if hovered {
                tokens.text_primary
            } else {
                tokens.text_secondary
            },
            border: Border {
                color: if active {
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
            _ => if tokens.is_dark {
                Color::from_rgb8(9, 14, 24)
            } else {
                Color::WHITE
            },
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: match status {
                    button::Status::Disabled => tokens.border,
                    _ => tokens.accent,
                },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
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
            text_color: if hovered { Color::WHITE } else { tokens.danger },
            border: Border {
                color: if hovered {
                    tokens.danger
                } else {
                    Color {
                        a: 0.36,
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
                Color::from_rgb8(9, 14, 24)
            } else {
                fg
            },
            border: Border {
                color: if hovered {
                    fg
                } else {
                    Color { a: 0.36, ..fg }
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

pub fn thin_scrollable_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut style = scrollable::default(theme, status);
        let rail_scroller = Color {
            a: if matches!(status, scrollable::Status::Active) {
                0.35
            } else {
                0.65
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
