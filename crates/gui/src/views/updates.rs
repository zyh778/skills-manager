use crate::app::{
    BatchUpdateItemKind, BatchUpdateReviewModalState, BindSourceModalState, BindSourceTarget,
    Message, SkillsManagerApp, UpdateMcpModalState, UpdateSkillModalState,
};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, ui_icon, UiIcon};
use crate::theme::{
    badge_style, checkbox_indicator, divider, ghost_action_button_style, list_well_style,
    modal_card_style, modern_input_style, mono_text, pill_badge_style, primary_button_style,
    recessed_track_style, section_eyebrow, segmented_button_style, selectable_row_style,
    subtle_button_style, surface_card_style, thin_scrollable_style, ui_text, UiTokens, FONT_MONO,
    FONT_UI_BOLD,
};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};
use skills_manager_core::{McpSourceKind, McpUpdateAction, McpUpgradeMode};

fn center_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let max_w = (app.window_width - 64.0).clamp(520.0, 820.0);
    container(
        container(content)
            .padding(24)
            .width(Length::Fill)
            .max_width(max_w)
            .style(modal_card_style(tokens)),
    )
    .padding(24)
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

/// 交互式批量更新确认中心弹窗（替代无法点击的静态提示条，逐项展示与勾选全部待更新 Skills/MCP）
pub fn view_batch_update_review_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a BatchUpdateReviewModalState,
) -> Element<'a, Message> {
    let selectable_count = modal
        .items
        .iter()
        .filter(|it| {
            !matches!(
                it.kind,
                BatchUpdateItemKind::Mcp {
                    action: McpUpdateAction::LocalGitHintOnly,
                    ..
                }
            )
        })
        .count();
    let selected_count = modal.items.iter().filter(|it| it.selected).count();

    let mut list = column![].spacing(7);
    for (idx, item) in modal.items.iter().enumerate() {
        let is_local_git = matches!(
            item.kind,
            BatchUpdateItemKind::Mcp {
                action: McpUpdateAction::LocalGitHintOnly,
                ..
            }
        );

        let mut badges = row![
            agent_brand_badge(&item.agent_id, tokens, 18.0, false),
            ui_text(&item.title)
                .size(13)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            mono_text(&item.agent_name)
                .size(10)
                .color(tokens.text_muted),
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        let mut right_ctrl: Option<Element<'a, Message>> = None;

        match &item.kind {
            BatchUpdateItemKind::Skill { status, .. } => {
                badges = badges.push(
                    container(mono_text("Skill").size(10).color(tokens.text_secondary))
                        .padding([1, 6])
                        .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                );
                if status.locally_modified {
                    badges = badges.push(
                        container(text(s.badge_local_modified).size(10).color(tokens.warning))
                            .padding([1, 6])
                            .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                    );
                }
            }
            BatchUpdateItemKind::Mcp {
                action,
                upgrade_mode,
                status,
                ..
            } => {
                badges = badges.push(
                    container(mono_text("MCP").size(10).color(tokens.text_secondary))
                        .padding([1, 6])
                        .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                );
                match action {
                    McpUpdateAction::FloatingLatest => {
                        badges = badges.push(
                            container(
                                text(s.badge_floating_latest)
                                    .size(10)
                                    .color(tokens.accent),
                            )
                            .padding([1, 6])
                            .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                        );
                        let mut mode_row = row![].spacing(3);
                        if status.latest_version.is_some() {
                            mode_row = mode_row.push(
                                button(
                                    text(s.mode_pin_latest)
                                        .size(10)
                                        .wrapping(text::Wrapping::None),
                                )
                                .padding([3, 8])
                                .style(segmented_button_style(
                                    tokens,
                                    *upgrade_mode == McpUpgradeMode::PinLatestVersion,
                                ))
                                .on_press(Message::BatchReviewSetMcpMode(
                                    idx,
                                    McpUpgradeMode::PinLatestVersion,
                                )),
                            );
                        }
                        mode_row = mode_row.push(
                            button(
                                text(s.mode_refresh_cache)
                                    .size(10)
                                    .wrapping(text::Wrapping::None),
                            )
                            .padding([3, 8])
                            .style(segmented_button_style(
                                tokens,
                                *upgrade_mode == McpUpgradeMode::RefreshFloatingCache,
                            ))
                            .on_press(Message::BatchReviewSetMcpMode(
                                idx,
                                McpUpgradeMode::RefreshFloatingCache,
                            )),
                        );
                        right_ctrl = Some(
                            container(mode_row)
                                .padding(2)
                                .style(recessed_track_style(tokens))
                                .into(),
                        );
                    }
                    McpUpdateAction::LocalGitHintOnly => {
                        badges = badges.push(
                            container(text("Local Git 仅提示").size(10).color(tokens.warning))
                                .padding([1, 6])
                                .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                        );
                        if let Some(McpSourceKind::LocalGit { repo_path }) = &status.inferred_source
                        {
                            right_ctrl = Some(
                                button(
                                    row![
                                        ui_icon(UiIcon::External, 11.0, tokens.text_secondary),
                                        text(s.detail_open_dir)
                                            .size(11)
                                            .wrapping(text::Wrapping::None),
                                    ]
                                    .spacing(4)
                                    .align_y(Alignment::Center),
                                )
                                .padding([5, 10])
                                .style(subtle_button_style(tokens, false))
                                .on_press(Message::OpenPath(repo_path.clone()))
                                .into(),
                            );
                        }
                    }
                    McpUpdateAction::UpgradePinnedVersion | McpUpdateAction::RemoteConfigChanged => {
                        badges = badges.push(
                            container(text(s.badge_update_avail).size(10).color(tokens.accent))
                                .padding([1, 6])
                                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                        );
                    }
                }
            }
        }

        let left_info = column![
            badges,
            mono_text(&item.detail_line)
                .size(10)
                .color(tokens.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill);

        let row_body: Element<'a, Message> = if is_local_git {
            let mut r = row![left_info].spacing(10).align_y(Alignment::Center);
            if let Some(ctrl) = right_ctrl {
                r = r.push(ctrl);
            }
            container(r)
                .padding([9, 12])
                .width(Length::Fill)
                .style(surface_card_style(tokens, false))
                .into()
        } else {
            let toggle_btn = button(
                row![
                    checkbox_indicator(
                        tokens,
                        item.selected,
                        ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                    ),
                    left_info,
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(selectable_row_style(tokens, item.selected))
            .on_press(Message::BatchReviewToggleItem(idx));

            if let Some(ctrl) = right_ctrl {
                container(
                    row![toggle_btn, ctrl]
                        .spacing(8)
                        .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .into()
            } else {
                toggle_btn.into()
            }
        };

        list = list.push(row_body);
    }

    let list_h = (app.window_height - 320.0).clamp(220.0, 440.0);

    let mut run_btn = button(
        text(if modal.running {
            s.btn_updating.to_string()
        } else {
            format!("{} ({selected_count})", s.btn_run_selected_updates)
        })
        .size(13)
        .font(FONT_UI_BOLD)
        .wrapping(text::Wrapping::None),
    )
    .padding([9, 18])
    .style(primary_button_style(tokens));

    if !modal.running && selected_count > 0 {
        run_btn = run_btn.on_press(Message::ExecuteBatchUpdateReview);
    }

    let card = column![
        row![
            ui_icon(UiIcon::Upgrade, 19.0, tokens.accent),
            column![
                text(s.modal_batch_update_title)
                    .size(18)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                ui_text(format!("{} · {}", modal.scope_label, s.modal_batch_update_subtitle))
                    .size(11)
                    .color(tokens.text_secondary),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        divider(tokens),
        row![
            mono_text(format!("{} {selected_count} / {selectable_count}", s.selected_label))
                .size(11)
                .color(tokens.text_secondary),
            Space::with_width(Length::Fill),
            button(text(s.btn_select_all).size(11).wrapping(text::Wrapping::None))
                .padding([4, 10])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::BatchReviewSelectAll),
            button(text(s.btn_deselect_all).size(11).wrapping(text::Wrapping::None))
                .padding([4, 10])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::BatchReviewClearAll),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        container(
            scrollable(list)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed(list_h)),
        )
        .padding(8)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13).wrapping(text::Wrapping::None))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            run_btn,
        ]
        .spacing(10),
    ]
    .spacing(11);

    center_modal(app, tokens, card.into())
}

