use iced::theme::Palette;
use iced::widget::{button, container};
use iced::{Background, Border, Color, Theme};
use skills_manager_core::ThemePreference;

/// 现代开发者工具配色令牌
#[derive(Debug, Clone, Copy)]
pub struct UiTokens {
    pub is_dark: bool,
    pub bg_canvas: Color,
    pub bg_sidebar: Color,
    pub bg_surface: Color,
    pub bg_elevated: Color,
    pub bg_hover: Color,
    pub border: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub success: Color,
    pub success_soft: Color,
    pub warning: Color,
    pub warning_soft: Color,
    pub danger: Color,
    pub danger_soft: Color,
}

impl UiTokens {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg_canvas: Color::from_rgb8(13, 17, 23),
            bg_sidebar: Color::from_rgb8(20, 25, 34),
            bg_surface: Color::from_rgb8(26, 32, 44),
            bg_elevated: Color::from_rgb8(34, 42, 57),
            bg_hover: Color::from_rgb8(43, 53, 72),
            border: Color::from_rgb8(50, 61, 80),
            text_primary: Color::from_rgb8(237, 242, 247),
            text_secondary: Color::from_rgb8(184, 196, 212),
            text_muted: Color::from_rgb8(130, 145, 166),
            accent: Color::from_rgb8(56, 189, 248),
            accent_soft: Color::from_rgba8(56, 189, 248, 0.16),
            success: Color::from_rgb8(52, 211, 153),
            success_soft: Color::from_rgba8(52, 211, 153, 0.16),
            warning: Color::from_rgb8(251, 191, 36),
            warning_soft: Color::from_rgba8(251, 191, 36, 0.16),
            danger: Color::from_rgb8(248, 113, 113),
            danger_soft: Color::from_rgba8(248, 113, 113, 0.16),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg_canvas: Color::from_rgb8(244, 246, 250),
            bg_sidebar: Color::from_rgb8(235, 239, 246),
            bg_surface: Color::from_rgb8(255, 255, 255),
            bg_elevated: Color::from_rgb8(248, 250, 252),
            bg_hover: Color::from_rgb8(226, 232, 240),
            border: Color::from_rgb8(206, 216, 229),
            text_primary: Color::from_rgb8(15, 23, 42),
            text_secondary: Color::from_rgb8(51, 65, 85),
            text_muted: Color::from_rgb8(100, 116, 139),
            accent: Color::from_rgb8(2, 132, 199),
            accent_soft: Color::from_rgba8(2, 132, 199, 0.12),
            success: Color::from_rgb8(5, 150, 105),
            success_soft: Color::from_rgba8(5, 150, 105, 0.12),
            warning: Color::from_rgb8(217, 119, 6),
            warning_soft: Color::from_rgba8(217, 119, 6, 0.14),
            danger: Color::from_rgb8(220, 38, 38),
            danger_soft: Color::from_rgba8(220, 38, 38, 0.12),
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
            color: tokens.border,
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
            color: if selected { tokens.accent } else { tokens.border },
            width: if selected { 1.5 } else { 1.0 },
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
        ..Default::default()
    }
}

pub fn badge_style(bg: Color, border_color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 5.0.into(),
        },
        ..Default::default()
    }
}

pub fn nav_button_style(
    tokens: UiTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            tokens.accent_soft
        } else if matches!(status, button::Status::Hovered) {
            tokens.bg_hover
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                tokens.accent
            } else {
                tokens.text_primary
            },
            border: Border {
                color: if active {
                    tokens.accent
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

pub fn subtle_button_style(
    tokens: UiTokens,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            tokens.accent_soft
        } else if matches!(status, button::Status::Hovered) {
            tokens.bg_hover
        } else {
            tokens.bg_surface
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active {
                tokens.accent
            } else {
                tokens.text_secondary
            },
            border: Border {
                color: if active { tokens.accent } else { tokens.border },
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
            button::Status::Hovered => Color {
                a: 0.88,
                ..tokens.accent
            },
            _ => tokens.accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::WHITE,
            border: Border {
                color: tokens.accent,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn danger_button_style(
    tokens: UiTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => tokens.danger,
            _ => tokens.danger_soft,
        };
        let text_color = match status {
            button::Status::Hovered => Color::WHITE,
            _ => tokens.danger,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color,
            border: Border {
                color: tokens.danger,
                width: 1.0,
                radius: 6.0.into(),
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
            text_color: if hovered { Color::WHITE } else { fg },
            border: Border {
                color: fg,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}
