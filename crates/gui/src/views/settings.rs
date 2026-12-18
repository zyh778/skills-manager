use crate::app::{Message, SettingsTab, SkillsManagerApp, StoreKind};
use crate::i18n::Strings;
use crate::icons::{app_logo_image, ui_icon, UiIcon};
use crate::theme::{
    badge_style, checkbox_indicator, divider, ghost_danger_button_style, kpi_chip,
    list_well_style, modern_input_style, mono_text, pill_badge_style, primary_button_style,
    recessed_track_style, section_eyebrow, segmented_button_style, selectable_row_style,
    subtle_button_style, surface_card_style, thin_scrollable_style, ui_text, UiTokens, FONT_MONO,
    FONT_UI_BOLD,
};
use crate::views::backups;
use chrono::Local;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};
use skills_manager_core::{CloseBehavior, CustomSourceKind, Language, ThemePreference};

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// 独立一级「设置」中心（4 分组标签 + 舒适限宽响应式卡片布局，清爽无冗余顶栏）
pub fn view_settings_page<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let tab_pad = if app.window_width < 1100.0 {
        [6, 11]
    } else {
        [6, 15]
    };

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

/// 分组 1：常规与外观（语言、主题、密钥脱敏、实时监听、关于与数据目录）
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

    let theme_seg = container(
        row![
            button(text(s.theme_system).size(11).wrapping(text::Wrapping::None))
                .padding([5, 12])
                .style(segmented_button_style(
                    tokens,
                    app.settings.theme == ThemePreference::System
                ))
                .on_press(Message::SetTheme(ThemePreference::System)),
            button(text(s.theme_dark).size(11).wrapping(text::Wrapping::None))
                .padding([5, 12])
                .style(segmented_button_style(
                    tokens,
                    app.settings.theme == ThemePreference::Dark
                ))
                .on_press(Message::SetTheme(ThemePreference::Dark)),
            button(text(s.theme_light).size(11).wrapping(text::Wrapping::None))
                .padding([5, 12])
                .style(segmented_button_style(
                    tokens,
                    app.settings.theme == ThemePreference::Light
                ))
                .on_press(Message::SetTheme(ThemePreference::Light)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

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
            row![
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
                ]
                .spacing(3)
                .width(Length::Fill),
                theme_seg,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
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

    let detected_agents = app.snapshot.agents.iter().filter(|a| a.detected).count();
    let about_card = container(
        column![
            section_eyebrow(s.settings_sec_about, tokens),
            row![
                app_logo_image(34.0),
                row![
                    text("Skills Manager")
                        .size(15)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary)
                        .wrapping(text::Wrapping::None),
                    container(
                        mono_text(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(10)
                            .color(tokens.text_secondary)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
                kpi_chip(
                    detected_agents.to_string(),
                    "Agents",
                    tokens.text_primary,
                    tokens,
                ),
                kpi_chip(
                    app.snapshot.skills.len().to_string(),
                    "Skills",
                    tokens.text_primary,
                    tokens,
                ),
                kpi_chip(
                    app.snapshot.mcp_servers.len().to_string(),
                    "MCP",
                    tokens.text_primary,
                    tokens,
                ),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            divider(tokens),
            row![
                mono_text(format!(
                    "{}: {}",
                    s.settings_lbl_data_dir,
                    app.engine.paths.root.display()
                ))
                .size(11)
                .color(tokens.text_muted)
                .width(Length::Fill),
                button(
                    row![
                        ui_icon(UiIcon::Folder, 12.0, tokens.text_secondary),
                        text(s.btn_change_data_dir)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::SelectSettingsTab(SettingsTab::DataBackups)),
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
                .padding([7, 12])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenPath(app.engine.paths.root.clone())),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(11),
    )
    .padding(18)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    constrained_scroll(
        tokens,
        column![appearance_card, startup_window_card, security_card, about_card]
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

/// 分组 4：数据与快照（自定义数据目录 + 自动快照开关 + 手动备份与恢复 + 缓存管理 + 快照列表）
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
            button(
                row![
                    checkbox_indicator(
                        tokens,
                        app.settings.auto_backup,
                        ui_icon(UiIcon::Check, 11.0, tokens.primary_fg)
                    ),
                    column![
                        text(s.settings_lbl_auto_backup)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                        text(s.settings_lbl_auto_backup_desc)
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
            .style(selectable_row_style(tokens, app.settings.auto_backup))
            .on_press(Message::SettingsToggleAutoBackup),
            divider(tokens),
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
        column![data_dir_card, storage_card, manual_backup_card, backups_section]
            .spacing(12)
            .width(Length::Fill)
            .into(),
        960.0,
    )
}