/// 手动绑定存量 Skill / MCP 更新源弹窗
pub fn view_bind_source_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a BindSourceModalState,
) -> Element<'a, Message> {
    let (subtitle, placeholder) = match &modal.target {
        BindSourceTarget::Skill {
            display_name,
            dir_name,
            ..
        } => (
            format!("Skill: {display_name} ({dir_name})"),
            "owner/repo 或 https://github.com/owner/repo/tree/main/skills/name",
        ),
        BindSourceTarget::Mcp { entry } => (
            format!("MCP: {}", entry.name),
            "官方 MCP Registry 名称（如 io.github.modelcontextprotocol/servers）",
        ),
    };

    let mut card = column![
        row![
            ui_icon(UiIcon::Link, 18.0, tokens.text_primary),
            column![
                text(s.modal_bind_source_title)
                    .size(18)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                ui_text(subtitle).size(12).color(tokens.text_secondary),
            ]
            .spacing(2),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        divider(tokens),
        text_input(placeholder, &modal.input)
            .on_input(Message::BindSourceInputChanged)
            .on_submit(Message::SaveBindSource)
            .style(modern_input_style(tokens))
            .font(FONT_MONO)
            .padding([9, 12]),
    ]
    .spacing(12);

    if let Some(err) = &modal.error {
        card = card.push(ui_text(err).size(12).color(tokens.danger));
    }

    card = card.push(
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13).wrapping(text::Wrapping::None))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            button(
                text(s.btn_save)
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            )
            .padding([9, 18])
            .style(primary_button_style(tokens))
            .on_press(Message::SaveBindSource),
        ]
        .spacing(10),
    );

    center_modal(app, tokens, card.into())
}

