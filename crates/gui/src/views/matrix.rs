use crate::app::{MatrixTab, Message, SkillsManagerApp};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    hero_panel_style, modern_input_style, pill_badge_style, primary_button_style,
    recessed_track_style, segmented_button_style, status_pill_button_style, subtle_button_style,
    surface_card_style, thin_scrollable_style, UiTokens,
};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Color, Element, Length};
use skills_manager_core::{AgentProfile, McpServerEntry, SkillEntry};
use std::collections::{BTreeMap, HashMap};

/// 跨 Agent 矩阵总览视图（真实品牌图标列头 + 一键开关与加号复制安装）
pub fn view_matrix<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let btn_fg = if tokens.is_dark {
        Color::from_rgb8(9, 14, 24)
    } else {
        Color::WHITE
    };

    let header_card = container(
        row![
            column![
                text(s.nav_matrix).size(22).color(tokens.text_primary),
                text(s.matrix_subtitle).size(12).color(tokens.text_muted),
            ]
            .spacing(5),
            Space::with_width(Length::Fill),
            button(
                row![
                    ui_icon(UiIcon::Plus, 14.0, btn_fg),
                    text(s.btn_install_skill.trim_start_matches("+ ")).size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenInstallModal),
        ]
        .align_y(Alignment::Center),
    )
    .padding([14, 18])
    .width(Length::Fill)
    .style(hero_panel_style(tokens));

    let seg_tabs = container(
        row![
            button(text(s.tab_skills).size(12))
                .padding([6, 16])
                .style(segmented_button_style(
                    tokens,
                    app.matrix_tab == MatrixTab::Skills
                ))
                .on_press(Message::SelectMatrixTab(MatrixTab::Skills)),
            button(text(s.tab_mcp).size(12))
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

    let controls = row![
        seg_tabs,
        Space::with_width(Length::Fixed(10.0)),
        text_input(search_ph, &app.search_query)
            .on_input(Message::SearchChanged)
            .style(modern_input_style(tokens))
            .padding([8, 12])
            .size(13)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = match app.matrix_tab {
        MatrixTab::Skills => view_skills_matrix_grid(app, tokens, s),
        MatrixTab::Mcp => view_mcp_matrix_grid(app, tokens, s),
    };

    column![
        header_card,
        controls,
        text(s.matrix_legend).size(11).color(tokens.text_muted),
        body,
    ]
    .spacing(12)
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
        .filter(|a| a.supports_skills() && (a.detected || app.settings.show_uninstalled_agents))
        .collect();

    let query = app.search_query.trim().to_ascii_lowercase();
    let mut grouped: BTreeMap<String, Vec<&SkillEntry>> = BTreeMap::new();
    for sk in &app.snapshot.skills {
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
                empty_hub_illustration(280.0),
                text(s.matrix_empty).size(14).color(tokens.text_secondary),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .padding(32)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into();
    }

    let skill_col_w = 248.0;
    let agent_col_w = 102.0;

    let mut header_row = row![
        container(text(s.matrix_skill_col).size(12).color(tokens.text_muted))
            .width(Length::Fixed(skill_col_w))
            .padding([6, 12]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    for agent in &agents {
        let col_head = column![
            agent_brand_badge(&agent.id, tokens, 30.0, !agent.detected),
            text(&agent.name).size(11).color(tokens.text_secondary),
        ]
        .spacing(5)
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
            .padding([6, 8])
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

        let mut name_col = column![
            text(&best_source.display_name)
                .size(13)
                .color(tokens.text_primary),
            text(&best_source.dir_name)
                .size(11)
                .color(tokens.text_muted),
        ]
        .spacing(2);

        if has_diff {
            name_col = name_col.push(
                container(text(s.badge_diff).size(10).color(tokens.warning))
                    .padding([1, 7])
                    .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
            );
        }

        let name_btn = button(name_col)
            .width(Length::Fixed(skill_col_w))
            .padding([7, 10])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::SelectSkill(
                best_source.agent_id.clone(),
                best_source.dir_name.clone(),
                best_source.path.clone(),
            ));

        let mut data_row = row![name_btn].spacing(6).align_y(Alignment::Center);

        for agent in &agents {
            let cell: Element<'a, Message> = match by_agent.get(agent.id.as_str()) {
                Some(entry) if !entry.origin.is_read_only() => {
                    if has_diff && entry.content_hash != best_source.content_hash {
                        button(
                            row![text(s.matrix_cell_diff).size(11)]
                                .spacing(4)
                                .align_y(Alignment::Center),
                        )
                        .width(Length::Fixed(agent_col_w))
                        .padding([7, 8])
                        .style(status_pill_button_style(tokens.warning, tokens.warning_soft))
                        .on_press(Message::MatrixQuickInstall {
                            source_path: best_source.path.clone(),
                            dir_name: best_source.dir_name.clone(),
                            target_agent_id: agent.id.clone(),
                        })
                        .into()
                    } else if entry.enabled {
                        button(
                            row![
                                ui_icon(UiIcon::Check, 12.0, tokens.success),
                                text(s.matrix_cell_on.trim_start_matches("● ")).size(11),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fixed(agent_col_w))
                        .padding([7, 8])
                        .style(status_pill_button_style(tokens.success, tokens.success_soft))
                        .on_press(Message::ToggleSkill {
                            agent_id: entry.agent_id.clone(),
                            path: entry.path.clone(),
                            target_enabled: false,
                        })
                        .into()
                    } else {
                        button(text(s.matrix_cell_off).size(11))
                            .width(Length::Fixed(agent_col_w))
                            .padding([7, 8])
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
                .padding([7, 8])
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

        rows_col = rows_col.push(
            container(data_row)
                .padding([6, 8])
                .style(surface_card_style(tokens, false)),
        );
    }

    scrollable(rows_col)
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
        .filter(|a| a.supports_mcp() && (a.detected || app.settings.show_uninstalled_agents))
        .collect();

    let query = app.search_query.trim().to_ascii_lowercase();
    let mut grouped: BTreeMap<String, Vec<&McpServerEntry>> = BTreeMap::new();
    for m in &app.snapshot.mcp_servers {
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
                empty_hub_illustration(280.0),
                text(s.mcp_matrix_empty).size(14).color(tokens.text_secondary),
            ]
            .spacing(14)
            .align_x(Alignment::Center),
        )
        .padding(32)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into();
    }

    let name_col_w = 248.0;
    let agent_col_w = 102.0;

    let mut header_row = row![
        container(text("MCP Server").size(12).color(tokens.text_muted))
            .width(Length::Fixed(name_col_w))
            .padding([6, 12]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    for agent in &agents {
        let col_head = column![
            agent_brand_badge(&agent.id, tokens, 30.0, !agent.detected),
            text(&agent.name).size(11).color(tokens.text_secondary),
        ]
        .spacing(5)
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
            .padding([6, 8])
            .style(hero_panel_style(tokens)),
    ]
    .spacing(7);

    for (_key, entries) in grouped {
        let best = entries
            .iter()
            .copied()
            .find(|e| e.enabled)
            .unwrap_or(entries[0]);
        let mut by_agent: HashMap<&str, &McpServerEntry> = HashMap::new();
        for e in &entries {
            by_agent.insert(e.agent_id.as_str(), e);
        }

        let name_btn = button(
            column![
                text(&best.name).size(13).color(tokens.text_primary),
                container(text(best.transport.kind_label()).size(10).color(tokens.accent))
                    .padding([1, 6])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent_border)),
            ]
            .spacing(4),
        )
        .width(Length::Fixed(name_col_w))
        .padding([7, 10])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::SelectMcp(best.agent_id.clone(), best.name.clone()));

        let mut data_row = row![name_btn].spacing(6).align_y(Alignment::Center);

        for agent in &agents {
            let cell: Element<'a, Message> = match by_agent.get(agent.id.as_str()) {
                Some(entry) if entry.enabled => button(
                    row![
                        ui_icon(UiIcon::Check, 12.0, tokens.success),
                        text(s.matrix_cell_on.trim_start_matches("● ")).size(11),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fixed(agent_col_w))
                .padding([7, 8])
                .style(status_pill_button_style(tokens.success, tokens.success_soft))
                .on_press(Message::ToggleMcp {
                    agent_id: entry.agent_id.clone(),
                    server_name: entry.name.clone(),
                    target_enabled: false,
                })
                .into(),
                Some(entry) => button(text(s.matrix_cell_off).size(11))
                    .width(Length::Fixed(agent_col_w))
                    .padding([7, 8])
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
                .padding([7, 8])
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
                .padding([6, 8])
                .style(surface_card_style(tokens, false)),
        );
    }

    scrollable(rows_col)
        .style(thin_scrollable_style(tokens))
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::default(),
            horizontal: scrollable::Scrollbar::default(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
