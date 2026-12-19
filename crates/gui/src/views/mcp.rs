use crate::app::{
    CopyMcpModalState, McpEditorModalState, McpEditorTab, McpTransportKind, Message,
    SkillsManagerApp,
};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    badge_style, checkbox_indicator, divider, drawer_style, ghost_action_button_style,
    ghost_danger_button_style, list_well_style, modal_card_style, modern_editor_style,
    modern_input_style, mono_text, nav_button_style, pill_badge_style, primary_button_style,
    recessed_track_style, section_eyebrow, segmented_button_style, selectable_row_style,
    subtle_button_style, surface_card_style, thin_scrollable_style, ui_text, UiTokens, FONT_MONO,
    FONT_UI_BOLD,
};
use iced::widget::{
    button, column, container, row, scrollable, text, text_editor, text_input, Space,
};
use iced::{Alignment, Element, Length};
use skills_manager_core::mcp::mask_value_if_sensitive;
use skills_manager_core::{
    AgentProfile, McpServerEntry, McpTransport, McpUpdateAction, McpUpdateKind, Scope,
};

/// 单 Agent 下的 MCP 列表视图
pub fn view_agent_mcp_panel<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    agent: &'a AgentProfile,
) -> Element<'a, Message> {
    let secret_label = if app.settings.mask_secrets {
        s.secrets_masked
    } else {
        s.secrets_visible
    };

    let query = app.search_query.trim().to_ascii_lowercase();
    let servers: Vec<&McpServerEntry> = app
        .snapshot
        .mcp_servers
        .iter()
        .filter(|m| m.agent_id == agent.id)
        .filter(|m| {
            if query.is_empty() {
                return true;
            }
            m.name.to_ascii_lowercase().contains(&query)
                || m.transport.summary().to_ascii_lowercase().contains(&query)
        })
        .collect();

    let agent_probing_any = servers
        .iter()
        .any(|m| app.probing_mcps.contains(&(m.agent_id.clone(), m.name.clone())));
    let probe_all_label = if app.batch_probe_active && app.batch_probe_total > 0 {
        format!(
            "{} ({}/{})",
            s.btn_probing_all, app.batch_probe_done, app.batch_probe_total
        )
    } else if agent_probing_any {
        s.btn_probing_all.to_string()
    } else {
        s.btn_probe_all.to_string()
    };

    let mut probe_all_btn = button(
        row![
            ui_icon(
                UiIcon::Zap,
                13.0,
                if app.batch_probe_active || agent_probing_any {
                    tokens.accent
                } else {
                    tokens.text_secondary
                }
            ),
            text(probe_all_label)
                .size(12)
                .font(FONT_UI_BOLD)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([7, 13])
    .style(subtle_button_style(
        tokens,
        app.batch_probe_active || agent_probing_any,
    ));
    if !servers.is_empty() && !app.batch_probe_active {
        probe_all_btn = probe_all_btn.on_press(Message::ProbeAllAgentMcps(agent.id.clone()));
    }

    let mut toolbar = row![
        button(
            row![
                ui_icon(UiIcon::Plus, 13.0, tokens.primary_fg),
                text(s.btn_add_mcp.trim_start_matches("+ "))
                    .size(12)
                    .font(FONT_UI_BOLD),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([7, 14])
        .style(primary_button_style(tokens))
        .on_press(Message::OpenMcpAddModal(agent.id.clone())),
        probe_all_btn,
        button(
            row![
                ui_icon(
                    UiIcon::Shield,
                    13.0,
                    if app.settings.mask_secrets {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    }
                ),
                text(secret_label).size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 12])
        .style(subtle_button_style(tokens, app.settings.mask_secrets))
        .on_press(Message::ToggleMaskSecrets),
        Space::with_width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if let Some(cfg_path) = &agent.mcp_config_path {
        toolbar = toolbar.push(
            button(
                row![
                    ui_icon(UiIcon::External, 13.0, tokens.text_secondary),
                    text(s.btn_open_config).size(12),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenPath(cfg_path.clone())),
        );
    }

    let body: Element<'a, Message> = if servers.is_empty() {
        container(
            column![
                empty_hub_illustration(220.0, tokens),
                text(s.mcp_empty).size(13).color(tokens.text_secondary),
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

        for srv in servers {
            let key = (srv.agent_id.clone(), srv.name.clone());
            let selected = app.selected_mcp_key.as_ref() == Some(&key);
            let probing = app.probing_mcps.contains(&key);
            let probe_res = app.probe_results.get(&key);
            let update_status = app
                .update_report
                .mcps
                .get(&(srv.agent_id.clone(), srv.canonical_key()));

            let (status_text, status_fg, status_bg) = if srv.enabled {
                (s.status_enabled, tokens.success, tokens.success_soft)
            } else if srv.disabled_via_stash {
                (s.mcp_status_stashed, tokens.warning, tokens.warning_soft)
            } else {
                (s.status_disabled, tokens.text_muted, tokens.bg_recessed)
            };

            let mut badge_row = row![
                container(
                    mono_text(srv.transport.kind_label())
                        .size(10)
                        .color(tokens.text_secondary)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                container(
                    text(status_text)
                        .size(10)
                        .color(status_fg)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(status_bg, status_fg)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            if srv.managed {
                badge_row = badge_row.push(
                    container(
                        text(s.badge_managed)
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }

            if probing {
                badge_row = badge_row.push(
                    container(
                        text(s.btn_probing)
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            } else if let Some(res) = probe_res {
                if res.ok {
                    badge_row = badge_row.push(
                        container(
                            row![
                                ui_icon(UiIcon::Check, 10.0, tokens.success),
                                mono_text(format!("{} tools · {}ms", res.tools.len(), res.latency_ms))
                                    .size(10)
                                    .color(tokens.success)
                                    .wrapping(text::Wrapping::None),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.success_soft, tokens.success)),
                    );
                } else if res.auth_required {
                    badge_row = badge_row.push(
                        container(
                            text(s.mcp_auth_required)
                                .size(10)
                                .color(tokens.warning)
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                    );
                } else {
                    badge_row = badge_row.push(
                        container(
                            row![
                                ui_icon(UiIcon::X, 10.0, tokens.danger),
                                text(s.mcp_probe_failed)
                                    .size(10)
                                    .color(tokens.danger)
                                    .wrapping(text::Wrapping::None),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.danger_soft, tokens.danger)),
                    );
                }
            }

            if let Some(st) = update_status {
                if let McpUpdateKind::UpdateAvailable { action } = st.kind {
                    let lbl = match action {
                        McpUpdateAction::FloatingLatest => {
                            if let Some(v) = &st.latest_version {
                                format!("↑ v{v} {}", s.badge_floating_latest)
                            } else {
                                s.badge_floating_latest.to_string()
                            }
                        }
                        McpUpdateAction::LocalGitHintOnly => "Git ↑".to_string(),
                        _ => {
                            if let Some(v) = &st.latest_version {
                                format!("↑ v{v}")
                            } else {
                                format!("↑ {}", s.badge_update_avail)
                            }
                        }
                    };
                    badge_row = badge_row.push(
                        container(
                            mono_text(lbl)
                                .size(10)
                                .color(tokens.accent)
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                    );
                }
            }

            let kv_count = match &srv.transport {
                McpTransport::Stdio { env, .. } => env.len(),
                McpTransport::Http { headers, .. } | McpTransport::Sse { headers, .. } => {
                    headers.len()
                }
            };

            let mut subtitle = srv.transport.summary();
            if kv_count > 0 {
                subtitle.push_str(&format!("   ·   {kv_count} env/headers"));
            }

            let info_btn = button(
                column![
                    ui_text(&srv.name)
                        .size(14)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    badge_row,
                    mono_text(subtitle)
                        .size(11)
                        .color(tokens.text_secondary),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .style(nav_button_style(tokens, false))
            .on_press(Message::SelectMcp(srv.agent_id.clone(), srv.name.clone()));

            let toggle_lbl = if srv.enabled {
                s.btn_disable
            } else {
                s.btn_enable
            };
            let toggle_icon_color = if srv.enabled {
                tokens.text_muted
            } else {
                tokens.text_primary
            };

            let mut probe_btn = button(
                row![
                    ui_icon(UiIcon::Zap, 12.0, tokens.text_secondary),
                    text(if probing { s.btn_probing } else { s.btn_probe }).size(11),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(subtle_button_style(tokens, false));
            if !probing {
                probe_btn = probe_btn.on_press(Message::ProbeMcp(srv.clone()));
            }

            let mut actions = row![].spacing(6).align_y(Alignment::Center);
            if let Some(st) = update_status {
                if st.has_actionable_update() {
                    actions = actions.push(
                        button(
                            row![
                                ui_icon(UiIcon::Upgrade, 12.0, tokens.accent),
                                text(s.btn_update_now).size(11).color(tokens.accent),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding([6, 10])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::OpenUpdateMcpModal {
                            entry: srv.clone(),
                            status: st.clone(),
                        }),
                    );
                }
            }
            actions = actions
                .push(probe_btn)
                .push(
                    button(
                        row![
                            ui_icon(UiIcon::Power, 12.0, toggle_icon_color),
                            text(toggle_lbl).size(11),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 10])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::ToggleMcp {
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        target_enabled: !srv.enabled,
                    }),
                )
                .push(
                    button(
                        row![
                            ui_icon(UiIcon::Copy, 12.0, tokens.text_secondary),
                            text(s.btn_copy_to).size(11),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 10])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::OpenCopyMcpModal(srv.clone())),
                )
                .push(
                    button(ui_icon(UiIcon::Edit, 13.0, tokens.text_secondary))
                        .padding([6, 8])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::OpenMcpEditModal(srv.clone())),
                )
                .push(
                    button(ui_icon(UiIcon::Trash, 13.0, tokens.text_muted))
                        .padding([6, 8])
                        .style(ghost_danger_button_style(tokens))
                        .on_press(if srv.managed {
                            Message::OpenDeleteMcpModal(srv.clone())
                        } else {
                            Message::DeleteMcp {
                                agent_id: srv.agent_id.clone(),
                                server_name: srv.name.clone(),
                            }
                        }),
                );

            let card = container(row![info_btn, actions].spacing(10).align_y(Alignment::Center))
                .width(Length::Fill)
                .padding([11, 15])
                .style(surface_card_style(tokens, selected));

            list = list.push(card);
        }

        scrollable(list)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fill)
            .into()
    };

    column![toolbar, body]
        .spacing(12)
        .height(Length::Fill)
        .into()
}

/// 右侧 MCP 详情与 Tools 探活结果抽屉
pub fn view_mcp_detail_drawer<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Option<Element<'a, Message>> {
    let (agent_id, server_name) = app.selected_mcp_key.as_ref()?;
    let srv = app
        .snapshot
        .mcp_servers
        .iter()
        .chain(app.snapshot.hub_only_mcps.iter())
        .find(|m| &m.agent_id == agent_id && &m.name == server_name)?;

    let key = (srv.agent_id.clone(), srv.name.clone());
    let probing = app.probing_mcps.contains(&key);
    let probe_res = app.probe_results.get(&key);

    let mut probe_btn = button(
        row![
            ui_icon(UiIcon::Zap, 12.0, tokens.primary_fg),
            text(if probing { s.btn_probing } else { s.btn_probe })
                .size(11)
                .font(FONT_UI_BOLD),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(primary_button_style(tokens));
    if !probing {
        probe_btn = probe_btn.on_press(Message::ProbeMcp(srv.clone()));
    }

    let header = row![
        text(s.mcp_detail_title)
            .size(15)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary),
        Space::with_width(Length::Fill),
        probe_btn,
        button(ui_icon(UiIcon::Edit, 13.0, tokens.text_secondary))
            .padding([5, 7])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenMcpEditModal(srv.clone())),
        button(ui_icon(UiIcon::X, 13.0, tokens.text_muted))
            .padding([5, 7])
            .style(ghost_action_button_style(tokens))
            .on_press(Message::CloseDetail),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut meta_title_row = row![
        agent_brand_badge(&srv.agent_id, tokens, 22.0, false),
        ui_text(&srv.name)
            .size(16)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary),
        container(
            mono_text(srv.transport.kind_label())
                .size(10)
                .color(tokens.text_secondary)
        )
        .padding([2, 7])
        .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if srv.managed {
        meta_title_row = meta_title_row.push(
            container(
                text(s.badge_managed)
                    .size(10)
                    .color(tokens.accent)
                    .wrapping(text::Wrapping::None),
            )
            .padding([2, 7])
            .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
        );
    }

    let meta_box = container(
        column![
            meta_title_row,
            mono_text(srv.transport.summary())
                .size(11)
                .color(tokens.text_secondary),
            mono_text(format!("Config: {}", srv.config_path.display()))
                .size(10)
                .color(tokens.text_muted),
        ]
        .spacing(6),
    )
    .padding(13)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    let kv_pairs: Vec<(&String, &String)> = match &srv.transport {
        McpTransport::Stdio { env, .. } => env.iter().collect(),
        McpTransport::Http { headers, .. } | McpTransport::Sse { headers, .. } => {
            headers.iter().collect()
        }
    };

    let secret_lbl = if app.settings.mask_secrets {
        s.secrets_masked
    } else {
        s.secrets_visible
    };

    let mut kv_col = column![
        row![
            section_eyebrow(s.mcp_env_headers, tokens),
            Space::with_width(Length::Fill),
            button(text(secret_lbl).size(10))
                .padding([3, 8])
                .style(subtle_button_style(tokens, app.settings.mask_secrets))
                .on_press(Message::ToggleMaskSecrets),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(5);

    if kv_pairs.is_empty() {
        kv_col = kv_col.push(text("—").size(12).color(tokens.text_muted));
    } else {
        for (k, v) in kv_pairs {
            let masked = mask_value_if_sensitive(k, v, app.settings.mask_secrets);
            kv_col = kv_col.push(
                mono_text(format!("{k} = {masked}"))
                    .size(11)
                    .color(tokens.text_secondary),
            );
        }
    }

    let kv_box = container(kv_col)
        .padding(13)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    let mcp_update = app
        .update_report
        .mcps
        .get(&(srv.agent_id.clone(), srv.canonical_key()));
    let mut update_col = column![
        row![
            section_eyebrow(s.detail_update_section, tokens),
            Space::with_width(Length::Fill),
            button(
                row![
                    ui_icon(UiIcon::Link, 11.0, tokens.text_secondary),
                    text(s.btn_bind_source).size(10),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([3, 8])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenBindMcpSourceModal(srv.clone())),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(6);

    if let Some(st) = mcp_update {
        if let Some(src_lbl) = &st.source_label {
            update_col = update_col.push(
                mono_text(src_lbl)
                    .size(11)
                    .color(tokens.text_secondary),
            );
        }
        match &st.kind {
            McpUpdateKind::UpdateAvailable { .. } => {
                let ver_text = format!(
                    "{} → {}",
                    st.current_version.as_deref().unwrap_or("latest"),
                    st.latest_version.as_deref().unwrap_or("new")
                );
                update_col = update_col.push(
                    row![
                        container(mono_text(ver_text).size(10).color(tokens.accent))
                            .padding([2, 7])
                            .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                        Space::with_width(Length::Fill),
                        button(
                            row![
                                ui_icon(UiIcon::Upgrade, 11.0, tokens.primary_fg),
                                text(s.btn_update_now).size(11).font(FONT_UI_BOLD),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding([5, 11])
                        .style(primary_button_style(tokens))
                        .on_press(Message::OpenUpdateMcpModal {
                            entry: srv.clone(),
                            status: st.clone(),
                        }),
                    ]
                    .align_y(Alignment::Center),
                );
            }
            McpUpdateKind::UpToDate => {
                update_col = update_col.push(
                    text(format!(
                        "✓ {} {}",
                        s.badge_up_to_date,
                        st.current_version
                            .as_deref()
                            .map(|v| format!("(v{v})"))
                            .unwrap_or_default()
                    ))
                    .size(11)
                    .color(tokens.success),
                );
            }
            McpUpdateKind::CheckFailed(err) => {
                update_col = update_col.push(ui_text(err).size(11).color(tokens.warning));
            }
            McpUpdateKind::Untracked => {
                update_col = update_col.push(
                    text(s.detail_untracked_hint)
                        .size(11)
                        .color(tokens.text_muted),
                );
            }
        }
    } else {
        update_col = update_col.push(
            text(s.detail_untracked_hint)
                .size(11)
                .color(tokens.text_muted),
        );
    }

    let update_box = container(update_col)
        .padding(13)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    let mut probe_col = column![section_eyebrow(s.mcp_probe_section, tokens)].spacing(7);

    if probing {
        probe_col = probe_col.push(text(s.btn_probing).size(13).color(tokens.accent));
    } else if let Some(res) = probe_res {
        let (summary_icon, summary_line, summary_color) = if res.ok {
            (
                UiIcon::Check,
                format!(
                    "在线 · {}ms · {}{}",
                    res.latency_ms,
                    res.server_info.as_deref().unwrap_or("MCP Server"),
                    res.protocol_version
                        .as_deref()
                        .map(|v| format!(" (proto {v})"))
                        .unwrap_or_default()
                ),
                tokens.success,
            )
        } else if res.auth_required {
            (
                UiIcon::Shield,
                format!("{} ({}ms)", s.mcp_auth_required, res.latency_ms),
                tokens.warning,
            )
        } else {
            (
                UiIcon::X,
                format!("探活失败 ({}ms)", res.latency_ms),
                tokens.danger,
            )
        };
        probe_col = probe_col.push(
            row![
                ui_icon(summary_icon, 13.0, summary_color),
                ui_text(summary_line).size(12).color(summary_color),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );

        if let Some(err) = &res.error_message {
            probe_col = probe_col.push(ui_text(err).size(11).color(tokens.danger));
        }

        if !res.tools.is_empty() {
            probe_col = probe_col.push(
                text(format!("Tools ({})", res.tools.len()))
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
            );
            for tool in &res.tools {
                let mut t_col = column![mono_text(&tool.name)
                    .size(12)
                    .color(tokens.text_primary)]
                .spacing(3);
                if !tool.description.is_empty() {
                    t_col = t_col.push(
                        ui_text(&tool.description)
                            .size(11)
                            .color(tokens.text_secondary),
                    );
                }
                probe_col = probe_col.push(
                    container(t_col)
                        .padding([8, 10])
                        .width(Length::Fill)
                        .style(surface_card_style(tokens, false)),
                );
            }
        }
    } else {
        probe_col = probe_col.push(text(s.mcp_probe_empty).size(12).color(tokens.text_muted));
    }

    let body = column![
        header,
        divider(tokens),
        meta_box,
        update_box,
        kv_box,
        scrollable(probe_col)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fill),
    ]
    .spacing(12)
    .padding(16)
    .height(Length::Fill);

    Some(
        container(body)
            .width(Length::Fixed(app.drawer_width()))
            .height(Length::Fill)
            .style(drawer_style(tokens))
            .into(),
    )
}

/// 新增 / 编辑 MCP 弹窗（可视化表单 + 粘贴 JSON/TOML 片段导入）
pub fn view_mcp_editor_modal<'a>(
    tokens: UiTokens,
    s: Strings,
    modal: &'a McpEditorModalState,
) -> Element<'a, Message> {
    let title = if modal.editing_existing {
        s.mcp_modal_edit_title
    } else {
        s.mcp_modal_add_title
    };

    let mut card = column![
        row![
            agent_brand_badge(&modal.agent_id, tokens, 24.0, false),
            text(title)
                .size(19)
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
    ]
    .spacing(11)
    .width(Length::Fill);

    if !modal.editing_existing {
        card = card.push(
            container(
                row![
                    button(text(s.mcp_tab_form).size(12))
                        .padding([6, 14])
                        .style(segmented_button_style(
                            tokens,
                            modal.tab == McpEditorTab::Form
                        ))
                        .on_press(Message::McpEditorTabChanged(McpEditorTab::Form)),
                    button(text(s.mcp_tab_paste).size(12))
                        .padding([6, 14])
                        .style(segmented_button_style(
                            tokens,
                            modal.tab == McpEditorTab::PasteSnippet
                        ))
                        .on_press(Message::McpEditorTabChanged(McpEditorTab::PasteSnippet)),
                ]
                .spacing(4),
            )
            .padding(3)
            .style(recessed_track_style(tokens)),
        );
    }

    card = card.push(divider(tokens));

    if modal.is_managed {
        card = card.push(
            container(
                row![
                    ui_icon(UiIcon::Link, 12.0, tokens.accent),
                    ui_text(s.managed_mcp_edit_hint)
                        .size(11)
                        .color(tokens.accent),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 11])
            .width(Length::Fill)
            .style(badge_style(tokens.accent_soft, tokens.accent)),
        );
    }

    match modal.tab {
        McpEditorTab::Form => {
            let transport_seg = container(
                row![
                    button(text("stdio").size(12).font(FONT_MONO))
                        .padding([5, 16])
                        .style(segmented_button_style(
                            tokens,
                            modal.transport_kind == McpTransportKind::Stdio
                        ))
                        .on_press(Message::McpFormTransportChanged(McpTransportKind::Stdio)),
                    button(text("http").size(12).font(FONT_MONO))
                        .padding([5, 16])
                        .style(segmented_button_style(
                            tokens,
                            modal.transport_kind == McpTransportKind::Http
                        ))
                        .on_press(Message::McpFormTransportChanged(McpTransportKind::Http)),
                    button(text("sse").size(12).font(FONT_MONO))
                        .padding([5, 16])
                        .style(segmented_button_style(
                            tokens,
                            modal.transport_kind == McpTransportKind::Sse
                        ))
                        .on_press(Message::McpFormTransportChanged(McpTransportKind::Sse)),
                ]
                .spacing(4),
            )
            .padding(3)
            .style(recessed_track_style(tokens));

            card = card
                .push(section_eyebrow(s.mcp_field_name, tokens))
                .push(
                    text_input("github", &modal.name)
                        .on_input(Message::McpFormNameChanged)
                        .style(modern_input_style(tokens))
                        .font(FONT_MONO)
                        .padding([8, 12]),
                )
                .push(section_eyebrow(s.mcp_field_transport, tokens))
                .push(transport_seg);

            match modal.transport_kind {
                McpTransportKind::Stdio => {
                    card = card
                        .push(section_eyebrow(s.mcp_field_command, tokens))
                        .push(
                            text_input("npx", &modal.command)
                                .on_input(Message::McpFormCommandChanged)
                                .style(modern_input_style(tokens))
                                .font(FONT_MONO)
                                .padding([8, 12]),
                        )
                        .push(section_eyebrow(s.mcp_field_args, tokens))
                        .push(
                            text_input("-y @modelcontextprotocol/server-github", &modal.args)
                                .on_input(Message::McpFormArgsChanged)
                                .style(modern_input_style(tokens))
                                .font(FONT_MONO)
                                .padding([8, 12]),
                        )
                        .push(section_eyebrow(s.mcp_field_cwd, tokens))
                        .push(
                            text_input("(optional)", &modal.cwd)
                                .on_input(Message::McpFormCwdChanged)
                                .style(modern_input_style(tokens))
                                .font(FONT_MONO)
                                .padding([8, 12]),
                        );
                }
                McpTransportKind::Http | McpTransportKind::Sse => {
                    card = card
                        .push(section_eyebrow(s.mcp_field_url, tokens))
                        .push(
                            text_input("https://example.com/mcp", &modal.url)
                                .on_input(Message::McpFormUrlChanged)
                                .style(modern_input_style(tokens))
                                .font(FONT_MONO)
                                .padding([8, 12]),
                        );
                }
            }

            card = card
                .push(section_eyebrow(s.mcp_field_kv, tokens))
                .push(
                    text_editor(&modal.kv_editor)
                        .font(FONT_MONO)
                        .style(modern_editor_style(tokens))
                        .height(Length::Fixed(110.0))
                        .on_action(Message::McpFormKvAction),
                );
        }
        McpEditorTab::PasteSnippet => {
            card = card
                .push(text(s.mcp_paste_hint).size(12).color(tokens.text_secondary))
                .push(
                    text_input("可选默认服务名（仅当粘贴单个无名对象时需要）", &modal.name)
                        .on_input(Message::McpFormNameChanged)
                        .style(modern_input_style(tokens))
                        .padding([8, 12]),
                )
                .push(
                    text_editor(&modal.snippet_editor)
                        .font(FONT_MONO)
                        .style(modern_editor_style(tokens))
                        .height(Length::Fixed(240.0))
                        .on_action(Message::McpSnippetAction),
                );
        }
    }

    if let Some(err) = &modal.error {
        card = card.push(text(err).size(12).color(tokens.danger));
    }

    let submit_btn = match modal.tab {
        McpEditorTab::Form => button(text(s.btn_save).size(13).font(FONT_UI_BOLD))
            .padding([9, 18])
            .style(primary_button_style(tokens))
            .on_press(Message::SaveMcpForm),
        McpEditorTab::PasteSnippet => {
            button(text(s.mcp_btn_import_snippet).size(13).font(FONT_UI_BOLD))
                .padding([9, 18])
                .style(primary_button_style(tokens))
                .on_press(Message::ImportMcpSnippet)
        }
    };

    card = card.push(
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            submit_btn,
        ]
        .spacing(10),
    );

    container(
        container(card)
            .padding(26)
            .width(Length::Fill)
            .max_width(712.0)
            .style(modal_card_style(tokens)),
    )
    .padding(24)
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

/// 跨 Agent 一键复制并自动转译 MCP 弹窗（仅显示已安装 Agent + 一键全选/取消）
pub fn view_copy_mcp_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a CopyMcpModalState,
) -> Element<'a, Message> {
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
        .on_press(Message::CopyMcpScopeChanged(Scope::Global)),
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
            .on_press(Message::CopyMcpScopeChanged(sc)),
        );
    }

    let eligible_targets: Vec<AgentProfile> = app
        .engine
        .discover_detected_agents(&modal.target_scope, &app.settings)
        .into_iter()
        .filter(|a| a.supports_mcp())
        .filter(|a| !(modal.target_scope == app.active_scope && a.id == modal.source.agent_id))
        .collect();

    let total_targets = eligible_targets.len();
    let selected_targets = eligible_targets
        .iter()
        .filter(|a| modal.selected_target_ids.contains(&a.id))
        .count();

    let mut targets_col = column![].spacing(6);
    for agent in eligible_targets {
        let checked = modal.selected_target_ids.contains(&agent.id);
        let cfg_hint = agent
            .mcp_config_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let check_box = checkbox_indicator(
            tokens,
            checked,
            ui_icon(UiIcon::Check, 11.0, tokens.primary_fg),
        );

        let btn_inner = row![
            check_box,
            agent_brand_badge(&agent.id, tokens, 22.0, false),
            column![
                row![
                    ui_text(agent.name.clone())
                        .size(13)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    container(
                        mono_text(agent.mcp_format.label())
                            .size(10)
                            .color(tokens.text_secondary)
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                mono_text(cfg_hint)
                    .size(10)
                    .color(tokens.text_muted),
            ]
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        targets_col = targets_col.push(
            button(btn_inner)
                .width(Length::Fill)
                .padding([9, 12])
                .style(selectable_row_style(tokens, checked))
                .on_press(Message::CopyMcpToggleTarget(agent.id)),
        );
    }

    let mut select_all_btn = button(text(s.btn_select_all).size(11))
        .padding([3, 9])
        .style(ghost_action_button_style(tokens));
    if total_targets > 0 && selected_targets < total_targets {
        select_all_btn = select_all_btn.on_press(Message::CopyMcpSelectAllTargets);
    }
    let mut clear_all_btn = button(text(s.btn_deselect_all).size(11))
        .padding([3, 9])
        .style(ghost_action_button_style(tokens));
    if selected_targets > 0 {
        clear_all_btn = clear_all_btn.on_press(Message::CopyMcpClearTargets);
    }

    let mut run_btn = button(
        text(format!(
            "{} ({})",
            s.modal_copy_run,
            modal.selected_target_ids.len()
        ))
        .size(13)
        .font(FONT_UI_BOLD),
    )
    .padding([9, 18])
    .style(primary_button_style(tokens));
    if !modal.selected_target_ids.is_empty() {
        run_btn = run_btn.on_press(Message::ExecuteCopyMcpModal);
    }

    let card = column![
        row![
            column![
                text(s.mcp_copy_title)
                    .size(19)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                mono_text(format!(
                    "{} ({}) — {}",
                    modal.source.name,
                    modal.source.transport.kind_label(),
                    modal.source.transport.summary()
                ))
                .size(11)
                .color(tokens.text_secondary),
            ]
            .spacing(4),
            Space::with_width(Length::Fill),
            button(ui_icon(UiIcon::X, 14.0, tokens.text_muted))
                .padding([6, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center),
        divider(tokens),
        section_eyebrow(s.modal_copy_target_scope, tokens),
        scope_row,
        row![
            section_eyebrow(s.modal_copy_select_targets, tokens),
            container(
                row![
                    text(s.selected_label).size(10).color(if selected_targets > 0 {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    }),
                    mono_text(format!("{selected_targets} / {total_targets}"))
                        .size(10)
                        .color(if selected_targets > 0 {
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
                if selected_targets > 0 {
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
        .align_y(Alignment::Center),
        container(
            scrollable(targets_col)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed(260.0)),
        )
        .padding(8)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        button(
            row![
                checkbox_indicator(
                    tokens,
                    modal.overwrite,
                    ui_icon(UiIcon::Check, 11.0, tokens.primary_fg),
                ),
                text(s.mcp_copy_overwrite).size(12),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([7, 11])
        .style(subtle_button_style(tokens, modal.overwrite))
        .on_press(Message::CopyMcpToggleOverwrite),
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
    .width(Length::Fill);

    container(
        container(card)
            .padding(26)
            .width(Length::Fill)
            .max_width(692.0)
            .style(modal_card_style(tokens)),
    )
    .padding(24)
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}
