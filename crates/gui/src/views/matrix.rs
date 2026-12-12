use crate::app::{MatrixTab, Message, SkillsManagerApp};
use crate::i18n::Strings;
use crate::theme::{
    badge_style, primary_button_style, status_pill_button_style, subtle_button_style,
    surface_card_style, UiTokens,
};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};
use skills_manager_core::{AgentProfile, McpServerEntry, SkillEntry};
use std::collections::{BTreeMap, HashMap};

/// 跨 Agent 矩阵总览视图（M2 落地 Skills 一键安装/开关矩阵，M3 接入 MCP 矩阵）
pub fn view_matrix<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let header = row![
        column![
            text(s.nav_matrix).size(20).color(tokens.text_primary),
            text(s.matrix_subtitle).size(12).color(tokens.text_muted),
        ]
        .spacing(4),
        Space::with_width(Length::Fill),
        button(text(s.btn_install_skill).size(12))
            .padding([7, 14])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenInstallModal),
    ]
    .align_y(Alignment::Center);

    let controls = row![
        button(text(s.tab_skills).size(13))
            .padding([6, 14])
            .style(subtle_button_style(tokens, app.matrix_tab == MatrixTab::Skills))
            .on_press(Message::SelectMatrixTab(MatrixTab::Skills)),
        button(text(s.tab_mcp).size(13))
            .padding([6, 14])
            .style(subtle_button_style(tokens, app.matrix_tab == MatrixTab::Mcp))
            .on_press(Message::SelectMatrixTab(MatrixTab::Mcp)),
        Space::with_width(Length::Fixed(10.0)),
        text_input(s.search_placeholder, &app.search_query)
            .on_input(Message::SearchChanged)
            .padding(6)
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
        header,
        controls,
        text(s.matrix_legend).size(11).color(tokens.text_muted),
        body,
    ]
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
        .filter(|a| a.supports_skills() && (a.detected || app.settings.show_uninstalled_agents))
        .collect();

    let query = app.search_query.trim().to_ascii_lowercase();

    // 按规范 key 聚合所有非只读 Skills（如果某 skill 仅存在于插件只读中，也列出方便一键导出到任意 Agent！）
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
        return container(text(s.matrix_empty).size(14).color(tokens.text_muted))
            .padding(24)
            .width(Length::Fill)
            .style(surface_card_style(tokens, false))
            .into();
    }

    let skill_col_w = 240.0;
    let agent_col_w = 96.0;

    // 表头行
    let mut header_row = row![
        container(text(s.matrix_skill_col).size(12).color(tokens.text_secondary))
            .width(Length::Fixed(skill_col_w))
            .padding([6, 10]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    for agent in &agents {
        let col_head = column![
            container(text(&agent.short_tag).size(10).color(tokens.accent))
                .padding([1, 5])
                .style(badge_style(tokens.accent_soft, tokens.accent)),
            text(&agent.name).size(11).color(tokens.text_secondary),
        ]
        .spacing(3)
        .align_x(Alignment::Center);

        header_row = header_row.push(
            container(col_head)
                .width(Length::Fixed(agent_col_w))
                .center_x(Length::Fixed(agent_col_w))
                .padding([4, 4]),
        );
    }

    let mut rows_col = column![
        container(header_row)
            .padding([4, 6])
            .style(surface_card_style(tokens, false)),
    ]
    .spacing(6);

    for (key, entries) in grouped {
        let has_diff = app.skill_diffs.get(&key).copied().unwrap_or(false);

        // 挑选一个最佳代表源（优先原生已启用 -> 原生已禁用 -> 插件只读）
        let best_source = entries
            .iter()
            .copied()
            .find(|e| e.enabled && !e.origin.is_read_only())
            .or_else(|| entries.iter().copied().find(|e| !e.origin.is_read_only()))
            .unwrap_or(entries[0]);

        let mut by_agent: HashMap<&str, &SkillEntry> = HashMap::new();
        for e in &entries {
            // 同 Agent 下原生优先于插件只读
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
                    .padding([1, 5])
                    .style(badge_style(tokens.warning_soft, tokens.warning)),
            );
        }

        let name_btn = button(name_col)
            .width(Length::Fixed(skill_col_w))
            .padding([6, 10])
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
                        // 有版本差异：点击弹出对比/同步复制（直接从代表源同步到当前格）
                        button(text(s.matrix_cell_diff).size(11))
                            .width(Length::Fixed(agent_col_w))
                            .padding([6, 6])
                            .style(status_pill_button_style(tokens.warning, tokens.warning_soft))
                            .on_press(Message::MatrixQuickInstall {
                                source_path: best_source.path.clone(),
                                dir_name: best_source.dir_name.clone(),
                                target_agent_id: agent.id.clone(),
                            })
                            .into()
                    } else if entry.enabled {
                        button(text(s.matrix_cell_on).size(11))
                            .width(Length::Fixed(agent_col_w))
                            .padding([6, 6])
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
                            .padding([6, 6])
                            .style(subtle_button_style(tokens, false))
                            .on_press(Message::ToggleSkill {
                                agent_id: entry.agent_id.clone(),
                                path: entry.path.clone(),
                                target_enabled: true,
                            })
                            .into()
                    }
                }
                _ => {
                    // 未安装（或仅插件只读）：点击 “+” 一键从代表源复制安装到该 Agent！
                    button(text(s.matrix_cell_add).size(13))
                        .width(Length::Fixed(agent_col_w))
                        .padding([5, 6])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::MatrixQuickInstall {
                            source_path: best_source.path.clone(),
                            dir_name: best_source.dir_name.clone(),
                            target_agent_id: agent.id.clone(),
                        })
                        .into()
                }
            };

            data_row = data_row.push(cell);
        }

        rows_col = rows_col.push(
            container(data_row)
                .padding([5, 6])
                .style(surface_card_style(tokens, false)),
        );
    }

    scrollable(rows_col)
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
        return container(text(s.mcp_matrix_empty).size(14).color(tokens.text_muted))
            .padding(24)
            .width(Length::Fill)
            .style(surface_card_style(tokens, false))
            .into();
    }

    let name_col_w = 240.0;
    let agent_col_w = 96.0;

    let mut header_row = row![
        container(text("MCP Server").size(12).color(tokens.text_secondary))
            .width(Length::Fixed(name_col_w))
            .padding([6, 10]),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    for agent in &agents {
        let col_head = column![
            container(text(&agent.short_tag).size(10).color(tokens.accent))
                .padding([1, 5])
                .style(badge_style(tokens.accent_soft, tokens.accent)),
            text(&agent.name).size(11).color(tokens.text_secondary),
        ]
        .spacing(3)
        .align_x(Alignment::Center);
        header_row = header_row.push(
            container(col_head)
                .width(Length::Fixed(agent_col_w))
                .center_x(Length::Fixed(agent_col_w))
                .padding([4, 4]),
        );
    }

    let mut rows_col = column![
        container(header_row)
            .padding([4, 6])
            .style(surface_card_style(tokens, false)),
    ]
    .spacing(6);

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
                text(best.transport.kind_label())
                    .size(10)
                    .color(tokens.accent),
            ]
            .spacing(2),
        )
        .width(Length::Fixed(name_col_w))
        .padding([6, 10])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::SelectMcp(best.agent_id.clone(), best.name.clone()));

        let mut data_row = row![name_btn].spacing(6).align_y(Alignment::Center);

        for agent in &agents {
            let cell: Element<'a, Message> = match by_agent.get(agent.id.as_str()) {
                Some(entry) if entry.enabled => button(text(s.matrix_cell_on).size(11))
                    .width(Length::Fixed(agent_col_w))
                    .padding([6, 6])
                    .style(status_pill_button_style(tokens.success, tokens.success_soft))
                    .on_press(Message::ToggleMcp {
                        agent_id: entry.agent_id.clone(),
                        server_name: entry.name.clone(),
                        target_enabled: false,
                    })
                    .into(),
                Some(entry) => button(text(s.matrix_cell_off).size(11))
                    .width(Length::Fixed(agent_col_w))
                    .padding([6, 6])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::ToggleMcp {
                        agent_id: entry.agent_id.clone(),
                        server_name: entry.name.clone(),
                        target_enabled: true,
                    })
                    .into(),
                None => button(text(s.matrix_cell_add).size(13))
                    .width(Length::Fixed(agent_col_w))
                    .padding([5, 6])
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
                .padding([5, 6])
                .style(surface_card_style(tokens, false)),
        );
    }

    scrollable(rows_col)
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::default(),
            horizontal: scrollable::Scrollbar::default(),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
