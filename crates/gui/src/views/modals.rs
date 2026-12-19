use crate::app::{
    BatchDeleteModalState, ConflictModalState, CopyModalState, CustomAgentForm, DeleteMcpModalState,
    DeleteModalState, InstallModalState, InstallTab, ManagedEnableModalState,
    MatrixDeleteMcpsModalState, MatrixDeleteSkillsModalState, Message, SkillsManagerApp,
};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, ui_icon, UiIcon};
use crate::theme::{
    badge_style, checkbox_indicator, danger_button_style, divider, ghost_action_button_style,
    kpi_chip, list_well_style, modal_card_style, modern_input_style, mono_text, pill_badge_style,
    primary_button_style, recessed_track_style, section_eyebrow, segmented_button_style,
    selectable_row_style, subtle_button_style, surface_card_style, thin_scrollable_style,
    truncate_single_line, ui_text, UiTokens, FONT_MONO, FONT_UI_BOLD,
};
use chrono::Local;
use iced::widget::{
    button, column, container, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Element, Length};
use skills_manager_core::{
    AgentProfile, ConflictResolution, ManagedConflictChoice, McpFormat, Scope, SkillOrigin,
    HUB_VARIANT_AGENT_ID,
};

/// 弹窗统一顶栏（标题 + 可选副标题 + 右上角关闭按钮）
fn modal_header<'a>(
    tokens: UiTokens,
    leading: Option<Element<'a, Message>>,
    title: &'a str,
    subtitle: Option<String>,
) -> Element<'a, Message> {
    let mut left = row![].spacing(10).align_y(Alignment::Center);
    if let Some(icon) = leading {
        left = left.push(icon);
    }
    let mut title_col = column![text(title)
        .size(19)
        .font(FONT_UI_BOLD)
        .color(tokens.text_primary)]
    .spacing(3);
    if let Some(sub) = subtitle {
        title_col = title_col.push(ui_text(sub).size(12).color(tokens.text_secondary));
    }
    left = left.push(title_col);

    row![
        left,
        Space::with_width(Length::Fill),
        button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
            .padding([6, 8])
            .style(ghost_action_button_style(tokens))
            .on_press(Message::CloseModal),
    ]
    .align_y(Alignment::Center)
    .into()
}

