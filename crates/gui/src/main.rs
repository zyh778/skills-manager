#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod app;
mod i18n;
mod icons;
mod theme;
mod tray;
mod views;

use app::SkillsManagerApp;
use iced::Size;

fn main() -> iced::Result {
    iced::application(
        SkillsManagerApp::title,
        SkillsManagerApp::update,
        SkillsManagerApp::view,
    )
    .subscription(SkillsManagerApp::subscription)
    .theme(SkillsManagerApp::theme)
    .default_font(theme::FONT_UI)
    .window(iced::window::Settings {
        size: Size::new(1360.0, 860.0),
        min_size: Some(Size::new(1020.0, 660.0)),
        icon: icons::load_window_icon(),
        exit_on_close_request: false,
        ..Default::default()
    })
    .run_with(SkillsManagerApp::new)
}
