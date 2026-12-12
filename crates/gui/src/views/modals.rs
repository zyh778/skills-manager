use crate::app::{
    ConflictModalState, CopyModalState, CustomAgentForm, DeleteModalState, InstallModalState,
    InstallTab, Message, SkillsManagerApp,
};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, ui_icon, UiIcon};
use crate::theme::{
    danger_button_style, modal_card_style, modern_input_style, nav_button_style,
    primary_button_style, recessed_track_style, segmented_button_style, subtle_button_style,
    surface_card_style, thin_scrollable_style, UiTokens,
};
use iced::widget::{
    button, column, container, horizontal_rule, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Element, Length};
use skills_manager_core::{ConflictResolution, McpFormat, Scope, SkillOrigin};

/// 一键复制到其他 Agent 弹窗（展示各目标 Agent 真实品牌图标与作用域）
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
        format!("已选 {} 个 Skills", modal.sources.len())
    };

    let mut scope_row = row![
        button(
            row![
                ui_icon(
                    UiIcon::Globe,
                    12.0,
                    if modal.target_scope == Scope::Global {
                        tokens.accent
                    } else {
                        tokens.text_muted
                    }
                ),
                text(s.scope_global).size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([6, 11])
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
                            tokens.accent
                        } else {
                            tokens.text_muted
                        }
                    ),
                    text(sc.display_label()).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([6, 11])
            .style(subtle_button_style(tokens, active))
            .on_press(Message::CopyModalScopeChanged(sc)),
        );
    }

    let target_agents = app
        .engine
        .discover_agents(&modal.target_scope, &app.settings);

    let mut agents_grid = column![].spacing(6);
    for agent in target_agents
        .into_iter()
        .filter(|a| a.supports_skills() && (a.detected || app.settings.show_uninstalled_agents))
    {
        if modal.sources.len() == 1
            && modal.target_scope == app.active_scope
            && agent.id == modal.sources[0].agent_id
            && !modal.sources[0].origin.is_read_only()
        {
            continue;
        }
        let checked = modal.selected_target_ids.contains(&agent.id);
        let path_preview = agent
            .primary_skills_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let check_box = container(if checked {
            ui_icon(UiIcon::Check, 12.0, tokens.accent)
        } else {
            Space::with_width(Length::Fixed(12.0)).into()
        })
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .center_x(Length::Fixed(18.0))
        .center_y(Length::Fixed(18.0))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(if checked {
                tokens.accent_soft
            } else {
                tokens.bg_recessed
            })),
            border: iced::Border {
                color: if checked {
                    tokens.accent
                } else {
                    tokens.border_strong
                },
                width: 1.0,
                radius: 5.0.into(),
            },
            ..Default::default()
        });

        let btn_content = row![
            check_box,
            agent_brand_badge(&agent.id, tokens, 30.0, !agent.detected),
            column![
                text(agent.name.clone()).size(13).color(tokens.text_primary),
                text(path_preview).size(10).color(tokens.text_muted),
            ]
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        agents_grid = agents_grid.push(
            button(btn_content)
                .width(Length::Fill)
                .padding([8, 12])
                .style(nav_button_style(tokens, checked))
                .on_press(Message::CopyModalToggleTarget(agent.id)),
        );
    }

    let run_label = format!("{} ({})", s.modal_copy_run, modal.selected_target_ids.len());
    let mut run_btn = button(text(run_label).size(13))
        .padding([9, 18])
        .style(primary_button_style(tokens));
    if !modal.selected_target_ids.is_empty() {
        run_btn = run_btn.on_press(Message::ExecuteCopyModal);
    }

    let card = column![
        text(s.modal_copy_title).size(18).color(tokens.text_primary),
        text(source_summary).size(13).color(tokens.accent),
        horizontal_rule(1),
        text(s.modal_copy_target_scope)
            .size(12)
            .color(tokens.text_secondary),
        scope_row,
        text(s.modal_copy_select_targets)
            .size(12)
            .color(tokens.text_secondary),
        scrollable(agents_grid)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fixed(290.0)),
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
    .spacing(11)
    .max_width(600);

    center_modal(tokens, card.into())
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
            text(format!("Skill: {}", conflict.dir_name))
                .size(14)
                .color(tokens.text_primary),
            text(format!(
                "目标 Agent: {} ({})",
                conflict.target_agent_name, state_hint
            ))
            .size(12)
            .color(tokens.text_secondary),
            text(format!("目标路径: {}", conflict.target_path.display()))
                .size(11)
                .color(tokens.text_muted),
            text(format!(
                "源 SHA-256: {src_short}   ≠   目标 SHA-256: {dst_short}"
            ))
            .size(11)
            .color(tokens.warning),
        ]
        .spacing(5),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    let card = column![
        text(s.modal_conflict_title).size(18).color(tokens.warning),
        text(s.modal_conflict_desc)
            .size(13)
            .color(tokens.text_secondary),
        info_card,
        row![
            button(text(s.btn_overwrite_backup).size(12))
                .padding([9, 13])
                .style(primary_button_style(tokens))
                .on_press(Message::ResolveConflict(
                    ConflictResolution::OverwriteWithBackup
                )),
            button(text(s.btn_rename_keep).size(12))
                .padding([9, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ResolveConflict(ConflictResolution::Rename)),
            button(text(s.btn_skip).size(12))
                .padding([9, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ResolveConflict(ConflictResolution::Skip)),
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(12))
                .padding([9, 13])
                .style(danger_button_style(tokens))
                .on_press(Message::CancelCopyQueue),
        ]
        .spacing(8),
    ]
    .spacing(13)
    .max_width(620);

    center_modal(tokens, card.into())
}