/// 统一的全选 / 取消全选操作栏
fn selection_header_bar<'a>(
    tokens: UiTokens,
    s: Strings,
    title: &'a str,
    selected_count: usize,
    total_count: usize,
    on_select_all: Message,
    on_clear_all: Message,
) -> Element<'a, Message> {
    let mut select_all_btn = button(text(s.btn_select_all).size(11))
        .padding([3, 9])
        .style(ghost_action_button_style(tokens));
    if total_count > 0 && selected_count < total_count {
        select_all_btn = select_all_btn.on_press(on_select_all);
    }

    let mut clear_all_btn = button(text(s.btn_deselect_all).size(11))
        .padding([3, 9])
        .style(ghost_action_button_style(tokens));
    if selected_count > 0 {
        clear_all_btn = clear_all_btn.on_press(on_clear_all);
    }

    row![
        section_eyebrow(title, tokens),
        container(
            row![
                text(s.selected_label).size(10).color(if selected_count > 0 {
                    tokens.text_primary
                } else {
                    tokens.text_muted
                }),
                mono_text(format!("{selected_count} / {total_count}"))
                    .size(10)
                    .color(if selected_count > 0 {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    }),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([2, 8])
        .style(pill_badge_style(
            if selected_count > 0 {
                tokens.bg_elevated
            } else {
                tokens.bg_recessed
            },
            tokens.border_strong,
        )),
        Space::with_width(Length::Fill),
        select_all_btn,
        clear_all_btn,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// 一键复制到其他 Agent 弹窗（仅展示本机已安装目标 Agent + 一键全选/取消）
pub fn view_copy_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a CopyModalState,
) -> Element<'a, Message> {
    let source_summary = if modal.sources.len() == 1 {
        format!(
            "{} ({})",
            modal.sources[0].display_name, modal.sources[0].dir_name
        )
    } else {
        format!("{} {} Skills", s.selected_label, modal.sources.len())
    };

    let mut scope_row = row![
        button(
            row![
                ui_icon(
                    UiIcon::Globe,
                    12.0,
                    if modal.target_scope == Scope::Global {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    }
                ),
                text(s.scope_global).size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(subtle_button_style(
            tokens,
            modal.target_scope == Scope::Global
        ))
        .on_press(Message::CopyModalScopeChanged(Scope::Global)),
    ]
    .spacing(6);

    for proj in &app.settings.pinned_projects {
        let sc = Scope::Project(proj.clone());
        let active = modal.target_scope == sc;
        scope_row = scope_row.push(
            button(
                row![
                    ui_icon(
                        UiIcon::Folder,
                        12.0,
                        if active {
                            tokens.text_primary
                        } else {
                            tokens.text_muted
                        }
                    ),
                    ui_text(sc.display_label()).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(subtle_button_style(tokens, active))
            .on_press(Message::CopyModalScopeChanged(sc)),
        );
    }

    let eligible_targets: Vec<AgentProfile> = app
        .engine
        .discover_detected_agents(&modal.target_scope, &app.settings)
        .into_iter()
        .filter(|a| a.supports_skills())
        .filter(|a| {
            !(modal.sources.len() == 1
                && modal.target_scope == app.active_scope
                && a.id == modal.sources[0].agent_id
                && !modal.sources[0].origin.is_read_only())
        })
        .collect();

    let total_targets = eligible_targets.len();
    let selected_targets = eligible_targets
        .iter()
        .filter(|a| modal.selected_target_ids.contains(&a.id))
        .count();

    let mut agents_grid = column![].spacing(6);
    for agent in eligible_targets {
        let checked = modal.selected_target_ids.contains(&agent.id);
        let path_preview = agent
            .primary_skills_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let check_box = checkbox_indicator(
            tokens,
            checked,
            ui_icon(UiIcon::Check, 11.0, tokens.primary_fg),
        );

        let btn_content = row![
            check_box,
            agent_brand_badge(&agent.id, tokens, 22.0, false),
            column![
                ui_text(agent.name.clone())
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                mono_text(path_preview)
                    .size(10)
                    .color(tokens.text_muted),
            ]
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        agents_grid = agents_grid.push(
            button(btn_content)
                .width(Length::Fill)
                .padding([9, 12])
                .style(selectable_row_style(tokens, checked))
                .on_press(Message::CopyModalToggleTarget(agent.id)),
        );
    }

    let run_label = format!("{} ({})", s.modal_copy_run, modal.selected_target_ids.len());
    let mut run_btn = button(text(run_label).size(13).font(FONT_UI_BOLD))
        .padding([9, 18])
        .style(primary_button_style(tokens));
    if !modal.selected_target_ids.is_empty() {
        run_btn = run_btn.on_press(Message::ExecuteCopyModal);
    }

    let card = column![
        modal_header(tokens, None, s.modal_copy_title, Some(source_summary)),
        divider(tokens),
        section_eyebrow(s.modal_copy_target_scope, tokens),
        scope_row,
        selection_header_bar(
            tokens,
            s,
            s.modal_copy_select_targets,
            selected_targets,
            total_targets,
            Message::CopyModalSelectAllTargets,
            Message::CopyModalClearTargets,
        ),
        container(
            scrollable(agents_grid)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed(270.0)),
        )
        .padding(8)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            run_btn,
        ]
        .spacing(10),
    ]
    .spacing(12)
    .width(Length::Fill);

    center_modal(tokens, 692.0, card.into())
}

/// 同名哈希冲突解决弹窗
pub fn view_conflict_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    conflict: &'a ConflictModalState,
) -> Element<'a, Message> {
    let src_short = short_hash(&conflict.source_hash);
    let dst_short = short_hash(&conflict.target_hash);
    let state_hint = if conflict.existing_enabled {
        s.status_enabled
    } else {
        s.status_disabled
    };

    let info_card = container(
        column![
            ui_text(format!("Skill: {}", conflict.dir_name))
                .size(14)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            ui_text(format!(
                "目标 Agent: {} ({})",
                conflict.target_agent_name, state_hint
            ))
            .size(12)
            .color(tokens.text_secondary),
            row![
                text("目标路径:").size(11).color(tokens.text_muted),
                mono_text(conflict.target_path.display().to_string())
                    .size(11)
                    .color(tokens.text_secondary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            mono_text(format!("SRC {src_short}   ≠   DST {dst_short}"))
                .size(11)
                .color(tokens.warning),
        ]
        .spacing(6),
    )
    .padding(14)
    .width(Length::Fill)
    .style(list_well_style(tokens));

    let card = column![
        text(s.modal_conflict_title)
            .size(18)
            .font(FONT_UI_BOLD)
            .color(tokens.warning),
        text(s.modal_conflict_desc)
            .size(13)
            .color(tokens.text_secondary),
        info_card,
        row![
            button(text(s.btn_overwrite_backup).size(12).font(FONT_UI_BOLD))
                .padding([9, 14])
                .style(primary_button_style(tokens))
                .on_press(Message::ResolveConflict(
                    ConflictResolution::OverwriteWithBackup
                )),
            button(text(s.btn_rename_keep).size(12))
                .padding([9, 14])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ResolveConflict(ConflictResolution::Rename)),
            button(text(s.btn_skip).size(12))
                .padding([9, 14])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ResolveConflict(ConflictResolution::Skip)),
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(12))
                .padding([9, 14])
                .style(danger_button_style(tokens))
                .on_press(Message::CancelCopyQueue),
        ]
        .spacing(8),
    ]
    .spacing(14)
    .width(Length::Fill);

    center_modal(tokens, 692.0, card.into())
}

/// 删除 Skill 二次确认弹窗
pub fn view_delete_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    modal: &'a DeleteModalState,
) -> Element<'a, Message> {
    let is_symlink = matches!(modal.skill.origin, SkillOrigin::Symlink { .. });
    let is_managed = modal.skill.origin.is_managed();
    let is_hub_only = modal.skill.agent_id == HUB_VARIANT_AGENT_ID;

    let mut actions = row![Space::with_width(Length::Fill)].spacing(10);
    actions = actions.push(
        button(text(s.btn_cancel).size(13))
            .padding([8, 15])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::CloseModal),
    );
    if is_managed {
        if !is_hub_only {
            actions = actions.push(
                button(text(s.btn_managed_unlink_only).size(12).font(FONT_UI_BOLD))
                    .padding([8, 14])
                    .style(primary_button_style(tokens))
                    .on_press(Message::ConfirmDeleteSkill { permanent: false }),
            );
        }
        actions = actions.push(
            button(text(s.btn_managed_purge_hub).size(12))
                .padding([8, 14])
                .style(danger_button_style(tokens))
                .on_press(Message::ConfirmPurgeManagedSkill {
                    dir_name: modal.skill.dir_name.clone(),
                    permanent: false,
                }),
        );
    } else if is_symlink {
        actions = actions.push(
            button(text(s.btn_remove_symlink).size(13))
                .padding([8, 15])
                .style(danger_button_style(tokens))
                .on_press(Message::ConfirmDeleteSkill { permanent: false }),
        );
    } else {
        actions = actions.push(
            button(text(s.btn_delete_permanent).size(13))
                .padding([8, 15])
                .style(danger_button_style(tokens))
                .on_press(Message::ConfirmDeleteSkill { permanent: true }),
        );
        actions = actions.push(
            button(text(s.btn_move_trash).size(13).font(FONT_UI_BOLD))
                .padding([8, 15])
                .style(primary_button_style(tokens))
                .on_press(Message::ConfirmDeleteSkill { permanent: false }),
        );
    }

    let mut detail_lines = column![
        ui_text(format!(
            "{} ({})",
            modal.skill.display_name, modal.skill.dir_name
        ))
        .size(14)
        .font(FONT_UI_BOLD)
        .color(tokens.text_primary),
        mono_text(modal.skill.path.display().to_string())
            .size(11)
            .color(tokens.text_muted),
    ]
    .spacing(3);
    if let SkillOrigin::Managed { target, .. } = &modal.skill.origin {
        detail_lines = detail_lines.push(
            mono_text(format!("Hub: {}", target.display()))
                .size(10)
                .color(tokens.accent),
        );
    }

    let card = column![
        row![
            text(s.modal_delete_title)
                .size(18)
                .font(FONT_UI_BOLD)
                .color(tokens.danger),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center),
        divider(tokens),
        container(
            row![
                agent_brand_badge(&modal.skill.agent_id, tokens, 26.0, false),
                detail_lines,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(14)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        actions,
    ]
    .spacing(14)
    .width(Length::Fill);

    center_modal(tokens, 692.0, card.into())
}

/// 删除托管 MCP 二次确认弹窗（区分仅解绑当前 Agent 与从中心仓彻底删除）
pub fn view_delete_mcp_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    modal: &'a DeleteMcpModalState,
) -> Element<'a, Message> {
    let is_hub_only = modal.entry.agent_id == HUB_VARIANT_AGENT_ID;

    let mut actions = row![Space::with_width(Length::Fill)].spacing(10);
    actions = actions.push(
        button(text(s.btn_cancel).size(13))
            .padding([8, 15])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::CloseModal),
    );
    if !is_hub_only {
        actions = actions.push(
            button(text(s.btn_managed_unlink_only).size(12).font(FONT_UI_BOLD))
                .padding([8, 14])
                .style(primary_button_style(tokens))
                .on_press(Message::ConfirmUnlinkManagedMcp {
                    agent_id: modal.entry.agent_id.clone(),
                    server_name: modal.entry.name.clone(),
                }),
        );
    }
    actions = actions.push(
        button(text(s.btn_managed_purge_hub).size(12))
            .padding([8, 14])
            .style(danger_button_style(tokens))
            .on_press(Message::ConfirmPurgeManagedMcp {
                server_name: modal.entry.name.clone(),
                permanent: false,
            }),
    );

    let card = column![
        row![
            text(s.modal_delete_mcp_title)
                .size(18)
                .font(FONT_UI_BOLD)
                .color(tokens.danger),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center),
        divider(tokens),
        container(
            row![
                agent_brand_badge(&modal.entry.agent_id, tokens, 26.0, false),
                column![
                    ui_text(&modal.entry.name)
                        .size(14)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    mono_text(modal.entry.transport.summary())
                        .size(11)
                        .color(tokens.text_muted),
                ]
                .spacing(3),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(14)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        actions,
    ]
    .spacing(14)
    .width(Length::Fill);

    center_modal(tokens, 692.0, card.into())
}

/// 批量删除 Skills 二次确认弹窗
pub fn view_batch_delete_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    modal: &'a BatchDeleteModalState,
    deleting: bool,
) -> Element<'a, Message> {
    let total = modal.skills.len();
    let all_symlinks =
        !modal.skills.is_empty() && modal.skills.iter().all(|sk| sk.origin.is_link_like());

    let mut list_col = column![].spacing(6);
    for sk in &modal.skills {
        let mut r = row![
            agent_brand_badge(&sk.agent_id, tokens, 18.0, false),
            ui_text(&sk.display_name)
                .size(12)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            mono_text(&sk.dir_name)
                .size(11)
                .color(tokens.text_muted),
            Space::with_width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if sk.origin.is_managed() {
            r = r.push(
                container(
                    text(s.badge_managed)
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
            );
        } else if matches!(sk.origin, SkillOrigin::Symlink { .. }) {
            r = r.push(
                container(
                    text(s.badge_symlink)
                        .size(10)
                        .color(tokens.text_secondary)
                        .wrapping(text::Wrapping::None),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.bg_surface, tokens.border_strong)),
            );
        }
        list_col = list_col.push(r);
    }

    let mut actions = row![Space::with_width(Length::Fill)].spacing(10);
    let mut cancel_btn = button(text(s.btn_cancel).size(13))
        .padding([8, 15])
        .style(subtle_button_style(tokens, false));
    if !deleting {
        cancel_btn = cancel_btn.on_press(Message::CloseModal);
    }
    actions = actions.push(cancel_btn);

    if all_symlinks {
        let mut btn = button(text(format!("{} ({total})", s.btn_remove_symlink)).size(13))
            .padding([8, 15])
            .style(danger_button_style(tokens));
        if !deleting {
            btn = btn.on_press(Message::ConfirmBatchDeleteSkills { permanent: false });
        }
        actions = actions.push(btn);
    } else {
        let mut perm_btn = button(text(format!("{} ({total})", s.btn_delete_permanent)).size(13))
            .padding([8, 15])
            .style(danger_button_style(tokens));
        let mut trash_btn = button(
            text(format!("{} ({total})", s.btn_move_trash))
                .size(13)
                .font(FONT_UI_BOLD),
        )
        .padding([8, 15])
        .style(primary_button_style(tokens));
        if !deleting {
            perm_btn = perm_btn.on_press(Message::ConfirmBatchDeleteSkills { permanent: true });
            trash_btn = trash_btn.on_press(Message::ConfirmBatchDeleteSkills { permanent: false });
        }
        actions = actions.push(perm_btn).push(trash_btn);
    }

    let card = column![
        row![
            text(format!("{} ({total})", s.modal_batch_delete_title))
                .size(18)
                .font(FONT_UI_BOLD)
                .color(tokens.danger),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center),
        divider(tokens),
        text(s.modal_batch_delete_desc)
            .size(12)
            .color(tokens.text_secondary),
        container(
            scrollable(list_col)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed((total as f32 * 28.0 + 16.0).clamp(90.0, 260.0))),
        )
        .padding(12)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        actions,
    ]
    .spacing(14)
    .width(Length::Fill);

    center_modal(tokens, 672.0, card.into())
}

