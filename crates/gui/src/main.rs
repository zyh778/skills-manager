#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod i18n;
mod theme;
mod views;

use app::SkillsManagerApp;
use iced::{Font, Size};

#[cfg(target_os = "windows")]
const DEFAULT_UI_FONT: Font = Font::with_name("Microsoft YaHei UI");

#[cfg(not(target_os = "windows"))]
const DEFAULT_UI_FONT: Font = Font::DEFAULT;

fn main() -> iced::Result {
    iced::application(
        SkillsManagerApp::title,
        SkillsManagerApp::update,
        SkillsManagerApp::view,
    )
    .subscription(SkillsManagerApp::subscription)
    .theme(SkillsManagerApp::theme)
    .default_font(DEFAULT_UI_FONT)
    .window(iced::window::Settings {
        size: Size::new(1320.0, 840.0),
        min_size: Some(Size::new(980.0, 640.0)),
        ..Default::default()
    })
    .run_with(SkillsManagerApp::new)
}
