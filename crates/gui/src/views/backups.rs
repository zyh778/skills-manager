use crate::app::{Message, SkillsManagerApp};
use crate::i18n::Strings;
use crate::icons::{empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    danger_button_style, ghost_danger_button_style, hero_panel_style, mono_text, pill_badge_style,
    subtle_button_style, surface_card_style, ui_text, UiTokens, FONT_UI_BOLD,
};
use chrono::Local;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};

/// 手动备份记录列表与一键恢复区（嵌入设置页「数据与备份」分组，已移除滚动快照功能）
pub fn view_backups<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let mut right_actions = row![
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
        .padding([6, 11])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::OpenPath(app.engine.paths.backups_dir())),
        button(ui_icon(UiIcon::Refresh, 13.0, tokens.text_secondary))
            .padding([6, 8])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::ReloadBackups),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if !app.backups.is_empty() {
        if app.confirm_clear_backups {
            right_actions = right_actions
                .push(
                    button(
                        text(s.btn_confirm_clear_all)
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([6, 11])
                    .style(danger_button_style(tokens))
                    .on_press(Message::ConfirmClearAllBackups),
                )
                .push(
                    button(text(s.btn_cancel).size(11).wrapping(text::Wrapping::None))
                        .padding([6, 9])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::CancelClearAllBackups),
                );
        } else {
            right_actions = right_actions.push(
                button(
                    row![
                        ui_icon(UiIcon::Trash, 12.0, tokens.text_muted),
                        text(s.btn_clear_all_backups)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(ghost_danger_button_style(tokens))
                .on_press(Message::ArmClearAllBackups),
            );
        }
    }

    let bar_card = container(
        row![
            text(s.backups_subtitle)
                .size(12)
                .color(tokens.text_muted)
                .width(Length::Fill),
            right_actions,
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([12, 16])
    .width(Length::Fill)
    .style(hero_panel_style(tokens));

    let body: Element<'a, Message> = if app.backups.is_empty() {
        container(
            column![
                empty_hub_illustration(180.0, tokens),
                text(s.backups_empty).size(13).color(tokens.text_secondary),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .padding(32)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into()
    } else {
        let mut list = column![].spacing(8);
        for bk in &app.backups {
            let local_time = bk
                .created_at
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();

            let leading_icon = container(ui_icon(UiIcon::Archive, 16.0, tokens.accent))
                .width(Length::Fixed(24.0))
                .height(Length::Fixed(24.0))
                .center_x(Length::Fixed(24.0))
                .center_y(Length::Fixed(24.0));

            let info = row![
                leading_icon,
                column![
                    row![
                        container(
                            mono_text(s.filter_backup_manual)
                                .size(10)
                                .color(tokens.accent)
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                        ui_text(&bk.description)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    mono_text(format!(
                        "{local_time}   ·   {}",
                        bk.backup_path.display()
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

            let mut restore_btn = button(
                row![
                    ui_icon(UiIcon::History, 12.0, tokens.text_secondary),
                    text(s.btn_restore_backup)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .style(subtle_button_style(tokens, false));
            if !app.backup_op_in_progress {
                restore_btn = restore_btn.on_press(Message::RestoreBackup(bk.id.clone()));
            }

            let actions = row![
                restore_btn,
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
                    .padding([11, 15])
                    .width(Length::Fill)
                    .style(surface_card_style(tokens, false)),
            );
        }
        list.into()
    };

    column![bar_card, body].spacing(10).width(Length::Fill).into()
}
