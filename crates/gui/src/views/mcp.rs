use crate::app::{
    CopyMcpModalState, McpEditorModalState, McpEditorTab, McpTransportKind, Message,
    SkillsManagerApp,
};
use crate::i18n::Strings;
use crate::theme::{
    badge_style, danger_button_style, drawer_style, nav_button_style, primary_button_style,
    status_pill_button_style, subtle_button_style, surface_card_style, UiTokens,
};
use iced::widget::{
    button, column, container, horizontal_rule, row, scrollable, text, text_editor, text_input,
    Space,
};
use iced::{Alignment, Element, Length};
use skills_manager_core::mcp::mask_value_if_sensitive;
use skills_manager_core::{AgentProfile, McpServerEntry, McpTransport, Scope};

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

    let mut toolbar = row![
        button(text(s.btn_add_mcp).size(12))
            .padding([6, 12])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenMcpAddModal(agent.id.clone())),
        button(text(secret_label).size(12))
            .padding([6, 10])
            .style(subtle_button_style(tokens, app.settings.mask_secrets))
            .on_press(Message::ToggleMaskSecrets),
        Space::with_width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if let Some(cfg_path) = &agent.mcp_config_path {
        toolbar = toolbar.push(
            button(text(s.btn_open_config).size(12))
                .padding([6, 10])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenPath(cfg_path.clone())),
        );
    }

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

    let body: Element<'a, Message> = if servers.is_empty() {
        container(text(s.mcp_empty).size(14).color(tokens.text_muted))
            .padding(24)
            .width(Length::Fill)
            .style(surface_card_style(tokens, false))
            .into()
    } else {
        let mut list = column![].spacing(8);

        for srv in servers {
            let key = (srv.agent_id.clone(), srv.name.clone());
            let selected = app.selected_mcp_key.as_ref() == Some(&key);
            let probing = app.probing_mcps.contains(&key);
            let probe_res = app.probe_results.get(&key);

            let (status_text, status_fg, status_bg) = if srv.enabled {
                (s.status_enabled, tokens.success, tokens.success_soft)
            } else if srv.disabled_via_stash {
                (s.mcp_status_stashed, tokens.warning, tokens.warning_soft)
            } else {
                (s.status_disabled, tokens.text_muted, tokens.bg_elevated)
            };

            let mut title_row = row![
                text(&srv.name).size(14).color(tokens.text_primary),
                container(text(srv.transport.kind_label()).size(10).color(tokens.accent))
                    .padding([2, 6])
                    .style(badge_style(tokens.accent_soft, tokens.accent)),
                container(text(status_text).size(10).color(status_fg))
                    .padding([2, 6])
                    .style(badge_style(status_bg, status_fg)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if probing {
                title_row = title_row.push(
                    container(text(s.btn_probing).size(10).color(tokens.accent))
                        .padding([2, 6])
                        .style(badge_style(tokens.accent_soft, tokens.accent)),
                );
            } else if let Some(res) = probe_res {
                if res.ok {
                    title_row = title_row.push(
                        container(
                            text(format!("✓ {} tools · {}ms", res.tools.len(), res.latency_ms))
                                .size(10)
                                .color(tokens.success),
                        )
                        .padding([2, 6])
                        .style(badge_style(tokens.success_soft, tokens.success)),
                    );
                } else if res.auth_required {
                    title_row = title_row.push(
                        container(text(s.mcp_auth_required).size(10).color(tokens.warning))
                            .padding([2, 6])
                            .style(badge_style(tokens.warning_soft, tokens.warning)),
                    );
                } else {
                    title_row = title_row.push(
                        container(text("✕ Probe Failed").size(10).color(tokens.danger))
                            .padding([2, 6])
                            .style(badge_style(tokens.danger_soft, tokens.danger)),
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
                    title_row,
                    text(subtitle).size(12).color(tokens.text_secondary),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .style(nav_button_style(tokens, false))
            .on_press(Message::SelectMcp(srv.agent_id.clone(), srv.name.clone()));

            let (toggle_lbl, t_fg, t_bg) = if srv.enabled {
                (s.btn_disable, tokens.warning, tokens.warning_soft)
            } else {
                (s.btn_enable, tokens.success, tokens.success_soft)
            };

            let mut probe_btn = button(text(if probing { s.btn_probing } else { s.btn_probe }).size(11))
                .padding([5, 9])
                .style(subtle_button_style(tokens, false));
            if !probing {
                probe_btn = probe_btn.on_press(Message::ProbeMcp(srv.clone()));
            }

            let actions = row![
                probe_btn,
                button(text(toggle_lbl).size(11))
                    .padding([5, 9])
                    .style(status_pill_button_style(t_fg, t_bg))
                    .on_press(Message::ToggleMcp {
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                        target_enabled: !srv.enabled,
                    }),
                button(text(s.btn_copy_to).size(11))
                    .padding([5, 9])
                    .style(status_pill_button_style(tokens.accent, tokens.accent_soft))
                    .on_press(Message::OpenCopyMcpModal(srv.clone())),
                button(text(s.btn_edit).size(11))
                    .padding([5, 9])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::OpenMcpEditModal(srv.clone())),
                button(text(s.btn_delete).size(11))
                    .padding([5, 9])
                    .style(danger_button_style(tokens))
                    .on_press(Message::DeleteMcp {
                        agent_id: srv.agent_id.clone(),
                        server_name: srv.name.clone(),
                    }),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            let card = container(row![info_btn, actions].spacing(8).align_y(Alignment::Center))
                .width(Length::Fill)
                .padding([8, 12])
                .style(surface_card_style(tokens, selected));

            list = list.push(card);
        }

        scrollable(list).height(Length::Fill).into()
    };

    column![toolbar, body]
        .spacing(10)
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
        .find(|m| &m.agent_id == agent_id && &m.name == server_name)?;

    let key = (srv.agent_id.clone(), srv.name.clone());
    let probing = app.probing_mcps.contains(&key);
    let probe_res = app.probe_results.get(&key);

    let mut probe_btn = button(text(if probing { s.btn_probing } else { s.btn_probe }).size(11))
        .padding([4, 8])
        .style(primary_button_style(tokens));
    if !probing {
        probe_btn = probe_btn.on_press(Message::ProbeMcp(srv.clone()));
    }

    let header = row![
        text(s.mcp_detail_title).size(15).color(tokens.text_primary),
        Space::with_width(Length::Fill),
        probe_btn,
        button(text(s.btn_edit).size(11))
            .padding([4, 8])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenMcpEditModal(srv.clone())),
        button(text(s.detail_close).size(11))
            .padding([4, 8])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::CloseDetail),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let meta_box = container(
        column![
            row![
                text(&srv.name).size(16).color(tokens.text_primary),
                container(text(srv.transport.kind_label()).size(10).color(tokens.accent))
                    .padding([2, 6])
                    .style(badge_style(tokens.accent_soft, tokens.accent)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(srv.transport.summary())
                .size(12)
                .color(tokens.text_secondary),
            text(format!("Config: {}", srv.config_path.display()))
                .size(11)
                .color(tokens.text_muted),
        ]
        .spacing(5),
    )
    .padding(10)
    .width(Length::Fill)
    .style(surface_card_style(tokens, false));

    // 环境变量 / 请求头（带一键脱敏开关）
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
            text(s.mcp_env_headers).size(12).color(tokens.text_muted),
            Space::with_width(Length::Fill),
            button(text(secret_lbl).size(10))
                .padding([2, 6])
                .style(subtle_button_style(tokens, app.settings.mask_secrets))
                .on_press(Message::ToggleMaskSecrets),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(4);

    if kv_pairs.is_empty() {
        kv_col = kv_col.push(text("—").size(12).color(tokens.text_muted));
    } else {
        for (k, v) in kv_pairs {
            let masked = mask_value_if_sensitive(k, v, app.settings.mask_secrets);
            kv_col = kv_col.push(
                text(format!("{k} = {masked}"))
                    .size(11)
                    .color(tokens.text_secondary),
            );
        }
    }

    let kv_box = container(kv_col)
        .padding(10)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    // 协议探活与暴露 Tools 列表
    let mut probe_col = column![
        text(s.mcp_probe_section).size(12).color(tokens.text_muted),
    ]
    .spacing(6);

    if probing {
        probe_col = probe_col.push(text(s.btn_probing).size(13).color(tokens.accent));
    } else if let Some(res) = probe_res {
        let summary_line = if res.ok {
            format!(
                "✓ 在线 · {}ms · {}{}",
                res.latency_ms,
                res.server_info.as_deref().unwrap_or("MCP Server"),
                res.protocol_version
                    .as_deref()
                    .map(|v| format!(" (proto {v})"))
                    .unwrap_or_default()
            )
        } else if res.auth_required {
            format!("🔒 {} ({}ms)", s.mcp_auth_required, res.latency_ms)
        } else {
            format!("✕ 探活失败 ({}ms)", res.latency_ms)
        };
        let summary_color = if res.ok {
            tokens.success
        } else if res.auth_required {
            tokens.warning
        } else {
            tokens.danger
        };
        probe_col = probe_col.push(text(summary_line).size(12).color(summary_color));

        if let Some(err) = &res.error_message {
            probe_col = probe_col.push(text(err).size(11).color(tokens.danger));
        }

        if !res.tools.is_empty() {
            probe_col = probe_col.push(
                text(format!("Tools ({})", res.tools.len()))
                    .size(12)
                    .color(tokens.text_primary),
            );
            for tool in &res.tools {
                let mut t_col = column![text(&tool.name).size(12).color(tokens.accent)].spacing(2);
                if !tool.description.is_empty() {
                    t_col = t_col.push(
                        text(&tool.description)
                            .size(11)
                            .color(tokens.text_secondary),
                    );
                }
                probe_col = probe_col.push(
                    container(t_col)
                        .padding([6, 8])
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
        horizontal_rule(1),
        meta_box,
        kv_box,
        scrollable(probe_col).height(Length::Fill),
    ]
    .spacing(10)
    .padding(14)
    .height(Length::Fill);

    Some(
        container(body)
            .width(Length::Fixed(430.0))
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
        text(title).size(18).color(tokens.text_primary),
    ]
    .spacing(10)
    .max_width(640);

    if !modal.editing_existing {
        card = card.push(
            row![
                button(text(s.mcp_tab_form).size(12))
                    .padding([6, 12])
                    .style(subtle_button_style(tokens, modal.tab == McpEditorTab::Form))
                    .on_press(Message::McpEditorTabChanged(McpEditorTab::Form)),
                button(text(s.mcp_tab_paste).size(12))
                    .padding([6, 12])
                    .style(subtle_button_style(tokens, modal.tab == McpEditorTab::PasteSnippet))
                    .on_press(Message::McpEditorTabChanged(McpEditorTab::PasteSnippet)),
            ]
            .spacing(8),
        );
    }

    card = card.push(horizontal_rule(1));

    match modal.tab {
        McpEditorTab::Form => {
            card = card
                .push(text(s.mcp_field_name).size(12).color(tokens.text_secondary))
                .push(
                    text_input("github", &modal.name)
                        .on_input(Message::McpFormNameChanged)
                        .padding(8),
                )
                .push(text(s.mcp_field_transport).size(12).color(tokens.text_secondary))
                .push(
                    row![
                        button(text("stdio").size(12))
                            .padding([5, 14])
                            .style(subtle_button_style(
                                tokens,
                                modal.transport_kind == McpTransportKind::Stdio
                            ))
                            .on_press(Message::McpFormTransportChanged(McpTransportKind::Stdio)),
                        button(text("http").size(12))
                            .padding([5, 14])
                            .style(subtle_button_style(
                                tokens,
                                modal.transport_kind == McpTransportKind::Http
                            ))
                            .on_press(Message::McpFormTransportChanged(McpTransportKind::Http)),
                        button(text("sse").size(12))
                            .padding([5, 14])
                            .style(subtle_button_style(
                                tokens,
                                modal.transport_kind == McpTransportKind::Sse
                            ))
                            .on_press(Message::McpFormTransportChanged(McpTransportKind::Sse)),
                    ]
                    .spacing(8),
                );

            match modal.transport_kind {
                McpTransportKind::Stdio => {
                    card = card
                        .push(text(s.mcp_field_command).size(12).color(tokens.text_secondary))
                        .push(
                            text_input("npx", &modal.command)
                                .on_input(Message::McpFormCommandChanged)
                                .padding(8),
                        )
                        .push(text(s.mcp_field_args).size(12).color(tokens.text_secondary))
                        .push(
                            text_input("-y @modelcontextprotocol/server-github", &modal.args)
                                .on_input(Message::McpFormArgsChanged)
                                .padding(8),
                        )
                        .push(text(s.mcp_field_cwd).size(12).color(tokens.text_secondary))
                        .push(
                            text_input("(optional)", &modal.cwd)
                                .on_input(Message::McpFormCwdChanged)
                                .padding(8),
                        );
                }
                McpTransportKind::Http | McpTransportKind::Sse => {
                    card = card
                        .push(text(s.mcp_field_url).size(12).color(tokens.text_secondary))
                        .push(
                            text_input("https://example.com/mcp", &modal.url)
                                .on_input(Message::McpFormUrlChanged)
                                .padding(8),
                        );
                }
            }

            card = card
                .push(text(s.mcp_field_kv).size(12).color(tokens.text_secondary))
                .push(
                    text_editor(&modal.kv_editor)
                        .height(Length::Fixed(110.0))
                        .on_action(Message::McpFormKvAction),
                );
        }
        McpEditorTab::PasteSnippet => {
            card = card
                .push(text(s.mcp_paste_hint).size(12).color(tokens.text_secondary))
                .push(
                    text_input(
                        "可选默认服务名（仅当粘贴单个无名对象时需要）",
                        &modal.name,
                    )
                    .on_input(Message::McpFormNameChanged)
                    .padding(7),
                )
                .push(
                    text_editor(&modal.snippet_editor)
                        .height(Length::Fixed(240.0))
                        .on_action(Message::McpSnippetAction),
                );
        }
    }

    if let Some(err) = &modal.error {
        card = card.push(text(err).size(12).color(tokens.danger));
    }

    let submit_btn = match modal.tab {
        McpEditorTab::Form => button(text(s.btn_save).size(13))
            .padding([8, 16])
            .style(primary_button_style(tokens))
            .on_press(Message::SaveMcpForm),
        McpEditorTab::PasteSnippet => button(text(s.mcp_btn_import_snippet).size(13))
            .padding([8, 16])
            .style(primary_button_style(tokens))
            .on_press(Message::ImportMcpSnippet),
    };

    card = card.push(
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13))
                .padding([8, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            submit_btn,
        ]
        .spacing(10),
    );

    container(
        container(card)
            .padding(20)
            .style(surface_card_style(tokens, false)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

/// 跨 Agent 一键复制并自动转译 MCP 弹窗
pub fn view_copy_mcp_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a CopyMcpModalState,
) -> Element<'a, Message> {
    let mut scope_row = row![
        button(text(s.scope_global).size(12))
            .padding([5, 10])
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
            button(text(sc.display_label()).size(12))
                .padding([5, 10])
                .style(subtle_button_style(tokens, active))
                .on_press(Message::CopyMcpScopeChanged(sc)),
        );
    }

    let targets = app
        .engine
        .discover_agents(&modal.target_scope, &app.settings);

    let mut targets_col = column![].spacing(6);
    for agent in targets
        .into_iter()
        .filter(|a| a.supports_mcp() && (a.detected || app.settings.show_uninstalled_agents))
    {
        if modal.target_scope == app.active_scope && agent.id == modal.source.agent_id {
            continue;
        }
        let checked = modal.selected_target_ids.contains(&agent.id);
        let mark = if checked { "☑" } else { "☐" };
        let cfg_hint = agent
            .mcp_config_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let btn_inner = row![
            text(mark).size(14).color(if checked {
                tokens.accent
            } else {
                tokens.text_muted
            }),
            container(text(agent.short_tag.clone()).size(10).color(tokens.accent))
                .padding([2, 5])
                .style(badge_style(tokens.accent_soft, tokens.accent)),
            column![
                row![
                    text(agent.name.clone()).size(13).color(tokens.text_primary),
                    container(text(agent.mcp_format.label()).size(10).color(tokens.success))
                        .padding([1, 6])
                        .style(badge_style(tokens.success_soft, tokens.success)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(cfg_hint).size(10).color(tokens.text_muted),
            ]
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        targets_col = targets_col.push(
            button(btn_inner)
                .width(Length::Fill)
                .padding([8, 12])
                .style(nav_button_style(tokens, checked))
                .on_press(Message::CopyMcpToggleTarget(agent.id)),
        );
    }

    let ow_mark = if modal.overwrite { "☑" } else { "☐" };
    let mut run_btn = button(
        text(format!(
            "{} ({})",
            s.modal_copy_run,
            modal.selected_target_ids.len()
        ))
        .size(13),
    )
    .padding([8, 16])
    .style(primary_button_style(tokens));
    if !modal.selected_target_ids.is_empty() {
        run_btn = run_btn.on_press(Message::ExecuteCopyMcpModal);
    }

    let card = column![
        text(s.mcp_copy_title).size(18).color(tokens.text_primary),
        text(format!(
            "{} ({}) — {}",
            modal.source.name,
            modal.source.transport.kind_label(),
            modal.source.transport.summary()
        ))
        .size(12)
        .color(tokens.accent),
        horizontal_rule(1),
        text(s.modal_copy_target_scope)
            .size(12)
            .color(tokens.text_secondary),
        scope_row,
        text(s.modal_copy_select_targets)
            .size(12)
            .color(tokens.text_secondary),
        scrollable(targets_col).height(Length::Fixed(260.0)),
        button(text(format!("{ow_mark} {}", s.mcp_copy_overwrite)).size(12))
            .padding([5, 8])
            .style(subtle_button_style(tokens, modal.overwrite))
            .on_press(Message::CopyMcpToggleOverwrite),
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13))
                .padding([8, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            run_btn,
        ]
        .spacing(10),
    ]
    .spacing(10)
    .max_width(600);

    container(
        container(card)
            .padding(20)
            .style(surface_card_style(tokens, false)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}
