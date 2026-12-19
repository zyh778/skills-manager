use crate::app::{Message, SettingsTab, SkillsManagerApp, StoreKind};
use crate::i18n::Strings;
use crate::icons::{app_logo_image, ui_icon, UiIcon};
use crate::theme::{
    animated_pill_switch, badge_style, checkbox_indicator, danger_button_style, divider,
    ghost_danger_button_style, kpi_chip, list_well_style, modern_input_style, mono_text,
    nav_button_style, pill_badge_style, primary_button_style, recessed_track_style,
    section_eyebrow, segmented_button_style, selectable_row_style, subtle_button_style,
    surface_card_style, thin_scrollable_style, truncate_single_line, ui_text, UiTokens, FONT_MONO,
    FONT_UI_BOLD,
};
use crate::views::backups;
use chrono::Local;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};
use skills_manager_core::{
    AppUpdateChannel, CloseBehavior, CustomSourceKind, Language, ThemePreference,
};

const GITHUB_REPO_URL: &str = "https://github.com/zyh778/skills-manager";
const GITHUB_ISSUES_URL: &str = "https://github.com/zyh778/skills-manager/issues";
const GITHUB_RELEASES_URL: &str = "https://github.com/zyh778/skills-manager/releases";
const GITHUB_LICENSE_URL: &str = "https://github.com/zyh778/skills-manager/blob/main/LICENSE";

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// 独立一级「设置」中心（5 分组标签 + 舒适限宽响应式卡片布局，清爽无冗余顶栏）
pub fn view_settings_page<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let tab_pad = if app.window_width < 1100.0 {
        [6, 10]
    } else {
        [6, 14]
    };

    let has_app_update = app
        .app_update_result
        .as_ref()
        .is_some_and(|r| r.has_update);

    let mut about_tab_row = row![
        text(s.settings_tab_about)
            .size(12)
            .font(FONT_UI_BOLD)
            .wrapping(text::Wrapping::None),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if has_app_update {
        about_tab_row = about_tab_row.push(
            container(Space::with_width(Length::Fixed(6.0)))
                .width(Length::Fixed(6.0))
                .height(Length::Fixed(6.0))
                .style(pill_badge_style(tokens.accent, tokens.accent)),
        );
    }

    let seg_tabs = container(
        row![
            button(
                text(s.settings_tab_general)
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            )
            .padding(tab_pad)
            .style(segmented_button_style(
                tokens,
                app.settings_tab == SettingsTab::General
            ))
            .on_press(Message::SelectSettingsTab(SettingsTab::General)),
            button(
                text(s.settings_tab_network)
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            )
            .padding(tab_pad)
            .style(segmented_button_style(
                tokens,
                app.settings_tab == SettingsTab::Network
            ))
            .on_press(Message::SelectSettingsTab(SettingsTab::Network)),
            button(
                row![
                    text(s.settings_tab_sources)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                    container(
                        mono_text(
                            (app.settings.custom_skill_sources.len()
                                + app.settings.custom_mcp_sources.len())
                            .to_string(),
                        )
                        .size(10)
                        .color(tokens.text_muted)
                        .wrapping(text::Wrapping::None),
                    )
                    .padding([1, 6])
                    .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(tab_pad)
            .style(segmented_button_style(
                tokens,
                app.settings_tab == SettingsTab::Sources
            ))
            .on_press(Message::SelectSettingsTab(SettingsTab::Sources)),
            button(
                row![
                    text(s.settings_tab_data)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                    container(
                        mono_text(app.backups.len().to_string())
                            .size(10)
                            .color(tokens.text_muted)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([1, 6])
                    .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(tab_pad)
            .style(segmented_button_style(
                tokens,
                app.settings_tab == SettingsTab::DataBackups
            ))
            .on_press(Message::SelectSettingsTab(SettingsTab::DataBackups)),
            button(about_tab_row)
                .padding(tab_pad)
                .style(segmented_button_style(
                    tokens,
                    app.settings_tab == SettingsTab::About
                ))
                .on_press(Message::SelectSettingsTab(SettingsTab::About)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    let content: Element<'a, Message> = match app.settings_tab {
        SettingsTab::General => view_general_tab(app, tokens, s),
        SettingsTab::Network => view_network_tab(app, tokens, s),
        SettingsTab::Sources => view_sources_tab(app, tokens, s),
        SettingsTab::DataBackups => view_data_backups_tab(app, tokens, s),
        SettingsTab::About => view_about_tab(app, tokens, s),
    };

    column![seg_tabs, content]
        .spacing(12)
        .height(Length::Fill)
        .into()
}

fn constrained_scroll<'a>(
    tokens: UiTokens,
    inner: Element<'a, Message>,
    max_w: f32,
) -> Element<'a, Message> {
    scrollable(
        container(container(inner).width(Length::Fill).max_width(max_w))
            .width(Length::Fill)
            .padding([2, 4]),
    )
    .style(thin_scrollable_style(tokens))
    .height(Length::Fill)
    .into()
}

fn swatch_dot<'a>(color: Color, border_col: Color) -> Element<'a, Message> {
    container(Space::with_width(Length::Fixed(12.0)))
        .width(Length::Fixed(12.0))
        .height(Length::Fixed(12.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                color: border_col,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn theme_palette_card<'a>(
    pref: ThemePreference,
    label: &'a str,
    active: bool,
    tokens: UiTokens,
) -> Element<'a, Message> {
    let preview = UiTokens::resolve(pref);
    let swatches = if pref == ThemePreference::System {
        let dark = UiTokens::dark();
        let light = UiTokens::light();
        row![
            swatch_dot(dark.bg_canvas, tokens.border_strong),
            swatch_dot(light.bg_canvas, tokens.border_strong),
            swatch_dot(dark.accent, tokens.border_strong),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
    } else {
        row![
            swatch_dot(preview.bg_canvas, tokens.border_strong),
            swatch_dot(preview.bg_surface, tokens.border_strong),
            swatch_dot(preview.accent, tokens.border_strong),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
    };

    let mut header_row = row![
        swatches,
        text(label)
            .size(12)
            .font(if active { FONT_UI_BOLD } else { crate::theme::FONT_UI })
            .color(if active {
                tokens.text_primary
            } else {
                tokens.text_secondary
            })
            .wrapping(text::Wrapping::None),
        Space::with_width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if active {
        header_row = header_row.push(ui_icon(UiIcon::Check, 12.0, tokens.accent));
    }

    button(header_row)
        .padding([9, 12])
        .width(Length::Fill)
        .style(selectable_row_style(tokens, active))
        .on_press(Message::SetTheme(pref))
        .into()
}

/// 分组 1：常规与外观（语言、多配色主题、启动与窗口行为、安全与实时监听）
fn view_general_tab<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let lang_seg = container(
        row![
            button(text("简体中文").size(11).wrapping(text::Wrapping::None))
                .padding([5, 14])
                .style(segmented_button_style(
                    tokens,
                    app.settings.language == Language::ZhCn
                ))
                .on_press(Message::SetLanguage(Language::ZhCn)),
            button(text("English").size(11).wrapping(text::Wrapping::None))
                .padding([5, 14])
                .style(segmented_button_style(
                    tokens,
                    app.settings.language == Language::EnUs
                ))
                .on_press(Message::SetLanguage(Language::EnUs)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    let theme_options: [(ThemePreference, &str); 9] = [
        (ThemePreference::System, s.theme_system),
        (ThemePreference::Dark, s.theme_dark),
        (ThemePreference::Light, s.theme_light),
        (ThemePreference::MidnightBlue, s.theme_midnight),
        (ThemePreference::Forest, s.theme_forest),
        (ThemePreference::Amber, s.theme_amber),
        (ThemePreference::Violet, s.theme_violet),
        (ThemePreference::WarmPaper, s.theme_warm_paper),
        (ThemePreference::MintLight, s.theme_mint_light),
    ];

    let cols = if app.main_content_width() < 640.0 { 2 } else { 3 };
    let mut theme_grid = column![].spacing(8).width(Length::Fill);
    for chunk in theme_options.chunks(cols) {
        let mut r = row![].spacing(8).width(Length::Fill);
        for (pref, lbl) in chunk {
            r = r.push(theme_palette_card(
                *pref,
                lbl,
                app.settings.theme == *pref,
                tokens,
            ));
        }
        if chunk.len() < cols {
            for _ in 0..(cols - chunk.len()) {
                r = r.push(Space::with_width(Length::Fill));
            }
        }
        theme_grid = theme_grid.push(r);
    }

    let appearance_card = container(
        column![
            section_eyebrow(s.settings_sec_appearance, tokens),
            row![
                column![
                    row![
                        ui_icon(UiIcon::Globe, 13.0, tokens.text_secondary),
                        text(s.settings_lbl_language)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(s.settings_lbl_language_desc)
                        .size(11)
                        .color(tokens.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                lang_seg,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            divider(tokens),
            column![
                row![
                    ui_icon(UiIcon::Sun, 13.0, tokens.text_secondary),
                    text(s.settings_lbl_theme)
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text(s.settings_lbl_theme_desc)
                    .size(11)
                    .color(tokens.text_muted),
                Space::with_height(Length::Fixed(2.0)),
                theme_grid,
            ]
            .spacing(5)
            .width(Length::Fill),
        ]
        .spacing(12),
    )
    .padding(18)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    let watcher_badge = if app.watcher_enabled {
        container(
            row![
                ui_icon(UiIcon::Shield, 11.0, tokens.success),
                text(s.watcher_active.trim_start_matches("● "))
                    .size(10)
                    .color(tokens.success)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([3, 9])
        .style(pill_badge_style(tokens.success_soft, tokens.success))
    } else {
        container(
            row![
                ui_icon(UiIcon::Shield, 11.0, tokens.text_muted),
                text(s.watcher_paused.trim_start_matches("○ "))
                    .size(10)
                    .color(tokens.text_muted)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([3, 9])
        .style(pill_badge_style(tokens.bg_elevated, tokens.border_strong))
    };

    let security_card = container(
        column![
            section_eyebrow(s.settings_sec_security, tokens),
            button(
                row![
                    checkbox_indicator(
                        tokens,
                        app.settings.mask_secrets,
                        ui_icon(UiIcon::Check, 11.0, tokens.primary_fg)
                    ),
                    column![
                        text(s.settings_lbl_mask_secrets)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                        text(s.settings_lbl_mask_secrets_desc)
                            .size(11)
                            .color(tokens.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(11)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(selectable_row_style(tokens, app.settings.mask_secrets))
            .on_press(Message::ToggleMaskSecrets),
            button(
                row![
                    checkbox_indicator(
                        tokens,
                        app.watcher_enabled,
                        ui_icon(UiIcon::Check, 11.0, tokens.primary_fg)
                    ),
                    column![
                        text(s.settings_lbl_watcher)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                        text(s.settings_lbl_watcher_desc)
                            .size(11)
                            .color(tokens.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    watcher_badge,
                ]
                .spacing(11)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(selectable_row_style(tokens, app.watcher_enabled))
            .on_press(Message::ToggleWatcher),
        ]
        .spacing(11),
    )
    .padding(18)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    let close_seg = container(
        row![
            button(
                text(s.close_behavior_exit)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5, 13])
            .style(segmented_button_style(
                tokens,
                app.settings.close_behavior == CloseBehavior::Exit
            ))
            .on_press(Message::SettingsSetCloseBehavior(CloseBehavior::Exit)),
            button(
                text(s.close_behavior_tray)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5, 13])
            .style(segmented_button_style(
                tokens,
                app.settings.close_behavior == CloseBehavior::MinimizeToTray
            ))
            .on_press(Message::SettingsSetCloseBehavior(
                CloseBehavior::MinimizeToTray
            )),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    let startup_window_card = container(
        column![
            section_eyebrow(s.settings_sec_startup_window, tokens),
            button(
                row![
                    checkbox_indicator(
                        tokens,
                        app.settings.auto_start,
                        ui_icon(UiIcon::Check, 11.0, tokens.primary_fg)
                    ),
                    column![
                        text(s.settings_lbl_auto_start)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                        text(s.settings_lbl_auto_start_desc)
                            .size(11)
                            .color(tokens.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(11)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(selectable_row_style(tokens, app.settings.auto_start))
            .on_press(Message::SettingsToggleAutoStart),
            divider(tokens),
            row![
                column![
                    row![
                        ui_icon(UiIcon::Power, 13.0, tokens.text_secondary),
                        text(s.settings_lbl_close_behavior)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    text(s.settings_lbl_close_behavior_desc)
                        .size(11)
                        .color(tokens.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                close_seg,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(11),
    )
    .padding(18)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    constrained_scroll(
        tokens,
        column![appearance_card, startup_window_card, security_card]
            .spacing(12)
            .width(Length::Fill)
            .into(),
        920.0,
    )
}

/// 分组 2：网络与更新（GitHub Token/代理草稿保存与连通性配额测试 + 自动更新即时开关与冷却）
fn view_network_tab<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let dirty = app.is_network_settings_dirty();

    let mut net_head = row![section_eyebrow(s.settings_sec_network, tokens)]
        .spacing(8)
        .align_y(Alignment::Center);
    if dirty {
        net_head = net_head.push(
            container(
                text(s.settings_unsaved_changes)
                    .size(10)
                    .color(tokens.warning)
                    .wrapping(text::Wrapping::None),
            )
            .padding([2, 8])
            .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
        );
    }

    let mut net_col = column![
        net_head,
        row![
            text(s.field_github_token)
                .size(11)
                .color(tokens.text_secondary)
                .width(Length::Fill),
            button(
                text(if app.settings_show_token {
                    s.btn_hide
                } else {
                    s.btn_show
                })
                .size(10)
                .wrapping(text::Wrapping::None),
            )
            .padding([3, 9])
            .style(subtle_button_style(tokens, app.settings_show_token))
            .on_press(Message::SettingsToggleShowToken),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text_input("ghp_... / github_pat_...", &app.settings_github_token)
            .secure(!app.settings_show_token)
            .on_input(Message::SettingsTokenChanged)
            .on_submit(Message::SaveNetworkSettings)
            .style(modern_input_style(tokens))
            .font(FONT_MONO)
            .padding([8, 12]),
        text(s.field_http_proxy)
            .size(11)
            .color(tokens.text_secondary),
        text_input("http://127.0.0.1:7890", &app.settings_http_proxy)
            .on_input(Message::SettingsProxyChanged)
            .on_submit(Message::SaveNetworkSettings)
            .style(modern_input_style(tokens))
            .font(FONT_MONO)
            .padding([8, 12]),
    ]
    .spacing(9);

    if let Some(err) = &app.settings_error {
        net_col = net_col.push(
            container(ui_text(err).size(12).color(tokens.danger))
                .padding([7, 11])
                .width(Length::Fill)
                .style(badge_style(tokens.danger_soft, tokens.danger)),
        );
    }

    if let Some(res) = &app.github_probe_result {
        let (fg, bg, icon) = if res.ok {
            (tokens.success, tokens.success_soft, UiIcon::Check)
        } else {
            (tokens.danger, tokens.danger_soft, UiIcon::X)
        };
        let mut detail = res.message.clone();
        if res.ok {
            let auth_tag = match (app.settings.language, res.authenticated) {
                (Language::ZhCn, true) => "已认证",
                (Language::ZhCn, false) => "匿名",
                (Language::EnUs, true) => "Authenticated",
                (Language::EnUs, false) => "Anonymous",
            };
            detail.push_str(&format!(" · {auth_tag}"));
            if let Some(reset) = res.reset_at {
                let local_reset = reset.with_timezone(&Local).format("%H:%M").to_string();
                let reset_lbl = match app.settings.language {
                    Language::ZhCn => "配额重置",
                    Language::EnUs => "Reset",
                };
                detail.push_str(&format!(" · {reset_lbl} {local_reset}"));
            }
        }
        net_col = net_col.push(
            container(
                row![
                    ui_icon(icon, 13.0, fg),
                    mono_text(detail).size(11).color(fg),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(badge_style(bg, fg)),
        );
    }

    let mut test_btn = button(
        row![
            ui_icon(UiIcon::Zap, 12.0, tokens.text_secondary),
            text(if app.probing_github {
                s.btn_testing_connection
            } else {
                s.btn_test_connection
            })
            .size(12)
            .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([8, 14])
    .style(subtle_button_style(tokens, false));
    if !app.probing_github {
        test_btn = test_btn.on_press(Message::TestGithubConnection);
    }

    let mut save_row = row![test_btn, Space::with_width(Length::Fill)]
        .spacing(8)
        .align_y(Alignment::Center);

    if dirty {
        save_row = save_row.push(
            button(text(s.btn_reset).size(12).wrapping(text::Wrapping::None))
                .padding([8, 14])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ResetNetworkSettings),
        );
    }

    let mut save_btn = button(
        text(s.btn_save)
            .size(12)
            .font(FONT_UI_BOLD)
            .wrapping(text::Wrapping::None),
    )
    .padding([8, 20])
    .style(primary_button_style(tokens));
    if dirty {
        save_btn = save_btn.on_press(Message::SaveNetworkSettings);
    }
    save_row = save_row.push(save_btn);

    net_col = net_col.push(divider(tokens)).push(save_row);

    let network_card = container(net_col)
        .padding(18)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    // 自动更新策略卡片（即时生效）
    let cooldown_seg = container(
        row![
            button(mono_text("6h").size(11))
                .padding([5, 14])
                .style(segmented_button_style(
                    tokens,
                    app.settings.update_check_cooldown_hours == 6
                ))
                .on_press(Message::SettingsSetCooldown(6)),
            button(mono_text("12h").size(11))
                .padding([5, 14])
                .style(segmented_button_style(
                    tokens,
                    app.settings.update_check_cooldown_hours == 12
                ))
                .on_press(Message::SettingsSetCooldown(12)),
            button(mono_text("24h").size(11))
                .padding([5, 14])
                .style(segmented_button_style(
                    tokens,
                    app.settings.update_check_cooldown_hours == 24
                ))
                .on_press(Message::SettingsSetCooldown(24)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    let last_checked_str = app
        .update_report
        .checked_at
        .or(app.sources_registry.last_auto_check_at)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| s.settings_never_checked.to_string());

    let mut check_now_btn = button(
        row![
            ui_icon(UiIcon::Upgrade, 12.0, tokens.text_secondary),
            text(if app.checking_updates {
                s.btn_checking_updates
            } else {
                s.btn_check_updates
            })
            .size(12)
            .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([7, 14])
    .style(subtle_button_style(tokens, false));
    if !app.checking_updates {
        check_now_btn = check_now_btn.on_press(Message::CheckUpdatesNow);
    }

    let update_card = container(
        column![
            section_eyebrow(s.settings_sec_update_policy, tokens),
            button(
                row![
                    checkbox_indicator(
                        tokens,
                        app.settings.auto_check_updates,
                        ui_icon(UiIcon::Check, 11.0, tokens.primary_fg)
                    ),
                    text(s.field_auto_check_updates)
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(selectable_row_style(tokens, app.settings.auto_check_updates))
            .on_press(Message::SettingsToggleAutoCheck),
            row![
                text(s.field_cooldown_hours)
                    .size(12)
                    .color(tokens.text_secondary),
                Space::with_width(Length::Fill),
                cooldown_seg,
            ]
            .align_y(Alignment::Center),
            divider(tokens),
            row![
                mono_text(format!("{}: {last_checked_str}", s.settings_lbl_last_checked))
                    .size(11)
                    .color(tokens.text_muted),
                Space::with_width(Length::Fill),
                check_now_btn,
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(11),
    )
    .padding(18)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    constrained_scroll(
        tokens,
        column![network_card, update_card]
            .spacing(12)
            .width(Length::Fill)
            .into(),
        920.0,
    )
}

/// 分组 3：商店源管理（内置默认源说明 + 内嵌 Skills / MCP 自定义源增删启停）
fn view_sources_tab<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let builtin_card = container(
        column![
            section_eyebrow(s.settings_sec_builtin_sources, tokens),
            row![
                container(
                    mono_text("skills.sh")
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 8])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                container(
                    mono_text("Official MCP Registry v0.1")
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 8])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                container(
                    text(s.source_curated)
                        .size(10)
                        .color(tokens.success)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 8])
                .style(pill_badge_style(tokens.success_soft, tokens.success)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(s.settings_builtin_sources_desc)
                .size(12)
                .color(tokens.text_secondary),
        ]
        .spacing(8),
    )
    .padding(16)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    let kind_seg = container(
        row![
            button(
                text(format!(
                    "{} ({})",
                    s.settings_tab_skill_sources,
                    app.settings.custom_skill_sources.len()
                ))
                .size(12)
                .font(FONT_UI_BOLD)
                .wrapping(text::Wrapping::None),
            )
            .padding([6, 15])
            .style(segmented_button_style(
                tokens,
                app.settings_source_kind == StoreKind::Skills
            ))
            .on_press(Message::SettingsSelectSourceKind(StoreKind::Skills)),
            button(
                text(format!(
                    "{} ({})",
                    s.settings_tab_mcp_sources,
                    app.settings.custom_mcp_sources.len()
                ))
                .size(12)
                .font(FONT_UI_BOLD)
                .wrapping(text::Wrapping::None),
            )
            .padding([6, 15])
            .style(segmented_button_style(
                tokens,
                app.settings_source_kind == StoreKind::Mcp
            ))
            .on_press(Message::SettingsSelectSourceKind(StoreKind::Mcp)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    let sources = match app.settings_source_kind {
        StoreKind::Skills => &app.settings.custom_skill_sources,
        StoreKind::Mcp => &app.settings.custom_mcp_sources,
    };

    let mut list_col = column![].spacing(7);
    if sources.is_empty() {
        list_col = list_col.push(
            container(
                text(s.settings_sources_empty)
                    .size(12)
                    .color(tokens.text_muted),
            )
            .padding([16, 14])
            .width(Length::Fill)
            .style(list_well_style(tokens)),
        );
    } else {
        for src in sources {
            list_col = list_col.push(
                container(
                    row![
                        column![
                            row![
                                ui_text(&src.name)
                                    .size(13)
                                    .font(FONT_UI_BOLD)
                                    .color(tokens.text_primary),
                                container(
                                    mono_text(src.kind.label())
                                        .size(10)
                                        .color(tokens.text_secondary),
                                )
                                .padding([2, 7])
                                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                            ]
                            .spacing(7)
                            .align_y(Alignment::Center),
                            mono_text(&src.location)
                                .size(10)
                                .color(tokens.text_muted),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        button(
                            text(if src.enabled {
                                s.status_enabled
                            } else {
                                s.status_disabled
                            })
                            .size(11)
                            .wrapping(text::Wrapping::None),
                        )
                        .padding([5, 11])
                        .style(subtle_button_style(tokens, src.enabled))
                        .on_press(Message::ToggleCustomStoreSource(
                            app.settings_source_kind,
                            src.id.clone(),
                        )),
                        button(ui_icon(UiIcon::Trash, 13.0, tokens.text_muted))
                            .padding([5, 8])
                            .style(ghost_danger_button_style(tokens))
                            .on_press(Message::DeleteCustomStoreSource(
                                app.settings_source_kind,
                                src.id.clone(),
                            )),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([10, 14])
                .width(Length::Fill)
                .style(surface_card_style(tokens, false)),
            );
        }
    }

    let kind_picker: Element<'a, Message> = match app.settings_source_kind {
        StoreKind::Skills => button(
            mono_text(app.settings_new_source_kind.label())
                .size(12)
                .wrapping(text::Wrapping::None),
        )
        .padding([8, 12])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::SettingsCycleNewSourceKind)
        .into(),
        StoreKind::Mcp => container(
            mono_text(CustomSourceKind::JsonFeed.label())
                .size(12)
                .color(tokens.text_secondary),
        )
        .padding([8, 12])
        .style(list_well_style(tokens))
        .into(),
    };

    let loc_placeholder = match (
        app.settings.language,
        app.settings_source_kind == StoreKind::Skills
            && app.settings_new_source_kind == CustomSourceKind::GithubRepo,
    ) {
        (Language::ZhCn, true) => "owner/repo 或 https://github.com/owner/repo/tree/main/skills",
        (Language::EnUs, true) => "owner/repo or https://github.com/owner/repo/tree/main/skills",
        (Language::ZhCn, false) => "https://example.com/catalog.json 或本地 .json 路径",
        (Language::EnUs, false) => "https://example.com/catalog.json or local .json path",
    };

    let mut add_col = column![
        section_eyebrow(s.settings_add_source_title, tokens),
        row![
            column![
                text(s.field_source_name)
                    .size(11)
                    .color(tokens.text_secondary),
                text_input("Team Catalog", &app.settings_new_source_name)
                    .on_input(Message::SettingsNewSourceNameChanged)
                    .style(modern_input_style(tokens))
                    .padding([8, 12]),
            ]
            .spacing(5)
            .width(Length::Fill),
            column![
                text(s.field_source_kind)
                    .size(11)
                    .color(tokens.text_secondary),
                kind_picker,
            ]
            .spacing(5),
        ]
        .spacing(10),
        text(s.field_source_location)
            .size(11)
            .color(tokens.text_secondary),
        row![
            text_input(loc_placeholder, &app.settings_new_source_location)
                .on_input(Message::SettingsNewSourceLocationChanged)
                .on_submit(Message::SettingsAddCustomSource)
                .style(modern_input_style(tokens))
                .font(FONT_MONO)
                .padding([8, 12])
                .width(Length::Fill),
            button(
                row![
                    ui_icon(UiIcon::Plus, 12.0, tokens.primary_fg),
                    text(s.btn_add_source)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([8, 16])
            .style(primary_button_style(tokens))
            .on_press(Message::SettingsAddCustomSource),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8);

    if let Some(err) = &app.settings_source_error {
        add_col = add_col.push(ui_text(err).size(12).color(tokens.danger));
    }

    let add_card = container(add_col)
        .padding(18)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    constrained_scroll(
        tokens,
        column![builtin_card, kind_seg, list_col, add_card]
            .spacing(12)
            .width(Length::Fill)
            .into(),
        920.0,
    )
}

/// 分组 4：数据与备份（自定义数据目录 + 本地存储与缓存 + 手动备份与恢复 + 备份记录列表）
fn view_data_backups_tab<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let stats = &app.storage_stats;
    let is_custom_dir = app.engine.paths.is_custom();
    let current_dir_str = app.engine.paths.root.display().to_string();
    let dir_dirty = app.settings_data_dir_input.trim() != current_dir_str.trim();

    let dir_badge = container(
        text(if is_custom_dir {
            s.badge_custom_dir
        } else {
            s.badge_default_dir
        })
        .size(10)
        .color(if is_custom_dir {
            tokens.accent
        } else {
            tokens.text_secondary
        })
        .wrapping(text::Wrapping::None),
    )
    .padding([2, 8])
    .style(pill_badge_style(
        if is_custom_dir {
            tokens.accent_soft
        } else {
            tokens.bg_recessed
        },
        if is_custom_dir {
            tokens.accent
        } else {
            tokens.border_strong
        },
    ));

    let mut apply_dir_btn = button(
        text(s.btn_apply_data_dir)
            .size(11)
            .font(FONT_UI_BOLD)
            .wrapping(text::Wrapping::None),
    )
    .padding([8, 14])
    .style(primary_button_style(tokens));
    if dir_dirty && !app.settings_data_dir_input.trim().is_empty() {
        apply_dir_btn = apply_dir_btn.on_press(Message::SettingsApplyDataDir);
    }

    let mut dir_actions = row![
        text_input("~/.skills-manager", &app.settings_data_dir_input)
            .on_input(Message::SettingsDataDirChanged)
            .on_submit(Message::SettingsApplyDataDir)
            .style(modern_input_style(tokens))
            .font(FONT_MONO)
            .padding([8, 12])
            .width(Length::Fill),
        button(
            row![
                ui_icon(UiIcon::Folder, 12.0, tokens.text_secondary),
                text(s.btn_browse).size(11).wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::SettingsPickDataDir),
        apply_dir_btn,
    ]
    .spacing(7)
    .align_y(Alignment::Center);

    if is_custom_dir {
        dir_actions = dir_actions.push(
            button(
                text(s.btn_reset_default_dir)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .padding([8, 12])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::SettingsResetDataDir),
        );
    }

    dir_actions = dir_actions.push(
        button(
            row![
                ui_icon(UiIcon::External, 12.0, tokens.text_secondary),
                text(s.btn_open_data_dir)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::OpenPath(app.engine.paths.root.clone())),
    );

    let mut data_dir_col = column![
        row![
            section_eyebrow(s.settings_sec_data_dir, tokens),
            dir_badge,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(s.settings_lbl_data_dir_desc)
            .size(11)
            .color(tokens.text_muted),
        dir_actions,
    ]
    .spacing(9);

    if let Some(err) = &app.settings_data_dir_error {
        data_dir_col = data_dir_col.push(
            container(ui_text(err).size(12).color(tokens.danger))
                .padding([7, 11])
                .width(Length::Fill)
                .style(badge_style(tokens.danger_soft, tokens.danger)),
        );
    }

    let data_dir_card = container(data_dir_col)
        .padding(16)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    // === 中心仓托管模式卡片（仅全局作用域） ===
    let managed_ov = &app.snapshot.managed;
    let managed_on = managed_ov.enabled || app.engine.is_managed_mode_enabled();
    let unmanaged_total = managed_ov.unmanaged_skill_count + managed_ov.unmanaged_mcp_count;
    let needs_attention = unmanaged_total + managed_ov.broken_link_count;

    let managed_status_badge = container(
        text(if managed_on {
            s.managed_status_on
        } else {
            s.managed_status_off
        })
        .size(10)
        .color(if managed_on {
            tokens.success
        } else {
            tokens.text_secondary
        })
        .wrapping(text::Wrapping::None),
    )
    .padding([2, 8])
    .style(pill_badge_style(
        if managed_on {
            tokens.success_soft
        } else {
            tokens.bg_recessed
        },
        if managed_on {
            tokens.success
        } else {
            tokens.border_strong
        },
    ));

    let mut managed_col = column![
        row![
            section_eyebrow(s.settings_sec_managed, tokens),
            managed_status_badge,
            Space::with_width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(s.settings_managed_desc)
            .size(11)
            .color(tokens.text_muted),
    ]
    .spacing(10);

    if managed_on {
        let mut metrics_row = row![
            kpi_chip(
                managed_ov.hub_skill_count.to_string(),
                "Skills",
                tokens.text_primary,
                tokens,
            ),
            kpi_chip(
                managed_ov.hub_mcp_count.to_string(),
                "MCP",
                tokens.text_primary,
                tokens,
            ),
            kpi_chip(
                managed_ov.symlink_count.to_string(),
                "Symlink",
                tokens.accent,
                tokens,
            ),
            kpi_chip(
                managed_ov.junction_count.to_string(),
                "Junction",
                tokens.accent,
                tokens,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        if needs_attention > 0 {
            let warn_txt = match app.settings.language {
                Language::ZhCn => format!(
                    "待归集 {unmanaged_total} · 断链 {}",
                    managed_ov.broken_link_count
                ),
                Language::EnUs => format!(
                    "Unmanaged {unmanaged_total} · Broken {}",
                    managed_ov.broken_link_count
                ),
            };
            metrics_row = metrics_row.push(
                container(
                    text(warn_txt)
                        .size(10)
                        .color(tokens.warning)
                        .wrapping(text::Wrapping::None),
                )
                .padding([3, 9])
                .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
            );
        }

        let mut sync_btn = button(
            row![
                ui_icon(
                    UiIcon::Refresh,
                    12.0,
                    if needs_attention > 0 {
                        tokens.primary_fg
                    } else {
                        tokens.text_secondary
                    }
                ),
                text(s.btn_managed_sync_unmanaged)
                    .size(11)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 13])
        .style(move |th, st| {
            if needs_attention > 0 {
                primary_button_style(tokens)(th, st)
            } else {
                subtle_button_style(tokens, false)(th, st)
            }
        });

        let mut disable_btn = button(
            text(s.btn_disable_managed)
                .size(11)
                .wrapping(text::Wrapping::None),
        )
        .padding([8, 13])
        .style(danger_button_style(tokens));

        if !app.managed_op_in_progress {
            sync_btn = sync_btn.on_press(Message::OpenManagedEnableModal);
            disable_btn = disable_btn.on_press(Message::OpenManagedDisableModal);
        }

        let open_skills_btn = button(
            row![
                ui_icon(UiIcon::Folder, 12.0, tokens.text_secondary),
                text(s.btn_open_hub_skills)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::OpenPath(app.engine.paths.managed_skills_dir()));

        let open_mcp_btn = button(
            row![
                ui_icon(UiIcon::Folder, 12.0, tokens.text_secondary),
                text(s.btn_open_hub_mcp)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::OpenPath(app.engine.paths.managed_mcp_dir()));

        managed_col = managed_col.push(metrics_row).push(
            row![
                sync_btn,
                open_skills_btn,
                open_mcp_btn,
                Space::with_width(Length::Fill),
                disable_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    } else {
        let mut enable_btn = button(
            row![
                ui_icon(UiIcon::Link, 12.0, tokens.primary_fg),
                text(s.btn_enable_managed)
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([8, 16])
        .style(primary_button_style(tokens));
        if !app.managed_op_in_progress {
            enable_btn = enable_btn.on_press(Message::OpenManagedEnableModal);
        }
        managed_col = managed_col.push(row![enable_btn].align_y(Alignment::Center));
    }

    if app.managed_op_in_progress {
        managed_col = managed_col.push(
            container(
                row![
                    ui_icon(UiIcon::Link, 12.0, tokens.accent),
                    text(s.bg_managed_migrating).size(11).color(tokens.accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .width(Length::Fill)
            .style(badge_style(tokens.accent_soft, tokens.accent)),
        );
    }

    let managed_hub_card = container(managed_col)
        .padding(16)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    let cache_unit = match app.settings.language {
        Language::ZhCn => "个文件",
        Language::EnUs => "files",
    };
    let cache_summary = format!(
        "{} {cache_unit} · {}",
        stats.cache_files,
        format_bytes(stats.cache_bytes)
    );
    let backup_summary = format!(
        "{} {} · {}",
        app.backups.len(),
        s.backups_count_suffix,
        format_bytes(stats.backup_bytes)
    );

    let storage_card = container(
        column![
            section_eyebrow(s.settings_sec_storage, tokens),
            row![
                column![
                    text(s.settings_lbl_store_cache)
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    mono_text(cache_summary)
                        .size(11)
                        .color(tokens.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(
                    row![
                        ui_icon(UiIcon::Trash, 12.0, tokens.text_secondary),
                        text(s.btn_clear_cache)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ClearStoreCache),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            divider(tokens),
            row![
                column![
                    text(s.settings_lbl_backups_size)
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    mono_text(backup_summary)
                        .size(11)
                        .color(tokens.text_muted),
                ]
                .spacing(3)
                .width(Length::Fill),
                button(
                    row![
                        ui_icon(UiIcon::External, 12.0, tokens.text_secondary),
                        text(s.btn_open_backups_dir)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenPath(app.engine.paths.backups_dir())),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    let mut manual_now_btn = button(
        row![
            ui_icon(UiIcon::Archive, 12.0, tokens.primary_fg),
            text(s.btn_manual_backup_now)
                .size(11)
                .font(FONT_UI_BOLD)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([8, 14])
    .style(primary_button_style(tokens));

    let mut export_zip_btn = button(
        row![
            ui_icon(UiIcon::Download, 12.0, tokens.text_secondary),
            text(s.btn_export_backup_zip)
                .size(11)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([8, 13])
    .style(subtle_button_style(tokens, false));

    let mut restore_zip_btn = button(
        row![
            ui_icon(UiIcon::History, 12.0, tokens.text_secondary),
            text(s.btn_restore_backup_zip)
                .size(11)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([8, 13])
    .style(subtle_button_style(tokens, false));

    if !app.backup_op_in_progress {
        manual_now_btn = manual_now_btn.on_press(Message::CreateManualBackupSnapshot);
        export_zip_btn = export_zip_btn.on_press(Message::PickExportBackupZip);
        restore_zip_btn = restore_zip_btn.on_press(Message::PickRestoreBackupZip);
    }

    let mut manual_col = column![
        section_eyebrow(s.settings_sec_manual_backup, tokens),
        text(s.settings_manual_backup_desc)
            .size(11)
            .color(tokens.text_muted),
        row![manual_now_btn, export_zip_btn, restore_zip_btn]
            .spacing(8)
            .align_y(Alignment::Center),
    ]
    .spacing(10);

    if app.backup_op_in_progress {
        manual_col = manual_col.push(
            container(
                row![
                    ui_icon(UiIcon::Archive, 12.0, tokens.accent),
                    text(s.bg_backup_running).size(11).color(tokens.accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .width(Length::Fill)
            .style(badge_style(tokens.accent_soft, tokens.accent)),
        );
    }

    let manual_backup_card = container(manual_col)
        .padding(16)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    let backups_section = backups::view_backups(app, tokens, s);

    constrained_scroll(
        tokens,
        column![
            data_dir_card,
            managed_hub_card,
            storage_card,
            manual_backup_card,
            backups_section
        ]
        .spacing(12)
        .width(Length::Fill)
        .into(),
        960.0,
    )
}

/// 分组 5：关于（应用标识、应用版本检查更新、更新策略与项目支持链接；不包含任何数据目录与工作区统计）
fn view_about_tab<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let os_label = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let current_ver = concat!("v", env!("CARGO_PKG_VERSION"));

    let (status_label, status_color) = if app.checking_app_update {
        (s.about_btn_checking.to_string(), tokens.accent)
    } else if let Some(res) = &app.app_update_result {
        if let Some(err) = &res.error {
            (truncate_single_line(err, 64), tokens.danger)
        } else if res.has_update {
            let ver = res.latest_version.as_deref().unwrap_or("");
            (format!("{} v{ver}", s.about_new_version), tokens.accent)
        } else {
            (s.about_up_to_date.to_string(), tokens.success)
        }
    } else {
        (s.settings_never_checked.to_string(), tokens.text_muted)
    };

    let mut check_btn = button(
        text(if app.checking_app_update {
            s.about_btn_checking
        } else {
            s.about_btn_check_update
        })
        .size(13)
        .font(FONT_UI_BOLD)
        .wrapping(text::Wrapping::None),
    )
    .padding([9, 18])
    .style(primary_button_style(tokens));
    if !app.checking_app_update {
        check_btn = check_btn.on_press(Message::CheckAppUpdateNow);
    }

    let mut hero_actions = row![].spacing(8).align_y(Alignment::Center);
    if let Some(res) = &app.app_update_result {
        if res.has_update {
            if let Some(url) = &res.release_url {
                let ver = res.latest_version.as_deref().unwrap_or("");
                hero_actions = hero_actions.push(
                    button(
                        row![
                            ui_icon(UiIcon::Download, 13.0, tokens.primary_fg),
                            text(format!("{} v{ver}", s.about_btn_download_update))
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([9, 16])
                    .style(primary_button_style(tokens))
                    .on_press(Message::OpenExternalUrl(url.clone())),
                );
            }
            let mut recheck = button(
                text(if app.checking_app_update {
                    s.about_btn_checking
                } else {
                    s.about_btn_check_update
                })
                .size(12)
                .wrapping(text::Wrapping::None),
            )
            .padding([9, 14])
            .style(subtle_button_style(tokens, false));
            if !app.checking_app_update {
                recheck = recheck.on_press(Message::CheckAppUpdateNow);
            }
            hero_actions = hero_actions.push(recheck);
        } else {
            hero_actions = hero_actions.push(check_btn);
        }
    } else {
        hero_actions = hero_actions.push(check_btn);
    }

    let logo_box = container(app_logo_image(42.0))
        .width(Length::Fixed(64.0))
        .height(Length::Fixed(64.0))
        .center_x(Length::Fixed(64.0))
        .center_y(Length::Fixed(64.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.bg_elevated)),
            border: Border {
                color: tokens.border_strong,
                width: 1.0,
                radius: 14.0.into(),
            },
            ..Default::default()
        });

    let hero_card = container(
        row![
            logo_box,
            column![
                text("Skills Manager")
                    .size(21)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                text(format!("{} · {os_label}", s.about_subtitle_prefix))
                    .size(12)
                    .color(tokens.text_secondary),
                row![
                    mono_text(current_ver)
                        .size(11)
                        .color(tokens.text_muted)
                        .wrapping(text::Wrapping::None),
                    text("·").size(11).color(tokens.text_muted),
                    ui_text(status_label)
                        .size(11)
                        .color(status_color),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(5)
            .width(Length::Fill),
            hero_actions,
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .padding(22)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    // 左卡：版本与更新
    let last_checked_text = app
        .app_update_result
        .as_ref()
        .map(|r| r.checked_at)
        .or(app.settings.app_last_update_check)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| s.settings_never_checked.to_string());

    let auto_check_status = if app.settings.app_auto_check_updates {
        s.about_status_on
    } else {
        s.about_status_off
    };

    let channel_seg = container(
        row![
            button(
                text(s.about_channel_stable)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .padding([4, 10])
            .style(segmented_button_style(
                tokens,
                app.settings.app_update_channel == AppUpdateChannel::Stable
            ))
            .on_press(Message::SettingsSetAppUpdateChannel(
                AppUpdateChannel::Stable
            )),
            button(
                text(s.about_channel_prerelease)
                    .size(11)
                    .wrapping(text::Wrapping::None),
            )
            .padding([4, 10])
            .style(segmented_button_style(
                tokens,
                app.settings.app_update_channel == AppUpdateChannel::Prerelease
            ))
            .on_press(Message::SettingsSetAppUpdateChannel(
                AppUpdateChannel::Prerelease
            )),
        ]
        .spacing(3),
    )
    .padding(2)
    .style(recessed_track_style(tokens));

    let version_card = container(
        column![
            section_eyebrow(s.about_sec_version, tokens),
            button(
                row![
                    text(s.about_auto_check)
                        .size(13)
                        .color(tokens.text_primary)
                        .width(Length::Fill),
                    text(auto_check_status)
                        .size(12)
                        .color(tokens.text_muted),
                    animated_pill_switch(tokens, app.app_auto_check_progress()),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 6])
            .width(Length::Fill)
            .style(nav_button_style(tokens, false))
            .on_press(Message::SettingsToggleAppAutoCheck),
            divider(tokens),
            row![
                text(s.about_channel)
                    .size(13)
                    .color(tokens.text_primary)
                    .width(Length::Fill),
                channel_seg,
            ]
            .padding([4, 6])
            .spacing(10)
            .align_y(Alignment::Center),
            divider(tokens),
            row![
                text(s.about_current_version)
                    .size(13)
                    .color(tokens.text_primary)
                    .width(Length::Fill),
                mono_text(current_ver)
                    .size(12)
                    .color(tokens.text_secondary),
            ]
            .padding([6, 6])
            .spacing(10)
            .align_y(Alignment::Center),
            divider(tokens),
            row![
                text(s.about_last_check)
                    .size(13)
                    .color(tokens.text_primary)
                    .width(Length::Fill),
                mono_text(last_checked_text)
                    .size(12)
                    .color(tokens.text_secondary),
            ]
            .padding([6, 6])
            .spacing(10)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(18)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    // 右卡：项目与支持
    let link_row = |icon: UiIcon, label: &'a str, extra: Option<&'a str>, url: &'static str| {
        let mut r = row![
            ui_icon(icon, 14.0, tokens.text_secondary),
            text(label)
                .size(13)
                .color(tokens.text_primary)
                .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if let Some(sub) = extra {
            r = r.push(mono_text(sub).size(11).color(tokens.text_muted));
        }
        r = r.push(ui_icon(UiIcon::External, 12.0, tokens.text_muted));
        button(r)
            .padding([9, 8])
            .width(Length::Fill)
            .style(nav_button_style(tokens, false))
            .on_press(Message::OpenExternalUrl(url.to_string()))
    };

    let project_card = container(
        column![
            section_eyebrow(s.about_sec_project, tokens),
            link_row(UiIcon::Shield, s.about_link_issue, None, GITHUB_ISSUES_URL),
            divider(tokens),
            link_row(UiIcon::Globe, s.about_link_github, None, GITHUB_REPO_URL),
            divider(tokens),
            link_row(
                UiIcon::History,
                s.about_link_changelog,
                None,
                GITHUB_RELEASES_URL
            ),
            divider(tokens),
            link_row(
                UiIcon::Archive,
                s.about_link_license,
                Some("MIT"),
                GITHUB_LICENSE_URL
            ),
        ]
        .spacing(6),
    )
    .padding(18)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    let lower_grid: Element<'a, Message> = if app.main_content_width() < 740.0 {
        column![version_card, project_card]
            .spacing(12)
            .width(Length::Fill)
            .into()
    } else {
        row![version_card, project_card]
            .spacing(12)
            .width(Length::Fill)
            .align_y(Alignment::Start)
            .into()
    };

    let mut page_col = column![hero_card].spacing(12).width(Length::Fill);

    if let Some(res) = &app.app_update_result {
        if res.has_update {
            if let Some(notes) = &res.release_notes {
                let title = res
                    .release_name
                    .clone()
                    .unwrap_or_else(|| format!("v{}", res.latest_version.as_deref().unwrap_or("")));
                let summary_lines: String = notes
                    .lines()
                    .take(8)
                    .collect::<Vec<_>>()
                    .join("\n");
                page_col = page_col.push(
                    container(
                        column![
                            row![
                                ui_icon(UiIcon::Upgrade, 13.0, tokens.accent),
                                ui_text(title)
                                    .size(13)
                                    .font(FONT_UI_BOLD)
                                    .color(tokens.accent),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                            ui_text(summary_lines)
                                .size(12)
                                .color(tokens.text_secondary),
                        ]
                        .spacing(8),
                    )
                    .padding(16)
                    .width(Length::Fill)
                    .style(badge_style(tokens.accent_soft, tokens.accent)),
                );
            }
        }
    }

    page_col = page_col.push(lower_grid);

    constrained_scroll(tokens, page_col.into(), 920.0)
}
