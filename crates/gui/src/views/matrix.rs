use crate::app::{MatrixTab, Message, SkillsManagerApp};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    checkbox_indicator, danger_button_style, ghost_danger_button_style, hero_panel_style, kpi_chip,
    modern_input_style, mono_text, nav_button_style, pill_badge_style, primary_button_style,
    recessed_track_style, segmented_button_style, status_pill_button_style, subtle_button_style,
    surface_card_style, thin_scrollable_style, ui_text, UiTokens, FONT_UI_BOLD,
};
use iced::widget::{button, column, container, row, scrollable, text, text_input, tooltip, Space};
use iced::{Alignment, Element, Length};
use skills_manager_core::{AgentProfile, McpServerEntry, Scope, SkillEntry, HUB_VARIANT_AGENT_ID};
use std::collections::{BTreeMap, HashMap, HashSet};

/// 跨 Agent 矩阵总览视图（仅展示本机已安装 Agent + 精密遥测顶栏）
pub fn view_matrix<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let detected_agents = app.snapshot.agents.iter().filter(|a| a.detected).count();
    let unique_skills: HashSet<String> = app
        .snapshot
        .skills
        .iter()
        .chain(app.snapshot.hub_only_skills.iter())
        .map(|sk| sk.canonical_key())
        .collect();
    let unique_mcps: HashSet<String> = app
        .snapshot
        .mcp_servers
        .iter()
        .chain(app.snapshot.hub_only_mcps.iter())
        .map(|m| m.canonical_key())
        .collect();

    let total_updates = app.count_actionable_updates(None);
    let mut header_actions = row![].spacing(8).align_y(Alignment::Center);

    if matches!(app.active_scope, Scope::Global) {
        let managed_ov = &app.snapshot.managed;
        if managed_ov.enabled {
            let needs_sync = managed_ov.unmanaged_skill_count
                + managed_ov.unmanaged_mcp_count
                + managed_ov.broken_link_count;
            if needs_sync > 0 && !app.managed_op_in_progress {
                header_actions = header_actions.push(
                    button(
                        row![
                            ui_icon(UiIcon::Link, 12.0, tokens.warning),
                            text(format!("{} (+{needs_sync})", s.badge_managed))
                                .size(11)
                                .font(FONT_UI_BOLD)
                                .color(tokens.warning)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([7, 11])
                    .style(status_pill_button_style(tokens.warning, tokens.warning_soft))
                    .on_press(Message::OpenManagedEnableModal),
                );
            } else {
                header_actions = header_actions.push(
                    button(
                        row![
                            ui_icon(UiIcon::Link, 12.0, tokens.success),
                            text(s.managed_status_on)
                                .size(11)
                                .font(FONT_UI_BOLD)
                                .color(tokens.success)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([7, 11])
                    .style(status_pill_button_style(tokens.success, tokens.success_soft))
                    .on_press(Message::OpenManagedSettings),
                );
            }
        } else {
            let mut m_btn = button(
                row![
                    ui_icon(UiIcon::Link, 12.0, tokens.text_secondary),
                    text(s.badge_managed)
                        .size(12)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .style(subtle_button_style(tokens, false));
            if !app.managed_op_in_progress {
                m_btn = m_btn.on_press(Message::OpenManagedEnableModal);
            }
            header_actions = header_actions.push(m_btn);
        }
    }

    let mut check_btn = button(
        row![
            ui_icon(UiIcon::Upgrade, 13.0, tokens.text_secondary),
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
    .padding([8, 12])
    .style(subtle_button_style(tokens, false));
    if !app.checking_updates {
        check_btn = check_btn.on_press(Message::CheckUpdatesNow);
    }
    header_actions = header_actions.push(check_btn);

    if total_updates > 0 {
        let mut update_all_btn = button(
            row![
                ui_icon(UiIcon::Upgrade, 13.0, tokens.primary_fg),
                text(if app.updating_in_progress {
                    s.btn_updating.to_string()
                } else {
                    format!("{} ({total_updates})", s.btn_update_all)
                })
                .size(12)
                .font(FONT_UI_BOLD)
                .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 14])
        .style(primary_button_style(tokens));
        if !app.updating_in_progress {
            update_all_btn = update_all_btn.on_press(Message::UpdateAllAvailable {
                agent_filter: None,
            });
        }
        header_actions = header_actions.push(update_all_btn);
    }

    if app.matrix_tab == MatrixTab::Mcp {
        if app.snapshot.agents.iter().any(|a| a.detected && a.supports_mcp()) {
            header_actions = header_actions.push(
                button(
                    row![
                        ui_icon(UiIcon::Plus, 13.0, tokens.primary_fg),
                        text(s.btn_add_mcp.trim_start_matches("+ "))
                            .size(12)
                            .font(FONT_UI_BOLD)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([8, 15])
                .style(primary_button_style(tokens))
                .on_press(Message::OpenMatrixAddMcpModal),
            );
        }
    } else {
        header_actions = header_actions.push(
            button(
                row![
                    ui_icon(UiIcon::Plus, 13.0, tokens.primary_fg),
                    text(s.btn_install_skill.trim_start_matches("+ "))
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 15])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenInstallModal),
        );
    }

    let title_col = column![
        row![
            text(s.nav_matrix)
                .size(20)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary)
                .wrapping(text::Wrapping::None),
            Space::with_width(Length::Fixed(6.0)),
            kpi_chip(
                detected_agents.to_string(),
                "Agents",
                tokens.text_primary,
                tokens,
            ),
            kpi_chip(
                unique_skills.len().to_string(),
                "Skills",
                tokens.text_primary,
                tokens,
            ),
            kpi_chip(
                unique_mcps.len().to_string(),
                "MCP",
                tokens.text_primary,
                tokens,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text(s.matrix_subtitle).size(12).color(tokens.text_muted),
    ]
    .spacing(6)
    .width(Length::Fill);

    let header_inner: Element<'a, Message> = if app.main_content_width() < 920.0 {
        column![title_col, header_actions].spacing(10).into()
    } else {
        row![title_col, header_actions]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
    };

    let header_card = container(header_inner)
        .padding([16, 20])
        .width(Length::Fill)
        .style(hero_panel_style(tokens));

    let seg_tabs = container(
        row![
            button(text(s.tab_skills).size(12).font(FONT_UI_BOLD))
                .padding([6, 16])
                .style(segmented_button_style(
                    tokens,
                    app.matrix_tab == MatrixTab::Skills
                ))
                .on_press(Message::SelectMatrixTab(MatrixTab::Skills)),
            button(text(s.tab_mcp).size(12).font(FONT_UI_BOLD))
                .padding([6, 16])
                .style(segmented_button_style(
                    tokens,
                    app.matrix_tab == MatrixTab::Mcp
                ))
                .on_press(Message::SelectMatrixTab(MatrixTab::Mcp)),
        ]
        .spacing(4),
    )
    .padding(3)
    .style(recessed_track_style(tokens));

    let search_ph = match app.matrix_tab {
        MatrixTab::Skills => s.search_placeholder,
        MatrixTab::Mcp => s.mcp_search_placeholder,
    };

    let mut controls = row![
        seg_tabs,
        Space::with_width(Length::Fixed(8.0)),
        text_input(search_ph, &app.search_query)
            .on_input(Message::SearchChanged)
            .style(modern_input_style(tokens))
            .padding([8, 12])
            .size(13)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let has_any_mcp = !app.snapshot.mcp_servers.is_empty() || !app.snapshot.hub_only_mcps.is_empty();
    if app.matrix_tab == MatrixTab::Mcp && has_any_mcp {
        let probing_label = if app.batch_probe_active && app.batch_probe_total > 0 {
            format!(
                "{} ({}/{})",
                s.btn_probing_all, app.batch_probe_done, app.batch_probe_total
            )
        } else {
            s.btn_probe_all.to_string()
        };
        let mut probe_all_btn = button(
            row![
                ui_icon(
                    UiIcon::Zap,
                    13.0,
                    if app.batch_probe_active {
                        tokens.accent
                    } else {
                        tokens.text_secondary
                    }
                ),
                text(probing_label)
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([8, 13])
        .style(subtle_button_style(tokens, app.batch_probe_active));
        if !app.batch_probe_active {
            probe_all_btn = probe_all_btn.on_press(Message::ProbeAllMatrixMcps);
        }
        controls = controls.push(probe_all_btn);
    }

    // 统一管理批量多选快捷操作条（Skills: 全选/全端启用/全端禁用/统一删除；MCP: 全选/批量探活/全端启用/全端禁用/统一删除）
    let batch_bar: Option<Element<'a, Message>> = match app.matrix_tab {
        MatrixTab::Skills => {
            let sel_cnt = app.matrix_selected_skills.len();
            if sel_cnt > 0 {
                Some(
                    container(
                        row![
                            container(
                                mono_text(format!("{} {sel_cnt}", s.selected_label))
                                    .size(11)
                                    .color(tokens.accent)
                                    .wrapping(text::Wrapping::None),
                            )
                            .padding([3, 9])
                            .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                            button(text(s.btn_select_all).size(11).wrapping(text::Wrapping::None))
                                .padding([5, 10])
                                .style(subtle_button_style(tokens, false))
                                .on_press(Message::MatrixSelectAllVisibleSkills),
                            button(
                                text(s.btn_deselect_all)
                                    .size(11)
                                    .wrapping(text::Wrapping::None),
                            )
                            .padding([5, 10])
                            .style(subtle_button_style(tokens, false))
                            .on_press(Message::MatrixClearSkillSelection),
                            Space::with_width(Length::Fill),
                            button(
                                row![
                                    ui_icon(UiIcon::Check, 11.0, tokens.success),
                                    text(s.btn_enable_all_agents)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([6, 11])
                            .style(status_pill_button_style(tokens.success, tokens.success_soft))
                            .on_press(Message::MatrixBatchToggleSkillsAllAgents {
                                target_enabled: true,
                            }),
                            button(
                                row![
                                    ui_icon(UiIcon::Power, 11.0, tokens.text_secondary),
                                    text(s.btn_disable_all_agents)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([6, 11])
                            .style(subtle_button_style(tokens, false))
                            .on_press(Message::MatrixBatchToggleSkillsAllAgents {
                                target_enabled: false,
                            }),
                            button(
                                row![
                                    ui_icon(UiIcon::Trash, 11.0, tokens.danger),
                                    text(format!("{} ({sel_cnt})", s.btn_unified_delete))
                                        .size(11)
                                        .font(FONT_UI_BOLD)
                                        .wrapping(text::Wrapping::None),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([6, 12])
                            .style(danger_button_style(tokens))
                            .on_press(Message::OpenMatrixBatchDeleteSkillsModal),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(surface_card_style(tokens, true))
                    .into(),
                )
            } else {
                None
            }
        }
        MatrixTab::Mcp => {
            let sel_cnt = app.matrix_selected_mcps.len();
            if sel_cnt > 0 {
                let mut probe_sel_btn = button(
                    row![
                        ui_icon(UiIcon::Zap, 11.0, tokens.accent),
                        text(format!("{} ({sel_cnt})", s.btn_probe_selected))
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(status_pill_button_style(tokens.accent, tokens.accent_soft));
                if !app.batch_probe_active {
                    probe_sel_btn = probe_sel_btn.on_press(Message::ProbeSelectedMatrixMcps);
                }

                Some(
                    container(
                        row![
                            container(
                                mono_text(format!("{} {sel_cnt}", s.selected_label))
                                    .size(11)
                                    .color(tokens.accent)
                                    .wrapping(text::Wrapping::None),
                            )
                            .padding([3, 9])
                            .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                            button(text(s.btn_select_all).size(11).wrapping(text::Wrapping::None))
                                .padding([5, 10])
                                .style(subtle_button_style(tokens, false))
                                .on_press(Message::MatrixSelectAllVisibleMcps),
                            button(
                                text(s.btn_deselect_all)
                                    .size(11)
                                    .wrapping(text::Wrapping::None),
                            )
                            .padding([5, 10])
                            .style(subtle_button_style(tokens, false))
                            .on_press(Message::MatrixClearMcpSelection),
                            Space::with_width(Length::Fill),
                            probe_sel_btn,
                            button(
                                row![
                                    ui_icon(UiIcon::Check, 11.0, tokens.success),
                                    text(s.btn_enable_all_agents)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([6, 11])
                            .style(status_pill_button_style(tokens.success, tokens.success_soft))
                            .on_press(Message::MatrixBatchToggleMcpsAllAgents {
                                target_enabled: true,
                            }),
                            button(
                                row![
                                    ui_icon(UiIcon::Power, 11.0, tokens.text_secondary),
                                    text(s.btn_disable_all_agents)
                                        .size(11)
                                        .wrapping(text::Wrapping::None),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([6, 11])
                            .style(subtle_button_style(tokens, false))
                            .on_press(Message::MatrixBatchToggleMcpsAllAgents {
                                target_enabled: false,
                            }),
                            button(
                                row![
                                    ui_icon(UiIcon::Trash, 11.0, tokens.danger),
                                    text(format!("{} ({sel_cnt})", s.btn_unified_delete))
                                        .size(11)
                                        .font(FONT_UI_BOLD)
                                        .wrapping(text::Wrapping::None),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                            )
                            .padding([6, 12])
                            .style(danger_button_style(tokens))
                            .on_press(Message::OpenMatrixBatchDeleteMcpsModal),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                    )
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(surface_card_style(tokens, true))
                    .into(),
                )
            } else {
                None
            }
        }
    };

    let legend = row![
        container(text(s.matrix_cell_on.trim_start_matches("● ")).size(10).color(tokens.success))
            .padding([2, 8])
            .style(pill_badge_style(tokens.success_soft, tokens.success)),
        container(text(s.matrix_cell_off.trim_start_matches("○ ")).size(10).color(tokens.text_muted))
            .padding([2, 8])
            .style(pill_badge_style(tokens.bg_elevated, tokens.border_strong)),
        container(text(s.matrix_cell_diff.trim_start_matches("◆ ")).size(10).color(tokens.warning))
            .padding([2, 8])
            .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
        ui_text(s.matrix_legend).size(11).color(tokens.text_muted),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = match app.matrix_tab {
        MatrixTab::Skills => view_skills_matrix_grid(app, tokens, s),
        MatrixTab::Mcp => view_mcp_matrix_grid(app, tokens, s),
    };

    // 固定槽位 + 平滑高度展开：避免勾选第一项/取消最后一项时子组件索引偏移导致滚动条重置
    let batch_progress = app.matrix_batch_bar_progress();
    let batch_bar_slot: Element<'a, Message> = match batch_bar {
        Some(bar) => {
            let slot = container(bar).width(Length::Fill).padding(iced::Padding {
                top: 10.0 * batch_progress,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            });
            if batch_progress >= 0.995 {
                slot.into()
            } else {
                slot.height(Length::Fixed((52.0 * batch_progress).max(1.0)))
                    .clip(true)
                    .into()
            }
        }
        None => container(Space::with_height(Length::Fixed(0.0)))
            .width(Length::Fill)
            .into(),
    };
    let controls_and_batch = column![controls, batch_bar_slot].spacing(0).width(Length::Fill);

    column![header_card, controls_and_batch, legend, body]
        .spacing(10)
        .height(Length::Fill)
        .into()
}

fn view_skills_matrix_grid<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let agents: Vec<&AgentProfile> = app
        .snapshot
        .agents
        .iter()
        .filter(|a| a.detected && a.supports_skills())
        .collect();

    let query = app.search_query.trim().to_ascii_lowercase();
    let mut grouped: BTreeMap<String, Vec<&SkillEntry>> = BTreeMap::new();
    for sk in app
        .snapshot
        .skills
        .iter()
        .chain(app.snapshot.hub_only_skills.iter())
    {
        if !query.is_empty()
            && !sk.display_name.to_ascii_lowercase().contains(&query)
            && !sk.dir_name.to_ascii_lowercase().contains(&query)
            && !sk.description.to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        grouped.entry(sk.canonical_key()).or_default().push(sk);
    }

    if grouped.is_empty() || agents.is_empty() {
        return container(
            column![
                empty_hub_illustration(220.0, tokens),
                text(s.matrix_empty).size(13).color(tokens.text_secondary),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .padding(36)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into();
    }

    let (skill_col_w, agent_col_w) = compute_matrix_col_widths(app.main_content_width(), agents.len());

    let mut header_row = row![
        container(
            text(s.matrix_skill_col)
                .size(11)
                .font(FONT_UI_BOLD)
                .color(tokens.text_muted)
        )
        .width(Length::Fixed(skill_col_w))
        .padding([6, 12]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    for agent in &agents {
        let col_head = column![
            agent_brand_badge(&agent.id, tokens, 22.0, false),
            ui_text(&agent.name)
                .size(11)
                .font(FONT_UI_BOLD)
                .color(tokens.text_secondary),
        ]
        .spacing(6)
        .align_x(Alignment::Center);

        header_row = header_row.push(
            container(col_head)
                .width(Length::Fixed(agent_col_w))
                .center_x(Length::Fixed(agent_col_w))
                .padding([6, 4]),
        );
    }

    let mut rows_col = column![
        container(header_row)
            .padding([8, 10])
            .style(hero_panel_style(tokens)),
    ]
    .spacing(7);

    for (key, entries) in grouped {
        let has_diff = app.skill_diffs.get(&key).copied().unwrap_or(false);
        let best_source = entries
            .iter()
            .copied()
            .find(|e| e.enabled && !e.origin.is_read_only())
            .or_else(|| entries.iter().copied().find(|e| !e.origin.is_read_only()))
            .unwrap_or(entries[0]);

        let mut by_agent: HashMap<&str, &SkillEntry> = HashMap::new();
        for e in &entries {
            by_agent
                .entry(e.agent_id.as_str())
                .and_modify(|cur| {
                    if cur.origin.is_read_only() && !e.origin.is_read_only() {
                        *cur = e;
                    }
                })
                .or_insert(e);
        }

        let has_update = entries.iter().any(|e| {
            app.update_report
                .skills
                .get(&(e.agent_id.clone(), e.canonical_key()))
                .is_some_and(|st| st.has_actionable_update())
        });

        let is_hub_only = entries.iter().all(|e| e.agent_id == HUB_VARIANT_AGENT_ID);
        let has_managed = entries.iter().any(|e| e.origin.is_managed());
        let has_writable = entries.iter().any(|e| !e.origin.is_read_only());
        let any_enabled = entries
            .iter()
            .any(|e| e.enabled && !e.origin.is_read_only() && e.agent_id != HUB_VARIANT_AGENT_ID);
        let bound_agent_cnt = by_agent
            .values()
            .filter(|e| !e.origin.is_read_only() && e.agent_id != HUB_VARIANT_AGENT_ID)
            .count();
        let row_checked = app.matrix_selected_skills.contains(&key);

        let mut name_col = column![
            ui_text(&best_source.display_name)
                .size(13)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            mono_text(&best_source.dir_name)
                .size(10)
                .color(tokens.text_muted),
        ]
        .spacing(2);

        if has_diff || has_update || is_hub_only || has_managed {
            let mut pills = row![].spacing(4);
            if is_hub_only {
                pills = pills.push(
                    container(text(s.badge_hub_unlinked).size(10).color(tokens.text_secondary))
                        .padding([1, 7])
                        .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                );
            } else if has_managed {
                pills = pills.push(
                    container(text(s.badge_managed).size(10).color(tokens.accent))
                        .padding([1, 7])
                        .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }
            if has_update {
                pills = pills.push(
                    container(text(format!("↑ {}", s.badge_update_avail)).size(10).color(tokens.accent))
                        .padding([1, 7])
                        .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }
            if has_diff {
                pills = pills.push(
                    container(text(s.badge_diff).size(10).color(tokens.warning))
                        .padding([1, 7])
                        .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                );
            }
            name_col = name_col.push(pills);
        }

        let mut row_actions = row![].spacing(3).align_y(Alignment::Center);
        if has_writable {
            let toggle_target = !any_enabled;
            let toggle_tip = if toggle_target {
                s.tip_toggle_all_enable
            } else {
                s.tip_toggle_all_disable
            };
            row_actions = row_actions.push(
                tooltip(
                    button(ui_icon(
                        UiIcon::Power,
                        12.0,
                        if any_enabled {
                            tokens.success
                        } else {
                            tokens.text_muted
                        },
                    ))
                    .padding([5, 6])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::MatrixToggleSkillAllAgents {
                        dir_name: best_source.dir_name.clone(),
                        target_enabled: toggle_target,
                    }),
                    container(text(toggle_tip).size(11).color(tokens.text_primary))
                        .padding([4, 8])
                        .style(surface_card_style(tokens, false)),
                    tooltip::Position::Top,
                ),
            );
            row_actions = row_actions.push(
                tooltip(
                    button(ui_icon(UiIcon::Trash, 12.0, tokens.text_muted))
                        .padding([5, 6])
                        .style(ghost_danger_button_style(tokens))
                        .on_press(Message::OpenMatrixDeleteSkillsModal(vec![(
                            best_source.dir_name.clone(),
                            best_source.display_name.clone(),
                            has_managed,
                            bound_agent_cnt,
                        )])),
                    container(
                        text(s.tip_delete_everywhere)
                            .size(11)
                            .color(tokens.text_primary),
                    )
                    .padding([4, 8])
                    .style(surface_card_style(tokens, false)),
                    tooltip::Position::Top,
                ),
            );
        }

        let mut name_row = row![].spacing(5).align_y(Alignment::Center);
        if has_writable {
            name_row = name_row.push(
                button(checkbox_indicator(
                    tokens,
                    row_checked,
                    ui_icon(UiIcon::Check, 10.0, tokens.primary_fg),
                ))
                .padding([3, 3])
                .style(nav_button_style(tokens, false))
                .on_press(Message::MatrixToggleSelectSkill(key.clone())),
            );
        }
        name_row = name_row
            .push(
                button(name_col)
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::SelectSkill(
                        best_source.agent_id.clone(),
                        best_source.dir_name.clone(),
                        best_source.path.clone(),
                    )),
            )
            .push(row_actions);

        let name_cell = container(name_row).width(Length::Fixed(skill_col_w));

        let mut data_row = row![name_cell].spacing(6).align_y(Alignment::Center);

        for agent in &agents {
            let cell: Element<'a, Message> = match by_agent.get(agent.id.as_str()) {
                Some(entry) if !entry.origin.is_read_only() => {
                    if has_diff && entry.content_hash != best_source.content_hash {
                        button(
                            container(ui_text(s.matrix_cell_diff).size(11))
                                .width(Length::Fill)
                                .center_x(Length::Fill),
                        )
                        .width(Length::Fixed(agent_col_w))
                        .padding([8, 8])
                        .style(status_pill_button_style(tokens.warning, tokens.warning_soft))
                        .on_press(Message::MatrixQuickInstall {
                            source_path: best_source.path.clone(),
                            dir_name: best_source.dir_name.clone(),
                            target_agent_id: agent.id.clone(),
                        })
                        .into()
                    } else if entry.enabled {
                        button(
                            container(
                                row![
                                    ui_icon(UiIcon::Check, 12.0, tokens.success),
                                    text(s.matrix_cell_on.trim_start_matches("● ")).size(11),
                                ]
                                .spacing(5)
                                .align_y(Alignment::Center),
                            )
                            .width(Length::Fill)
                            .center_x(Length::Fill),
                        )
                        .width(Length::Fixed(agent_col_w))
                        .padding([8, 8])
                        .style(status_pill_button_style(tokens.success, tokens.success_soft))
                        .on_press(Message::ToggleSkill {
                            agent_id: entry.agent_id.clone(),
                            path: entry.path.clone(),
                            target_enabled: false,
                        })
                        .into()
                    } else {
                        button(
                            container(ui_text(s.matrix_cell_off).size(11))
                                .width(Length::Fill)
                                .center_x(Length::Fill),
                        )
                        .width(Length::Fixed(agent_col_w))
                        .padding([8, 8])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::ToggleSkill {
                            agent_id: entry.agent_id.clone(),
                            path: entry.path.clone(),
                            target_enabled: true,
                        })
                        .into()
                    }
                }
                _ => button(
                    container(ui_icon(UiIcon::Plus, 14.0, tokens.text_muted))
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                )
                .width(Length::Fixed(agent_col_w))
                .padding([8, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::MatrixQuickInstall {
                    source_path: best_source.path.clone(),
                    dir_name: best_source.dir_name.clone(),
                    target_agent_id: agent.id.clone(),
                })
                .into(),
            };

            data_row = data_row.push(cell);
        }

        let row_checked = app.matrix_selected_skills.contains(&key);
        rows_col = rows_col.push(
            container(data_row)
                .padding([7, 10])
                .style(surface_card_style(tokens, row_checked)),
        );
    }

    scrollable(rows_col)
        .id(app.matrix_skills_scroll_id.clone())
        .style(thin_scrollable_style(tokens))
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::default(),
            horizontal: scrollable::Scrollbar::default(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn view_mcp_matrix_grid<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let agents: Vec<&AgentProfile> = app
        .snapshot
        .agents
        .iter()
        .filter(|a| a.detected && a.supports_mcp())
        .collect();

    let query = app.search_query.trim().to_ascii_lowercase();
    let mut grouped: BTreeMap<String, Vec<&McpServerEntry>> = BTreeMap::new();
    for m in app
        .snapshot
        .mcp_servers
        .iter()
        .chain(app.snapshot.hub_only_mcps.iter())
    {
        if !query.is_empty()
            && !m.name.to_ascii_lowercase().contains(&query)
            && !m.transport.summary().to_ascii_lowercase().contains(&query)
        {
            continue;
        }
        grouped.entry(m.canonical_key()).or_default().push(m);
    }

    if grouped.is_empty() || agents.is_empty() {
        return container(
            column![
                empty_hub_illustration(220.0, tokens),
                text(s.mcp_matrix_empty).size(13).color(tokens.text_secondary),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .padding(36)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into();
    }

    let (name_col_w, agent_col_w) = compute_matrix_col_widths(app.main_content_width(), agents.len());

    let mut header_row = row![
        container(
            text("MCP Server")
                .size(11)
                .font(FONT_UI_BOLD)
                .color(tokens.text_muted)
        )
        .width(Length::Fixed(name_col_w))
        .padding([6, 12]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    for agent in &agents {
        let col_head = column![
            agent_brand_badge(&agent.id, tokens, 22.0, false),
            ui_text(&agent.name)
                .size(11)
                .font(FONT_UI_BOLD)
                .color(tokens.text_secondary),
        ]
        .spacing(6)
        .align_x(Alignment::Center);
        header_row = header_row.push(
            container(col_head)
                .width(Length::Fixed(agent_col_w))
                .center_x(Length::Fixed(agent_col_w))
                .padding([6, 4]),
        );
    }

    let mut rows_col = column![
        container(header_row)
            .padding([8, 10])
            .style(hero_panel_style(tokens)),
    ]
    .spacing(7);

    for (key, entries) in grouped {
        let best = entries
            .iter()
            .copied()
            .find(|e| e.enabled)
            .unwrap_or(entries[0]);
        let mut by_agent: HashMap<&str, &McpServerEntry> = HashMap::new();
        for e in &entries {
            if e.agent_id != HUB_VARIANT_AGENT_ID {
                by_agent.insert(e.agent_id.as_str(), e);
            }
        }

        let mcp_has_update = entries.iter().any(|e| {
            app.update_report
                .mcps
                .get(&(e.agent_id.clone(), e.canonical_key()))
                .is_some_and(|st| st.has_actionable_update())
        });

        let is_hub_only = entries.iter().all(|e| e.agent_id == HUB_VARIANT_AGENT_ID);
        let is_managed = entries.iter().any(|e| e.managed);
        let any_enabled = by_agent.values().any(|e| e.enabled);
        let bound_agent_cnt = by_agent.len();
        let row_checked = app.matrix_selected_mcps.contains(&key);

        let mut badges = row![
            container(
                mono_text(best.transport.kind_label())
                    .size(10)
                    .color(tokens.text_secondary)
            )
            .padding([1, 6])
            .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        if is_hub_only {
            badges = badges.push(
                container(
                    text(s.badge_hub_unlinked)
                        .size(10)
                        .color(tokens.text_secondary)
                        .wrapping(text::Wrapping::None),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
            );
        } else if is_managed {
            badges = badges.push(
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

        let any_probing = entries
            .iter()
            .any(|e| app.probing_mcps.contains(&(e.agent_id.clone(), e.name.clone())));
        let row_probe_res = app
            .probe_results
            .get(&(best.agent_id.clone(), best.name.clone()))
            .or_else(|| {
                entries
                    .iter()
                    .find_map(|e| app.probe_results.get(&(e.agent_id.clone(), e.name.clone())))
            });
        if any_probing {
            badges = badges.push(
                container(
                    text(s.btn_probing)
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
            );
        } else if let Some(res) = row_probe_res {
            if res.ok {
                badges = badges.push(
                    container(
                        row![
                            ui_icon(UiIcon::Check, 9.0, tokens.success),
                            mono_text(format!("{}T · {}ms", res.tools.len(), res.latency_ms))
                                .size(10)
                                .color(tokens.success)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(3)
                        .align_y(Alignment::Center),
                    )
                    .padding([1, 6])
                    .style(pill_badge_style(tokens.success_soft, tokens.success)),
                );
            } else if res.auth_required {
                badges = badges.push(
                    container(
                        text(s.mcp_auth_required)
                            .size(10)
                            .color(tokens.warning)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([1, 6])
                    .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                );
            } else {
                badges = badges.push(
                    container(
                        row![
                            ui_icon(UiIcon::X, 9.0, tokens.danger),
                            text(s.mcp_probe_failed)
                                .size(10)
                                .color(tokens.danger)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(3)
                        .align_y(Alignment::Center),
                    )
                    .padding([1, 6])
                    .style(pill_badge_style(tokens.danger_soft, tokens.danger)),
                );
            }
        }

        if mcp_has_update {
            badges = badges.push(
                container(
                    text(format!("↑ {}", s.badge_update_avail))
                        .size(10)
                        .color(tokens.accent),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
            );
        }

        let mut probe_btn = button(ui_icon(
            UiIcon::Zap,
            12.0,
            if any_probing {
                tokens.accent
            } else {
                tokens.text_secondary
            },
        ))
        .padding([5, 6])
        .style(subtle_button_style(tokens, any_probing));
        if !any_probing {
            probe_btn = probe_btn.on_press(Message::ProbeMcp(best.clone()));
        }

        let toggle_target = !any_enabled;
        let toggle_tip = if toggle_target {
            s.tip_toggle_all_enable
        } else {
            s.tip_toggle_all_disable
        };

        let mut mcp_row_actions = row![
            tooltip(
                probe_btn,
                container(text(s.tip_probe_mcp).size(11).color(tokens.text_primary))
                    .padding([4, 8])
                    .style(surface_card_style(tokens, false)),
                tooltip::Position::Top,
            ),
            tooltip(
                button(ui_icon(UiIcon::Power, 12.0, if any_enabled { tokens.success } else { tokens.text_muted }))
                    .padding([5, 6])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::MatrixToggleMcpAllAgents {
                        server_name: best.name.clone(),
                        target_enabled: toggle_target,
                    }),
                container(text(toggle_tip).size(11).color(tokens.text_primary))
                    .padding([4, 8])
                    .style(surface_card_style(tokens, false)),
                tooltip::Position::Top,
            ),
        ]
        .spacing(3)
        .align_y(Alignment::Center);

        if !is_hub_only {
            mcp_row_actions = mcp_row_actions.push(
                tooltip(
                    button(ui_icon(UiIcon::Edit, 12.0, tokens.text_secondary))
                        .padding([5, 6])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::OpenMcpEditModal(best.clone())),
                    container(text(s.tip_edit_mcp).size(11).color(tokens.text_primary))
                        .padding([4, 8])
                        .style(surface_card_style(tokens, false)),
                    tooltip::Position::Top,
                ),
            );
        }

        mcp_row_actions = mcp_row_actions.push(
            tooltip(
                button(ui_icon(UiIcon::Trash, 12.0, tokens.text_muted))
                    .padding([5, 6])
                    .style(ghost_danger_button_style(tokens))
                    .on_press(Message::OpenMatrixDeleteMcpsModal(vec![(
                        best.name.clone(),
                        best.transport.summary(),
                        is_managed,
                        bound_agent_cnt,
                    )])),
                container(
                    text(s.tip_delete_everywhere)
                        .size(11)
                        .color(tokens.text_primary),
                )
                .padding([4, 8])
                .style(surface_card_style(tokens, false)),
                tooltip::Position::Top,
            ),
        );

        let name_cell = container(
            row![
                button(checkbox_indicator(
                    tokens,
                    row_checked,
                    ui_icon(UiIcon::Check, 10.0, tokens.primary_fg),
                ))
                .padding([3, 3])
                .style(nav_button_style(tokens, false))
                .on_press(Message::MatrixToggleSelectMcp(key.clone())),
                button(
                    column![
                        ui_text(&best.name)
                            .size(13)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                        badges,
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .padding([6, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::SelectMcp(best.agent_id.clone(), best.name.clone())),
                mcp_row_actions,
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .width(Length::Fixed(name_col_w));

        let mut data_row = row![name_cell].spacing(6).align_y(Alignment::Center);

        for agent in &agents {
            let cell: Element<'a, Message> = match by_agent.get(agent.id.as_str()) {
                Some(entry) if entry.enabled => button(
                    container(
                        row![
                            ui_icon(UiIcon::Check, 12.0, tokens.success),
                            text(s.matrix_cell_on.trim_start_matches("● ")).size(11),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .center_x(Length::Fill),
                )
                .width(Length::Fixed(agent_col_w))
                .padding([8, 8])
                .style(status_pill_button_style(tokens.success, tokens.success_soft))
                .on_press(Message::ToggleMcp {
                    agent_id: entry.agent_id.clone(),
                    server_name: entry.name.clone(),
                    target_enabled: false,
                })
                .into(),
                Some(entry) => button(
                    container(ui_text(s.matrix_cell_off).size(11))
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                )
                .width(Length::Fixed(agent_col_w))
                .padding([8, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ToggleMcp {
                    agent_id: entry.agent_id.clone(),
                    server_name: entry.name.clone(),
                    target_enabled: true,
                })
                .into(),
                None => button(
                    container(ui_icon(UiIcon::Plus, 14.0, tokens.text_muted))
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                )
                .width(Length::Fixed(agent_col_w))
                .padding([8, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::MatrixQuickCopyMcp {
                    source: best.clone(),
                    target_agent_id: agent.id.clone(),
                })
                .into(),
            };
            data_row = data_row.push(cell);
        }

        rows_col = rows_col.push(
            container(data_row)
                .padding([7, 10])
                .style(surface_card_style(tokens, row_checked)),
        );
    }

    scrollable(rows_col)
        .id(app.matrix_mcp_scroll_id.clone())
        .style(thin_scrollable_style(tokens))
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::default(),
            horizontal: scrollable::Scrollbar::default(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// 根据当前主区可用宽度动态分配矩阵名称列与各 Agent 列宽，消除宽屏右侧大块留白，并在 Agent 众多时自动启用横向滚动
fn compute_matrix_col_widths(main_width: f32, agent_count: usize) -> (f32, f32) {
    let avail = (main_width - 26.0).max(520.0);
    let n = agent_count.max(1) as f32;
    let row_overhead = 22.0 + n * 6.0;
    let min_name = 280.0_f32;
    let min_agent = 108.0_f32;
    if avail >= min_name + n * min_agent + row_overhead {
        let name_w = (avail * 0.34).clamp(290.0, 420.0);
        let agent_w = ((avail - name_w - row_overhead) / n)
            .floor()
            .max(min_agent);
        (name_w, agent_w)
    } else {
        (296.0, 114.0)
    }
}