/// 安装或新建 Skill 弹窗（本地目录/ZIP、Git URL、新建模板 + 候选项与目标 Agent 一键全选/取消）
pub fn view_install_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a InstallModalState,
) -> Element<'a, Message> {
    let tabs = container(
        row![
            button(text(s.install_tab_local).size(12))
                .padding([6, 15])
                .style(segmented_button_style(
                    tokens,
                    modal.tab == InstallTab::Local
                ))
                .on_press(Message::InstallTabChanged(InstallTab::Local)),
            button(text(s.install_tab_git).size(12))
                .padding([6, 15])
                .style(segmented_button_style(tokens, modal.tab == InstallTab::Git))
                .on_press(Message::InstallTabChanged(InstallTab::Git)),
            button(text(s.install_tab_template).size(12))
                .padding([6, 15])
                .style(segmented_button_style(
                    tokens,
                    modal.tab == InstallTab::Template
                ))
                .on_press(Message::InstallTabChanged(InstallTab::Template)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    // 仅展示本机已安装的 Skill-capable Agent，并采用整齐多行网格排布（彻底消除遮挡胶囊的横向滚动条）
    let skill_agents: Vec<&AgentProfile> = app
        .snapshot
        .agents
        .iter()
        .filter(|a| a.detected && a.supports_skills())
        .collect();
    let total_targets = skill_agents.len();
    let selected_targets = skill_agents
        .iter()
        .filter(|a| modal.target_agent_ids.contains(&a.id))
        .count();

    let mut targets_grid = column![].spacing(7);
    for chunk in skill_agents.chunks(4) {
        let mut r = row![].spacing(8);
        for agent in chunk {
            let active = modal.target_agent_ids.contains(&agent.id);
            let indicator = checkbox_indicator(
                tokens,
                active,
                ui_icon(UiIcon::Check, 10.0, tokens.primary_fg),
            );
            r = r.push(
                button(
                    row![
                        indicator,
                        agent_brand_badge(&agent.id, tokens, 18.0, false),
                        ui_text(&agent.name)
                            .size(12)
                            .color(if active {
                                tokens.text_primary
                            } else {
                                tokens.text_secondary
                            }),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .padding([7, 11])
                .style(selectable_row_style(tokens, active))
                .on_press(Message::InstallToggleTargetAgent(agent.id.clone())),
            );
        }
        targets_grid = targets_grid.push(r);
    }

    let mut content = column![
        modal_header(tokens, None, s.modal_install_title, None),
        tabs,
        divider(tokens),
    ]
    .spacing(12)
    .width(Length::Fill);

    match modal.tab {
        InstallTab::Local => {
            content = content.push(
                row![
                    button(
                        row![
                            ui_icon(UiIcon::Folder, 13.0, tokens.primary_fg),
                            text(s.btn_pick_dir).size(12).font(FONT_UI_BOLD),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 15])
                    .style(primary_button_style(tokens))
                    .on_press(Message::InstallPickLocalDir),
                    button(text(s.btn_pick_zip).size(12))
                        .padding([8, 15])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::InstallPickLocalZip),
                ]
                .spacing(10),
            );
            content = push_bundle_selector(content, tokens, s, modal);
        }
        InstallTab::Git => {
            let mut fetch_btn = button(
                text(if modal.fetching {
                    s.fetching_git
                } else {
                    s.btn_fetch_git
                })
                .size(12)
                .font(FONT_UI_BOLD),
            )
            .padding([9, 16])
            .style(primary_button_style(tokens));
            if !modal.fetching && !modal.git_url.trim().is_empty() {
                fetch_btn = fetch_btn.on_press(Message::InstallFetchGit);
            }
            content = content.push(
                row![
                    text_input(s.git_url_placeholder, &modal.git_url)
                        .on_input(Message::InstallGitUrlChanged)
                        .style(modern_input_style(tokens))
                        .font(FONT_MONO)
                        .padding([9, 12])
                        .size(12)
                        .width(Length::Fill),
                    fetch_btn,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            content = push_bundle_selector(content, tokens, s, modal);
        }
        InstallTab::Template => {
            content = content
                .push(section_eyebrow(s.field_dir_name, tokens))
                .push(
                    text_input("my-new-skill", &modal.tpl_dir_name)
                        .on_input(Message::InstallTplDirChanged)
                        .style(modern_input_style(tokens))
                        .font(FONT_MONO)
                        .padding([8, 12]),
                )
                .push(section_eyebrow(s.field_display_name, tokens))
                .push(
                    text_input("My New Skill", &modal.tpl_display_name)
                        .on_input(Message::InstallTplNameChanged)
                        .style(modern_input_style(tokens))
                        .padding([8, 12]),
                )
                .push(section_eyebrow(s.field_description, tokens))
                .push(
                    text_input(
                        "Describe when the agent should use this skill...",
                        &modal.tpl_description,
                    )
                    .on_input(Message::InstallTplDescChanged)
                    .style(modern_input_style(tokens))
                    .padding([8, 12]),
                );
        }
    }

    content = content
        .push(selection_header_bar(
            tokens,
            s,
            s.select_target_agents,
            selected_targets,
            total_targets,
            Message::InstallSelectAllTargets,
            Message::InstallClearTargets,
        ))
        .push(
            container(targets_grid)
                .padding(10)
                .width(Length::Fill)
                .style(list_well_style(tokens)),
        );

    if let Some(err) = &modal.error {
        content = content.push(
            container(text(err).size(12).color(tokens.danger))
                .padding([8, 12])
                .width(Length::Fill)
                .style(surface_card_style(tokens, false)),
        );
    }

    let action_btn = match modal.tab {
        InstallTab::Template => {
            let mut b = button(text(s.btn_create_template).size(13).font(FONT_UI_BOLD))
                .padding([9, 18])
                .style(primary_button_style(tokens));
            if !modal.tpl_dir_name.trim().is_empty() && !modal.target_agent_ids.is_empty() {
                b = b.on_press(Message::ExecuteCreateTemplate);
            }
            b
        }
        InstallTab::Local | InstallTab::Git => {
            let ready = modal.staged_bundle.is_some()
                && !modal.selected_candidate_indices.is_empty()
                && !modal.target_agent_ids.is_empty();
            let mut b = button(
                text(format!(
                    "{} ({} × {})",
                    s.btn_install_now,
                    modal.selected_candidate_indices.len(),
                    modal.target_agent_ids.len()
                ))
                .size(13)
                .font(FONT_UI_BOLD),
            )
            .padding([9, 18])
            .style(primary_button_style(tokens));
            if ready {
                b = b.on_press(Message::ExecuteInstallStaged);
            }
            b
        }
    };

    content = content.push(
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            action_btn,
        ]
        .spacing(10),
    );

    center_modal(tokens, 832.0, content.into())
}

fn push_bundle_selector<'a>(
    mut col: iced::widget::Column<'a, Message>,
    tokens: UiTokens,
    s: Strings,
    modal: &'a InstallModalState,
) -> iced::widget::Column<'a, Message> {
    if let Some(bundle) = &modal.staged_bundle {
        let total = bundle.candidates.len();
        let selected = modal.selected_candidate_indices.len();

        col = col.push(selection_header_bar(
            tokens,
            s,
            s.select_candidates,
            selected,
            total,
            Message::InstallSelectAllCandidates,
            Message::InstallClearCandidates,
        ));

        let mut list = column![].spacing(6);
        for (idx, cand) in bundle.candidates.iter().enumerate() {
            let checked = modal.selected_candidate_indices.contains(&idx);
            let check_box = checkbox_indicator(
                tokens,
                checked,
                ui_icon(UiIcon::Check, 11.0, tokens.primary_fg),
            );

            let meta_line = if cand.rel_path == "." || cand.rel_path == cand.dir_name {
                format!("{} · {} files", cand.dir_name, cand.file_count)
            } else {
                format!("{} · {} files", cand.rel_path, cand.file_count)
            };

            let desc_text = if cand.description.trim().is_empty() {
                "—".to_string()
            } else {
                truncate_single_line(&cand.description, 108)
            };

            let item = button(
                row![
                    check_box,
                    column![
                        row![
                            ui_text(&cand.display_name)
                                .size(13)
                                .font(FONT_UI_BOLD)
                                .color(tokens.text_primary),
                            Space::with_width(Length::Fill),
                            mono_text(meta_line)
                                .size(10)
                                .color(tokens.text_muted),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        ui_text(desc_text).size(11).color(tokens.text_secondary),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([9, 12])
            .style(selectable_row_style(tokens, checked))
            .on_press(Message::InstallToggleCandidate(idx));
            list = list.push(item);
        }

        col = col.push(
            container(
                scrollable(list)
                    .style(thin_scrollable_style(tokens))
                    .height(Length::Fixed(245.0)),
            )
            .padding(8)
            .width(Length::Fill)
            .style(list_well_style(tokens)),
        );
    }
    col
}

/// 自定义 Agent 规则弹窗
pub fn view_custom_agent_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    form: &'a CustomAgentForm,
) -> Element<'a, Message> {
    let fmt_label = match form.mcp_format_idx {
        1 => McpFormat::JsonServers.label(),
        2 => McpFormat::TomlMcpServers.label(),
        3 => McpFormat::OpencodeJson.label(),
        _ => McpFormat::JsonMcpServers.label(),
    };
    let toggle_label = match form.mcp_toggle_idx {
        0 => "Native enabled=true/false",
        1 => "Native disabled=true/false",
        _ => "Managed Stash (Safe)",
    };

    let mut card = column![
        modal_header(
            tokens,
            Some(agent_brand_badge("custom", tokens, 24.0, false)),
            s.modal_custom_agent_title,
            None,
        ),
        divider(tokens),
        section_eyebrow(s.field_agent_id, tokens),
        text_input("my-agent", &form.id)
            .on_input(Message::CustomIdChanged)
            .style(modern_input_style(tokens))
            .font(FONT_MONO)
            .padding([8, 12]),
        section_eyebrow(s.field_agent_name, tokens),
        text_input("My Custom Agent", &form.name)
            .on_input(Message::CustomNameChanged)
            .style(modern_input_style(tokens))
            .padding([8, 12]),
        section_eyebrow(s.field_short_tag, tokens),
        text_input("MY", &form.short_tag)
            .on_input(Message::CustomTagChanged)
            .style(modern_input_style(tokens))
            .font(FONT_MONO)
            .padding([8, 12])
            .width(Length::Fixed(110.0)),
        section_eyebrow(s.field_skills_dir, tokens),
        row![
            text_input("C:\\Users\\...\\.my-agent\\skills", &form.skills_dir)
                .on_input(Message::CustomSkillsDirChanged)
                .style(modern_input_style(tokens))
                .font(FONT_MONO)
                .padding([8, 12])
                .width(Length::Fill),
            button(text(s.btn_browse).size(12))
                .padding([8, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::PickCustomSkillsDir),
        ]
        .spacing(8),
        section_eyebrow(s.field_mcp_path, tokens),
        row![
            text_input("C:\\Users\\...\\.my-agent\\mcp.json", &form.mcp_config_path)
                .on_input(Message::CustomMcpPathChanged)
                .style(modern_input_style(tokens))
                .font(FONT_MONO)
                .padding([8, 12])
                .width(Length::Fill),
            button(text(s.btn_browse).size(12))
                .padding([8, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::PickCustomMcpFile),
        ]
        .spacing(8),
        row![
            column![
                section_eyebrow(s.field_mcp_format, tokens),
                button(text(fmt_label).size(12))
                    .padding([7, 13])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::CycleCustomMcpFormat),
            ]
            .spacing(5),
            column![
                section_eyebrow(s.field_mcp_toggle, tokens),
                button(text(toggle_label).size(12))
                    .padding([7, 13])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::CycleCustomMcpToggle),
            ]
            .spacing(5),
        ]
        .spacing(16),
    ]
    .spacing(9)
    .width(Length::Fill);

    if let Some(err) = &form.error {
        card = card.push(text(err).size(12).color(tokens.danger));
    }

    card = card.push(
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            button(text(s.btn_save).size(13).font(FONT_UI_BOLD))
                .padding([9, 18])
                .style(primary_button_style(tokens))
                .on_press(Message::SaveCustomAgent),
        ]
        .spacing(10),
    );

    center_modal(tokens, 652.0, card.into())
}

fn center_modal<'a>(
    tokens: UiTokens,
    max_width: f32,
    inner: Element<'a, Message>,
) -> Element<'a, Message> {
    container(
        container(inner)
            .padding(26)
            .width(Length::Fill)
            .max_width(max_width)
            .style(modal_card_style(tokens)),
    )
    .padding(24)
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

fn short_hash(h: &str) -> &str {
    if h.len() >= 10 {
        &h[..10]
    } else {
        h
    }
}

/// 开启托管模式 / 增量归集预检与同名冲突解决弹窗
pub fn view_managed_enable_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a ManagedEnableModalState,
) -> Element<'a, Message> {
    let plan = &modal.plan;
    let title = if plan.already_enabled {
        s.modal_managed_absorb_title
    } else {
        s.modal_managed_enable_title
    };
    let confirm_lbl = if plan.already_enabled {
        s.btn_managed_confirm_absorb
    } else {
        s.btn_managed_confirm_enable
    };

    let mut summary_row = row![
        kpi_chip(
            format!("{} → {}", plan.total_skill_occurrences, plan.unique_skill_groups),
            "Skills",
            tokens.text_primary,
            tokens,
        ),
        kpi_chip(
            format!("{} → {}", plan.total_mcp_occurrences, plan.unique_mcp_groups),
            "MCP",
            tokens.text_primary,
            tokens,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if plan.broken_links_to_repair > 0 {
        summary_row = summary_row.push(kpi_chip(
            plan.broken_links_to_repair.to_string(),
            "Repair",
            tokens.warning,
            tokens,
        ));
    }
    if plan.skipped_external_symlinks > 0 {
        summary_row = summary_row.push(kpi_chip(
            plan.skipped_external_symlinks.to_string(),
            "Ext Symlinks",
            tokens.text_secondary,
            tokens,
        ));
    }

    let backup_notice = container(
        row![
            ui_icon(UiIcon::Shield, 13.0, tokens.accent),
            ui_text(s.modal_managed_enable_backup_hint)
                .size(11)
                .color(tokens.accent),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .width(Length::Fill)
    .style(badge_style(tokens.accent_soft, tokens.accent));

    let mut body = column![summary_row, backup_notice].spacing(10);

    if !plan.has_conflicts() {
        body = body.push(
            container(
                row![
                    ui_icon(UiIcon::Check, 13.0, tokens.success),
                    ui_text(s.modal_managed_no_conflicts)
                        .size(12)
                        .color(tokens.success),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(badge_style(tokens.success_soft, tokens.success)),
        );
    } else {
        body = body.push(section_eyebrow(s.modal_managed_conflicts_title, tokens));

        let mut conflict_list = column![].spacing(10);

        for c in &plan.skill_conflicts {
            let current = modal
                .resolutions
                .skills
                .get(&c.canonical_key)
                .unwrap_or(&c.default_choice);

            let mut item_col = column![
                row![
                    container(
                        mono_text("Skill")
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([1, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                    ui_text(&c.display_name)
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    mono_text(&c.dir_name)
                        .size(11)
                        .color(tokens.text_muted),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            ]
            .spacing(6);

            for v in &c.variants {
                let is_selected = matches!(
                    current,
                    ManagedConflictChoice::KeepAgent(id) if id == &v.agent_id
                );
                let agent_label = if v.agent_id == HUB_VARIANT_AGENT_ID {
                    s.btn_managed_keep_hub.to_string()
                } else {
                    v.agent_name.clone()
                };
                let time_str = v
                    .modified_at
                    .map(|dt| dt.with_timezone(&Local).format("%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| "—".to_string());
                let status_str = if v.enabled {
                    s.status_enabled
                } else {
                    s.status_disabled
                };
                let detail = format!(
                    "#{} · {} files · {} · {}",
                    short_hash(&v.content_hash),
                    v.file_count,
                    status_str,
                    time_str
                );
                let row_inner = row![
                    checkbox_indicator(
                        tokens,
                        is_selected,
                        ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                    ),
                    agent_brand_badge(&v.agent_id, tokens, 18.0, false),
                    ui_text(agent_label)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    Space::with_width(Length::Fill),
                    mono_text(detail).size(10).color(tokens.text_muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                item_col = item_col.push(
                    button(row_inner)
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(selectable_row_style(tokens, is_selected))
                        .on_press(Message::ManagedSetSkillChoice(
                            c.canonical_key.clone(),
                            ManagedConflictChoice::KeepAgent(v.agent_id.clone()),
                        )),
                );
            }

            let split_selected = matches!(current, ManagedConflictChoice::SplitAll);
            item_col = item_col.push(
                button(
                    row![
                        checkbox_indicator(
                            tokens,
                            split_selected,
                            ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                        ),
                        text(s.btn_managed_split_all)
                            .size(12)
                            .color(tokens.text_secondary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(selectable_row_style(tokens, split_selected))
                .on_press(Message::ManagedSetSkillChoice(
                    c.canonical_key.clone(),
                    ManagedConflictChoice::SplitAll,
                )),
            );

            conflict_list = conflict_list.push(
                container(item_col)
                    .padding(12)
                    .width(Length::Fill)
                    .style(surface_card_style(tokens, false)),
            );
        }

        for c in &plan.mcp_conflicts {
            let current = modal
                .resolutions
                .mcps
                .get(&c.canonical_key)
                .unwrap_or(&c.default_choice);

            let mut item_col = column![
                row![
                    container(
                        mono_text("MCP")
                            .size(10)
                            .color(tokens.warning)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([1, 7])
                    .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                    ui_text(&c.name)
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                ]
                .spacing(7)
                .align_y(Alignment::Center),
            ]
            .spacing(6);

            for v in &c.variants {
                let is_selected = matches!(
                    current,
                    ManagedConflictChoice::KeepAgent(id) if id == &v.agent_id
                );
                let agent_label = if v.agent_id == HUB_VARIANT_AGENT_ID {
                    s.btn_managed_keep_hub.to_string()
                } else {
                    v.agent_name.clone()
                };
                let status_str = if v.enabled {
                    s.status_enabled
                } else {
                    s.status_disabled
                };
                let summary_trunc = truncate_single_line(&v.summary, 48);
                let detail = format!(
                    "{} · {} · {} kv · {}",
                    v.transport.kind_label(),
                    summary_trunc,
                    v.env_or_header_count,
                    status_str
                );
                let row_inner = row![
                    checkbox_indicator(
                        tokens,
                        is_selected,
                        ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                    ),
                    agent_brand_badge(&v.agent_id, tokens, 18.0, false),
                    ui_text(agent_label)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    Space::with_width(Length::Fill),
                    mono_text(detail).size(10).color(tokens.text_muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                item_col = item_col.push(
                    button(row_inner)
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(selectable_row_style(tokens, is_selected))
                        .on_press(Message::ManagedSetMcpChoice(
                            c.canonical_key.clone(),
                            ManagedConflictChoice::KeepAgent(v.agent_id.clone()),
                        )),
                );
            }

            let split_selected = matches!(current, ManagedConflictChoice::SplitAll);
            item_col = item_col.push(
                button(
                    row![
                        checkbox_indicator(
                            tokens,
                            split_selected,
                            ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                        ),
                        text(s.btn_managed_split_all)
                            .size(12)
                            .color(tokens.text_secondary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(selectable_row_style(tokens, split_selected))
                .on_press(Message::ManagedSetMcpChoice(
                    c.canonical_key.clone(),
                    ManagedConflictChoice::SplitAll,
                )),
            );

            conflict_list = conflict_list.push(
                container(item_col)
                    .padding(12)
                    .width(Length::Fill)
                    .style(surface_card_style(tokens, false)),
            );
        }

        body = body.push(
            container(
                scrollable(conflict_list)
                    .style(thin_scrollable_style(tokens))
                    .height(Length::Fixed(320.0)),
            )
            .padding(8)
            .width(Length::Fill)
            .style(list_well_style(tokens)),
        );
    }

    if let Some(err) = &modal.error {
        body = body.push(
            container(ui_text(err).size(12).color(tokens.danger))
                .padding([7, 11])
                .width(Length::Fill)
                .style(badge_style(tokens.danger_soft, tokens.danger)),
        );
    }

    let mut cancel_btn = button(text(s.btn_cancel).size(13))
        .padding([8, 15])
        .style(subtle_button_style(tokens, false));
    let mut confirm_btn = button(
        text(if app.managed_op_in_progress {
            s.bg_managed_migrating
        } else {
            confirm_lbl
        })
        .size(13)
        .font(FONT_UI_BOLD),
    )
    .padding([8, 18])
    .style(primary_button_style(tokens));

    if !app.managed_op_in_progress {
        cancel_btn = cancel_btn.on_press(Message::CloseModal);
        confirm_btn = confirm_btn.on_press(Message::ConfirmEnableManagedMode);
    }

    let card = column![
        modal_header(
            tokens,
            Some(ui_icon(UiIcon::Link, 18.0, tokens.accent)),
            title,
            None,
        ),
        divider(tokens),
        body,
        row![Space::with_width(Length::Fill), cancel_btn, confirm_btn]
            .spacing(10)
            .align_y(Alignment::Center),
    ]
    .spacing(13)
    .width(Length::Fill);

    center_modal(tokens, 812.0, card.into())
}

/// 关闭托管模式（实体化还原）确认弹窗
pub fn view_managed_disable_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let mut cancel_btn = button(text(s.btn_cancel).size(13))
        .padding([8, 15])
        .style(subtle_button_style(tokens, false));
    let mut confirm_btn = button(
        text(if app.managed_op_in_progress {
            s.bg_managed_migrating
        } else {
            s.btn_managed_confirm_disable
        })
        .size(13)
        .font(FONT_UI_BOLD),
    )
    .padding([8, 18])
    .style(danger_button_style(tokens));

    if !app.managed_op_in_progress {
        cancel_btn = cancel_btn.on_press(Message::CloseModal);
        confirm_btn = confirm_btn.on_press(Message::ConfirmDisableManagedMode);
    }

    let card = column![
        modal_header(
            tokens,
            Some(ui_icon(UiIcon::Shield, 18.0, tokens.warning)),
            s.modal_managed_disable_title,
            None,
        ),
        divider(tokens),
        container(
            ui_text(s.modal_managed_disable_desc)
                .size(12)
                .color(tokens.text_secondary),
        )
        .padding(14)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        row![Space::with_width(Length::Fill), cancel_btn, confirm_btn]
            .spacing(10)
            .align_y(Alignment::Center),
    ]
    .spacing(14)
    .width(Length::Fill);

    center_modal(tokens, 652.0, card.into())
}

/// 跨全端统一删除 Skills 二次确认弹窗（支持单条与批量）
pub fn view_matrix_delete_skills_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    modal: &'a MatrixDeleteSkillsModalState,
    deleting: bool,
) -> Element<'a, Message> {
    let total = modal.items.len();
    let mut list_col = column![].spacing(6);
    for (dir_name, display_name, is_managed, agent_cnt) in &modal.items {
        let mut r = row![
            ui_text(display_name)
                .size(12)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            mono_text(dir_name).size(11).color(tokens.text_muted),
            Space::with_width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if *is_managed {
            r = r.push(
                container(
                    text(s.badge_managed)
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
            );
        }
        r = r.push(
            container(
                mono_text(format!("{agent_cnt} Agents"))
                    .size(10)
                    .color(tokens.text_secondary)
                    .wrapping(text::Wrapping::None),
            )
            .padding([1, 6])
            .style(pill_badge_style(tokens.bg_surface, tokens.border_strong)),
        );
        list_col = list_col.push(r);
    }

    let mut cancel_btn = button(text(s.btn_cancel).size(13))
        .padding([8, 15])
        .style(subtle_button_style(tokens, false));
    let mut perm_btn = button(text(format!("{} ({total})", s.btn_delete_permanent)).size(13))
        .padding([8, 15])
        .style(danger_button_style(tokens));
    let mut trash_btn = button(
        text(format!("{} ({total})", s.btn_move_trash))
            .size(13)
            .font(FONT_UI_BOLD),
    )
    .padding([8, 15])
    .style(primary_button_style(tokens));

    if !deleting {
        cancel_btn = cancel_btn.on_press(Message::CloseModal);
        perm_btn = perm_btn.on_press(Message::ConfirmMatrixDeleteSkills { permanent: true });
        trash_btn = trash_btn.on_press(Message::ConfirmMatrixDeleteSkills { permanent: false });
    }

    let card = column![
        row![
            text(format!("{} ({total})", s.modal_unified_delete_skills_title))
                .size(18)
                .font(FONT_UI_BOLD)
                .color(tokens.danger),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center),
        divider(tokens),
        text(s.modal_unified_delete_skills_desc)
            .size(12)
            .color(tokens.text_secondary),
        container(
            scrollable(list_col)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed((total as f32 * 30.0 + 18.0).clamp(76.0, 260.0))),
        )
        .padding(12)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        row![Space::with_width(Length::Fill), cancel_btn, perm_btn, trash_btn]
            .spacing(10)
            .align_y(Alignment::Center),
    ]
    .spacing(14)
    .width(Length::Fill);

    center_modal(tokens, 692.0, card.into())
}

/// 跨全端统一删除 MCP 二次确认弹窗（支持单条与批量）
pub fn view_matrix_delete_mcps_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    modal: &'a MatrixDeleteMcpsModalState,
    deleting: bool,
) -> Element<'a, Message> {
    let total = modal.items.len();
    let mut list_col = column![].spacing(6);
    for (server_name, summary, is_managed, agent_cnt) in &modal.items {
        let mut r = row![
            ui_text(server_name)
                .size(12)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            mono_text(truncate_single_line(summary, 40))
                .size(10)
                .color(tokens.text_muted),
            Space::with_width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if *is_managed {
            r = r.push(
                container(
                    text(s.badge_managed)
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
            );
        }
        r = r.push(
            container(
                mono_text(format!("{agent_cnt} Agents"))
                    .size(10)
                    .color(tokens.text_secondary)
                    .wrapping(text::Wrapping::None),
            )
            .padding([1, 6])
            .style(pill_badge_style(tokens.bg_surface, tokens.border_strong)),
        );
        list_col = list_col.push(r);
    }

    let mut cancel_btn = button(text(s.btn_cancel).size(13))
        .padding([8, 15])
        .style(subtle_button_style(tokens, false));
    let mut perm_btn = button(text(format!("{} ({total})", s.btn_delete_permanent)).size(13))
        .padding([8, 15])
        .style(danger_button_style(tokens));
    let mut trash_btn = button(
        text(format!("{} ({total})", s.btn_move_trash))
            .size(13)
            .font(FONT_UI_BOLD),
    )
    .padding([8, 15])
    .style(primary_button_style(tokens));

    if !deleting {
        cancel_btn = cancel_btn.on_press(Message::CloseModal);
        perm_btn = perm_btn.on_press(Message::ConfirmMatrixDeleteMcps { permanent: true });
        trash_btn = trash_btn.on_press(Message::ConfirmMatrixDeleteMcps { permanent: false });
    }

    let card = column![
        row![
            text(format!("{} ({total})", s.modal_unified_delete_mcps_title))
                .size(18)
                .font(FONT_UI_BOLD)
                .color(tokens.danger),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center),
        divider(tokens),
        text(s.modal_unified_delete_mcps_desc)
            .size(12)
            .color(tokens.text_secondary),
        container(
            scrollable(list_col)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed((total as f32 * 30.0 + 18.0).clamp(76.0, 260.0))),
        )
        .padding(12)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        row![Space::with_width(Length::Fill), cancel_btn, perm_btn, trash_btn]
            .spacing(10)
            .align_y(Alignment::Center),
    ]
    .spacing(14)
    .width(Length::Fill);

    center_modal(tokens, 692.0, card.into())
}