/// 删除 Skill 二次确认弹窗
pub fn view_delete_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    modal: &'a DeleteModalState,
) -> Element<'a, Message> {
    let is_symlink = matches!(modal.skill.origin, SkillOrigin::Symlink { .. });

    let mut actions = row![Space::with_width(Length::Fill)].spacing(10);
    actions = actions.push(
        button(text(s.btn_cancel).size(13))
            .padding([8, 15])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::CloseModal),
    );
    if is_symlink {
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
            button(text(s.btn_move_trash).size(13))
                .padding([8, 15])
                .style(primary_button_style(tokens))
                .on_press(Message::ConfirmDeleteSkill { permanent: false }),
        );
    }

    let card = column![
        text(s.modal_delete_title).size(18).color(tokens.danger),
        horizontal_rule(1),
        row![
            agent_brand_badge(&modal.skill.agent_id, tokens, 34.0, false),
            column![
                text(format!(
                    "{} ({})",
                    modal.skill.display_name, modal.skill.dir_name
                ))
                .size(14)
                .color(tokens.text_primary),
                text(modal.skill.path.display().to_string())
                    .size(11)
                    .color(tokens.text_muted),
            ]
            .spacing(3),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        actions,
    ]
    .spacing(13)
    .max_width(560);

    center_modal(tokens, card.into())
}