/// Skill 更新确认弹窗（含本地修改警告与同源跨 Agent 联动勾选）
pub fn view_update_skill_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a UpdateSkillModalState,
) -> Element<'a, Message> {
    let cur_sha = modal
        .status
        .current_commit
        .as_deref()
        .map(|x| &x[..x.len().min(8)])
        .unwrap_or("—");
    let new_sha = modal
        .status
        .latest_commit
        .as_deref()
        .map(|x| &x[..x.len().min(8)])
        .unwrap_or("latest");

    let mut info = column![
        row![
            agent_brand_badge(&modal.primary_skill.agent_id, tokens, 22.0, false),
            ui_text(format!(
                "{}  ({})",
                modal.primary_skill.display_name, modal.primary_agent_name
            ))
            .size(14)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        mono_text(format!(
            "{}   ·   {cur_sha} → {new_sha}",
            modal.status.source_label.as_deref().unwrap_or("Git")
        ))
        .size(11)
        .color(tokens.text_secondary),
    ]
    .spacing(5);

    if let Some(msg) = &modal.status.latest_message {
        info = info.push(
            ui_text(format!("最新提交：{msg}"))
                .size(11)
                .color(tokens.text_muted),
        );
    }

    let mut card = column![
        row![
            ui_icon(UiIcon::Upgrade, 19.0, tokens.accent),
            text(s.modal_update_skill_title)
                .size(18)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        divider(tokens),
        container(info)
            .padding(13)
            .width(Length::Fill)
            .style(list_well_style(tokens)),
    ]
    .spacing(12);

    if modal.status.locally_modified {
        card = card.push(
            container(
                ui_text("检测到该 Skill 自安装后在本地有过手动修改：继续更新将覆盖当前本地修改，建议先在「设置 → 数据与备份」创建手动备份。")
                    .size(12)
                    .color(tokens.warning),
            )
            .padding([9, 12])
            .width(Length::Fill)
            .style(badge_style(tokens.warning_soft, tokens.warning)),
        );
    }

    if !modal.linked_peers.is_empty() {
        let mut peers_col = column![].spacing(6);
        for (idx, peer) in modal.linked_peers.iter().enumerate() {
            let mut row_el = row![
                checkbox_indicator(
                    tokens,
                    peer.selected,
                    ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                ),
                agent_brand_badge(&peer.agent_id, tokens, 18.0, false),
                ui_text(&peer.agent_name)
                    .size(12)
                    .color(tokens.text_primary),
                Space::with_width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if peer.locally_modified {
                row_el = row_el.push(
                    container(text(s.badge_local_modified).size(10).color(tokens.warning))
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                );
            }

            peers_col = peers_col.push(
                button(row_el)
                    .width(Length::Fill)
                    .padding([8, 11])
                    .style(selectable_row_style(tokens, peer.selected))
                    .on_press(Message::UpdateSkillTogglePeer(idx)),
            );
        }

        card = card
            .push(section_eyebrow(s.update_linked_peers_title, tokens))
            .push(
                container(
                    scrollable(peers_col)
                        .style(thin_scrollable_style(tokens))
                        .height(Length::Fixed(140.0)),
                )
                .padding(8)
                .width(Length::Fill)
                .style(list_well_style(tokens)),
            );
    }

    if let Some(err) = &modal.error {
        card = card.push(ui_text(err).size(12).color(tokens.danger));
    }

    let total_targets = 1 + modal.linked_peers.iter().filter(|p| p.selected).count();
    let mut confirm_btn = button(
        text(if modal.running {
            s.btn_updating.to_string()
        } else if modal.status.locally_modified {
            format!("{} ({total_targets})", s.btn_overwrite_backup)
        } else {
            format!("{} ({total_targets})", s.btn_update_now)
        })
        .size(13)
        .font(FONT_UI_BOLD)
        .wrapping(text::Wrapping::None),
    )
    .padding([9, 18])
    .style(primary_button_style(tokens));

    if !modal.running {
        confirm_btn = confirm_btn.on_press(Message::ExecuteUpdateSkillModal);
    }

    card = card.push(
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13).wrapping(text::Wrapping::None))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            confirm_btn,
        ]
        .spacing(10),
    );

    center_modal(app, tokens, card.into())
}

