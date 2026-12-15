use crate::app::{Message, SkillsManagerApp};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    ghost_danger_button_style, hero_panel_style, mono_text, pill_badge_style, recessed_track_style,
    segmented_button_style, subtle_button_style, surface_card_style, thin_scrollable_style,
    ui_text, UiTokens, FONT_UI_BOLD,
};
use chrono::Local;
use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length};
use skills_manager_core::BackupKind;

/// 滚动快照备份与一键回滚中心视图
pub fn view_backups<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let watcher_badge = if app.watcher_enabled {
        container(
            row![
                ui_icon(UiIcon::Shield, 12.0, tokens.success),
                text(s.watcher_active.trim_start_matches("● "))
                    .size(11)
                    .color(tokens.success),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .style(pill_badge_style(tokens.success_soft, tokens.success))
    } else {
        container(
            row![
                ui_icon(UiIcon::Shield, 12.0, tokens.text_muted),
                text(s.watcher_paused.trim_start_matches("○ "))
                    .size(11)
                    .color(tokens.text_muted),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .style(pill_badge_style(tokens.bg_elevated, tokens.border_strong))
    };

    let header = container(
        row![
            column![
                text(s.nav_backups)
                    .size(21)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                text(s.backups_subtitle).size(12).color(tokens.text_muted),
            ]
            .spacing(5),
            Space::with_width(Length::Fill),
            watcher_badge,
            button(text(s.btn_toggle_watcher).size(12))
                .padding([7, 12])
                .style(subtle_button_style(tokens, app.watcher_enabled))
                .on_press(Message::ToggleWatcher),
            button(
                row![
                    ui_icon(UiIcon::External, 13.0, tokens.text_secondary),
                    text(s.btn_open_backups_dir).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenPath(app.engine.paths.backups_dir())),
            button(ui_icon(UiIcon::Refresh, 14.0, tokens.text_secondary))
                .padding([7, 9])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ReloadBackups),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([16, 20])
    .width(Length::Fill)
    .style(hero_panel_style(tokens));

    let retention_seg = container(
        row![
            button(mono_text("10").size(11))
                .padding([4, 12])
                .style(segmented_button_style(tokens, app.settings.max_backups == 10))
                .on_press(Message::SetMaxBackups(10)),
            button(mono_text("20").size(11))
                .padding([4, 12])
                .style(segmented_button_style(tokens, app.settings.max_backups == 20))
                .on_press(Message::SetMaxBackups(20)),
            button(mono_text("50").size(11))
                .padding([4, 12])
                .style(segmented_button_style(tokens, app.settings.max_backups == 50))
                .on_press(Message::SetMaxBackups(50)),
        ]
        .spacing(3),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    let retention_bar = row![
        text(s.backups_retention_label)
            .size(12)
            .color(tokens.text_secondary),
        retention_seg,
        Space::with_width(Length::Fill),
        row![
            mono_text(app.backups.len().to_string())
                .size(11)
                .color(tokens.text_secondary),
            text(s.backups_count_suffix)
                .size(11)
                .color(tokens.text_muted),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = if app.backups.is_empty() {
        container(
            column![
                empty_hub_illustration(220.0, tokens),
                text(s.backups_empty).size(13).color(tokens.text_secondary),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .padding(36)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into()
    } else {
        let mut list = column![].spacing(8);
        for bk in &app.backups {
            let (kind_lbl, kind_fg, kind_bg) = match bk.kind {
                BackupKind::McpConfig => ("MCP Config", tokens.text_secondary, tokens.bg_recessed),
                BackupKind::SkillDirectory => ("Skill Dir", tokens.text_secondary, tokens.bg_recessed),
            };
            let local_time = bk
                .created_at
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();

            let info = row![
                agent_brand_badge(&bk.agent_id, tokens, 24.0, false),
                column![
                    row![
                        container(mono_text(kind_lbl).size(10).color(kind_fg))
                            .padding([2, 7])
                            .style(pill_badge_style(kind_bg, tokens.border_strong)),
                        ui_text(&bk.description)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    mono_text(format!(
                        "{local_time}   ·   {}",
                        bk.original_path.display()
                    ))
                    .size(10)
                    .color(tokens.text_muted),
                ]
                .spacing(4)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            let actions = row![
                button(
                    row![
                        ui_icon(UiIcon::History, 12.0, tokens.text_secondary),
                        text(s.btn_restore_backup).size(11),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::RestoreBackup(bk.id.clone())),
                button(ui_icon(UiIcon::External, 13.0, tokens.text_secondary))
                    .padding([6, 8])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::OpenPath(bk.backup_path.clone())),
                button(ui_icon(UiIcon::Trash, 13.0, tokens.text_muted))
                    .padding([6, 8])
                    .style(ghost_danger_button_style(tokens))
                    .on_press(Message::DeleteBackup(bk.id.clone())),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            list = list.push(
                container(row![info, actions].spacing(10).align_y(Alignment::Center))
                    .padding([12, 16])
                    .width(Length::Fill)
                    .style(surface_card_style(tokens, false)),
            );
        }
        scrollable(list)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fill)
            .into()
    };

    column![header, retention_bar, body]
        .spacing(12)
        .height(Length::Fill)
        .into()
}
