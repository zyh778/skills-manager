use crate::app::{Message, SkillsManagerApp};
use crate::i18n::Strings;
use crate::theme::{
    badge_style, danger_button_style, primary_button_style, subtle_button_style,
    surface_card_style, UiTokens,
};
use chrono::Local;
use iced::widget::{button, column, container, horizontal_rule, row, scrollable, text, Space};
use iced::{Alignment, Element, Length};
use skills_manager_core::BackupKind;

/// 滚动快照备份与一键回滚中心视图
pub fn view_backups<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let watcher_badge = if app.watcher_enabled {
        container(text(s.watcher_active).size(11).color(tokens.success))
            .padding([3, 8])
            .style(badge_style(tokens.success_soft, tokens.success))
    } else {
        container(text(s.watcher_paused).size(11).color(tokens.text_muted))
            .padding([3, 8])
            .style(badge_style(tokens.bg_elevated, tokens.border))
    };

    let header = row![
        column![
            text(s.nav_backups).size(20).color(tokens.text_primary),
            text(s.backups_subtitle).size(12).color(tokens.text_muted),
        ]
        .spacing(4),
        Space::with_width(Length::Fill),
        watcher_badge,
        button(text(s.btn_toggle_watcher).size(12))
            .padding([6, 10])
            .style(subtle_button_style(tokens, app.watcher_enabled))
            .on_press(Message::ToggleWatcher),
        button(text(s.btn_open_backups_dir).size(12))
            .padding([6, 10])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenPath(app.engine.paths.backups_dir())),
        button(text(s.refresh).size(12))
            .padding([6, 10])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::ReloadBackups),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let retention_bar = row![
        text(s.backups_retention_label)
            .size(12)
            .color(tokens.text_secondary),
        button(text("10").size(11))
            .padding([4, 10])
            .style(subtle_button_style(tokens, app.settings.max_backups == 10))
            .on_press(Message::SetMaxBackups(10)),
        button(text("20").size(11))
            .padding([4, 10])
            .style(subtle_button_style(tokens, app.settings.max_backups == 20))
            .on_press(Message::SetMaxBackups(20)),
        button(text("50").size(11))
            .padding([4, 10])
            .style(subtle_button_style(tokens, app.settings.max_backups == 50))
            .on_press(Message::SetMaxBackups(50)),
        Space::with_width(Length::Fill),
        text(format!("{} {}", app.backups.len(), s.backups_count_suffix))
            .size(12)
            .color(tokens.text_muted),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = if app.backups.is_empty() {
        container(text(s.backups_empty).size(14).color(tokens.text_muted))
            .padding(24)
            .width(Length::Fill)
            .style(surface_card_style(tokens, false))
            .into()
    } else {
        let mut list = column![].spacing(8);
        for bk in &app.backups {
            let (kind_lbl, kind_fg, kind_bg) = match bk.kind {
                BackupKind::McpConfig => ("MCP Config", tokens.accent, tokens.accent_soft),
                BackupKind::SkillDirectory => ("Skill Dir", tokens.warning, tokens.warning_soft),
            };
            let local_time = bk
                .created_at
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();

            let info = column![
                row![
                    container(text(kind_lbl).size(10).color(kind_fg))
                        .padding([2, 6])
                        .style(badge_style(kind_bg, kind_fg)),
                    container(text(&bk.agent_id).size(10).color(tokens.text_secondary))
                        .padding([2, 6])
                        .style(badge_style(tokens.bg_elevated, tokens.border)),
                    text(&bk.description).size(13).color(tokens.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!(
                    "{local_time}   ·   {}",
                    bk.original_path.display()
                ))
                .size(11)
                .color(tokens.text_muted),
            ]
            .spacing(4)
            .width(Length::Fill);

            let actions = row![
                button(text(s.btn_restore_backup).size(11))
                    .padding([5, 10])
                    .style(primary_button_style(tokens))
                    .on_press(Message::RestoreBackup(bk.id.clone())),
                button(text(s.detail_open_dir).size(11))
                    .padding([5, 9])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::OpenPath(bk.backup_path.clone())),
                button(text(s.btn_delete).size(11))
                    .padding([5, 9])
                    .style(danger_button_style(tokens))
                    .on_press(Message::DeleteBackup(bk.id.clone())),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            list = list.push(
                container(row![info, actions].spacing(10).align_y(Alignment::Center))
                    .padding([10, 14])
                    .width(Length::Fill)
                    .style(surface_card_style(tokens, false)),
            );
        }
        scrollable(list).height(Length::Fill).into()
    };

    column![header, horizontal_rule(1), retention_bar, body]
        .spacing(10)
        .height(Length::Fill)
        .into()
}