/// MCP 更新确认弹窗（支持分类型安全更新 + 跨 Agent 同源联动）
pub fn view_update_mcp_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a UpdateMcpModalState,
) -> Element<'a, Message> {
    let action = match modal.status.kind {
        skills_manager_core::McpUpdateKind::UpdateAvailable { action } => action,
        _ => McpUpdateAction::UpgradePinnedVersion,
    };

    let version_line = format!(
        "{} → {}",
        modal
            .status
            .current_version
            .as_deref()
            .unwrap_or("未锁版/latest"),
        modal.status.latest_version.as_deref().unwrap_or("latest")
    );

    let mut info = column![
        row![
            agent_brand_badge(&modal.primary_entry.agent_id, tokens, 22.0, false),
            ui_text(format!(
                "{}  ({})",
                modal.primary_entry.name, modal.primary_agent_name
            ))
            .size(14)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        mono_text(format!(
            "{}   ·   {version_line}",
            modal.status.source_label.as_deref().unwrap_or("MCP")
        ))
        .size(11)
        .color(tokens.text_secondary),
    ]
    .spacing(5);

    if let Some(summary) = &modal.status.summary {
        info = info.push(ui_text(summary).size(11).color(tokens.text_muted));
    }

    let mut card = column![
        row![
            ui_icon(UiIcon::Upgrade, 19.0, tokens.accent),
            text(s.modal_update_mcp_title)
                .size(18)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        divider(tokens),
        container(info)
            .padding(13)
            .width(Length::Fill)
            .style(list_well_style(tokens)),
        container(
            ui_text("安全保证：升级仅更新配置中的包版本号或远端 Endpoint，100% 保留您已填写的 env / headers / 自定义参数与启用状态。")
                .size(11)
                .color(tokens.success),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(badge_style(tokens.success_soft, tokens.success)),
    ]
    .spacing(12);

    if !modal.linked_peers.is_empty() && action != McpUpdateAction::LocalGitHintOnly {
        let mut peers_col = column![].spacing(6);
        for (idx, peer) in modal.linked_peers.iter().enumerate() {
            peers_col = peers_col.push(
                button(
                    row![
                        checkbox_indicator(
                            tokens,
                            peer.selected,
                            ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                        ),
                        agent_brand_badge(&peer.agent_id, tokens, 18.0, false),
                        ui_text(&peer.agent_name)
                            .size(12)
                            .color(tokens.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 11])
                .style(selectable_row_style(tokens, peer.selected))
                .on_press(Message::UpdateMcpTogglePeer(idx)),
            );
        }
        card = card
            .push(section_eyebrow(s.update_linked_peers_title, tokens))
            .push(
                container(
                    scrollable(peers_col)
                        .style(thin_scrollable_style(tokens))
                        .height(Length::Fixed(130.0)),
                )
                .padding(8)
                .width(Length::Fill)
                .style(list_well_style(tokens)),
            );
    }

    if let Some(err) = &modal.error {
        card = card.push(ui_text(err).size(12).color(tokens.danger));
    }

    let mut actions = row![
        Space::with_width(Length::Fill),
        button(text(s.btn_cancel).size(13).wrapping(text::Wrapping::None))
            .padding([9, 16])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::CloseModal),
    ]
    .spacing(10);

    match action {
        McpUpdateAction::LocalGitHintOnly => {
            if let Some(McpSourceKind::LocalGit { repo_path }) = &modal.status.inferred_source {
                actions = actions.push(
                    button(
                        text(s.detail_open_dir)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([9, 18])
                    .style(primary_button_style(tokens))
                    .on_press(Message::OpenPath(repo_path.clone())),
                );
            }
        }
        McpUpdateAction::FloatingLatest => {
            let mut cache_btn = button(
                text(s.btn_refresh_mcp_cache)
                    .size(12)
                    .wrapping(text::Wrapping::None),
            )
            .padding([9, 14])
            .style(subtle_button_style(tokens, false));
            if !modal.running {
                cache_btn = cache_btn.on_press(Message::ExecuteUpdateMcpModal(
                    McpUpgradeMode::RefreshFloatingCache,
                ));
            }
            actions = actions.push(cache_btn);

            if modal.status.latest_version.is_some() {
                let mut pin_btn = button(
                    text(if modal.running {
                        s.btn_updating
                    } else {
                        s.btn_pin_latest_mcp
                    })
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
                )
                .padding([9, 16])
                .style(primary_button_style(tokens));
                if !modal.running {
                    pin_btn = pin_btn.on_press(Message::ExecuteUpdateMcpModal(
                        McpUpgradeMode::PinLatestVersion,
                    ));
                }
                actions = actions.push(pin_btn);
            }
        }
        McpUpdateAction::UpgradePinnedVersion | McpUpdateAction::RemoteConfigChanged => {
            let mut btn = button(
                text(if modal.running {
                    s.btn_updating
                } else {
                    s.btn_update_now
                })
                .size(13)
                .font(FONT_UI_BOLD)
                .wrapping(text::Wrapping::None),
            )
            .padding([9, 18])
            .style(primary_button_style(tokens));
            if !modal.running {
                btn = btn.on_press(Message::ExecuteUpdateMcpModal(
                    McpUpgradeMode::PinLatestVersion,
                ));
            }
            actions = actions.push(btn);
        }
    }

    card = card.push(actions);
    center_modal(app, tokens, card.into())
}