/// 安装或新建 Skill 弹窗（本地目录/ZIP、Git URL、新建模板）
pub fn view_install_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a InstallModalState,
) -> Element<'a, Message> {
    let tabs = container(
        row![
            button(text(s.install_tab_local).size(12))
                .padding([6, 14])
                .style(segmented_button_style(
                    tokens,
                    modal.tab == InstallTab::Local
                ))
                .on_press(Message::InstallTabChanged(InstallTab::Local)),
            button(text(s.install_tab_git).size(12))
                .padding([6, 14])
                .style(segmented_button_style(tokens, modal.tab == InstallTab::Git))
                .on_press(Message::InstallTabChanged(InstallTab::Git)),
            button(text(s.install_tab_template).size(12))
                .padding([6, 14])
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

    let mut target_row = row![].spacing(6);
    for agent in app
        .snapshot
        .agents
        .iter()
        .filter(|a| a.supports_skills() && (a.detected || app.settings.show_uninstalled_agents))
    {
        let active = modal.target_agent_ids.contains(&agent.id);
        target_row = target_row.push(
            button(
                row![
                    agent_brand_badge(&agent.id, tokens, 20.0, !active && !agent.detected),
                    text(&agent.name).size(11),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(subtle_button_style(tokens, active))
            .on_press(Message::InstallToggleTargetAgent(agent.id.clone())),
        );
    }

    let mut content = column![
        text(s.modal_install_title)
            .size(18)
            .color(tokens.text_primary),
        tabs,
        horizontal_rule(1),
    ]
    .spacing(11)
    .max_width(700);

    match modal.tab {
        InstallTab::Local => {
            content = content.push(
                row![
                    button(text(s.btn_pick_dir).size(12))
                        .padding([8, 14])
                        .style(primary_button_style(tokens))
                        .on_press(Message::InstallPickLocalDir),
                    button(text(s.btn_pick_zip).size(12))
                        .padding([8, 14])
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
                .size(12),
            )
            .padding([8, 15])
            .style(primary_button_style(tokens));
            if !modal.fetching && !modal.git_url.trim().is_empty() {
                fetch_btn = fetch_btn.on_press(Message::InstallFetchGit);
            }
            content = content.push(
                row![
                    text_input(s.git_url_placeholder, &modal.git_url)
                        .on_input(Message::InstallGitUrlChanged)
                        .style(modern_input_style(tokens))
                        .padding([8, 12])
                        .size(13)
                        .width(Length::Fill),
                    fetch_btn,
                ]
                .spacing(8),
            );
            content = push_bundle_selector(content, tokens, s, modal);
        }
        InstallTab::Template => {
            content = content
                .push(text(s.field_dir_name).size(12).color(tokens.text_secondary))
                .push(
                    text_input("my-new-skill", &modal.tpl_dir_name)
                        .on_input(Message::InstallTplDirChanged)
                        .style(modern_input_style(tokens))
                        .padding([8, 12]),
                )
                .push(
                    text(s.field_display_name)
                        .size(12)
                        .color(tokens.text_secondary),
                )
                .push(
                    text_input("My New Skill", &modal.tpl_display_name)
                        .on_input(Message::InstallTplNameChanged)
                        .style(modern_input_style(tokens))
                        .padding([8, 12]),
                )
                .push(
                    text(s.field_description)
                        .size(12)
                        .color(tokens.text_secondary),
                )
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
        .push(
            text(s.select_target_agents)
                .size(12)
                .color(tokens.text_secondary),
        )
        .push(
            scrollable(target_row)
                .style(thin_scrollable_style(tokens))
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::default(),
                ))
                .width(Length::Fill),
        );

    if let Some(err) = &modal.error {
        content = content.push(text(err).size(12).color(tokens.danger));
    }

    let action_btn = match modal.tab {
        InstallTab::Template => {
            let mut b = button(text(s.btn_create_template).size(13))
                .padding([9, 16])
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
                .size(13),
            )
            .padding([9, 16])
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

    center_modal(tokens, content.into())
}

fn push_bundle_selector<'a>(
    mut col: iced::widget::Column<'a, Message>,
    tokens: UiTokens,
    s: Strings,
    modal: &'a InstallModalState,
) -> iced::widget::Column<'a, Message> {
    if let Some(bundle) = &modal.staged_bundle {
        col = col.push(
            text(format!(
                "{}（{}，共 {} 项）",
                s.select_candidates,
                bundle.source_label,
                bundle.candidates.len()
            ))
            .size(12)
            .color(tokens.accent),
        );
        let mut list = column![].spacing(6);
        for (idx, cand) in bundle.candidates.iter().enumerate() {
            let checked = modal.selected_candidate_indices.contains(&idx);
            let item = button(
                row![
                    if checked {
                        ui_icon(UiIcon::Check, 13.0, tokens.accent)
                    } else {
                        Space::with_width(Length::Fixed(13.0)).into()
                    },
                    column![
                        row![
                            text(&cand.display_name)
                                .size(13)
                                .color(tokens.text_primary),
                            text(format!("({}) · {} files", cand.dir_name, cand.file_count))
                                .size(11)
                                .color(tokens.text_muted),
                        ]
                        .spacing(8),
                        text(&cand.description)
                            .size(11)
                            .color(tokens.text_secondary),
                    ]
                    .spacing(2),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 11])
            .style(nav_button_style(tokens, checked))
            .on_press(Message::InstallToggleCandidate(idx));
            list = list.push(item);
        }
        col = col.push(
            scrollable(list)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed(190.0)),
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
        row![
            agent_brand_badge("custom", tokens, 34.0, false),
            text(s.modal_custom_agent_title)
                .size(18)
                .color(tokens.text_primary),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        horizontal_rule(1),
        text(s.field_agent_id).size(12).color(tokens.text_secondary),
        text_input("my-agent", &form.id)
            .on_input(Message::CustomIdChanged)
            .style(modern_input_style(tokens))
            .padding([8, 12]),
        text(s.field_agent_name)
            .size(12)
            .color(tokens.text_secondary),
        text_input("My Custom Agent", &form.name)
            .on_input(Message::CustomNameChanged)
            .style(modern_input_style(tokens))
            .padding([8, 12]),
        text(s.field_short_tag)
            .size(12)
            .color(tokens.text_secondary),
        text_input("MY", &form.short_tag)
            .on_input(Message::CustomTagChanged)
            .style(modern_input_style(tokens))
            .padding([8, 12])
            .width(Length::Fixed(110.0)),
        text(s.field_skills_dir)
            .size(12)
            .color(tokens.text_secondary),
        row![
            text_input("C:\\Users\\...\\.my-agent\\skills", &form.skills_dir)
                .on_input(Message::CustomSkillsDirChanged)
                .style(modern_input_style(tokens))
                .padding([8, 12])
                .width(Length::Fill),
            button(text(s.btn_browse).size(12))
                .padding([8, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::PickCustomSkillsDir),
        ]
        .spacing(8),
        text(s.field_mcp_path).size(12).color(tokens.text_secondary),
        row![
            text_input("C:\\Users\\...\\.my-agent\\mcp.json", &form.mcp_config_path)
                .on_input(Message::CustomMcpPathChanged)
                .style(modern_input_style(tokens))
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
                text(s.field_mcp_format)
                    .size(12)
                    .color(tokens.text_secondary),
                button(text(fmt_label).size(12))
                    .padding([7, 13])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::CycleCustomMcpFormat),
            ]
            .spacing(4),
            column![
                text(s.field_mcp_toggle)
                    .size(12)
                    .color(tokens.text_secondary),
                button(text(toggle_label).size(12))
                    .padding([7, 13])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::CycleCustomMcpToggle),
            ]
            .spacing(4),
        ]
        .spacing(16),
    ]
    .spacing(9)
    .max_width(580);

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
            button(text(s.btn_save).size(13))
                .padding([9, 18])
                .style(primary_button_style(tokens))
                .on_press(Message::SaveCustomAgent),
        ]
        .spacing(10),
    );

    center_modal(tokens, card.into())
}

fn center_modal<'a>(tokens: UiTokens, inner: Element<'a, Message>) -> Element<'a, Message> {
    container(container(inner).padding(24).style(modal_card_style(tokens)))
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
