use crate::app::{
    Message, SkillsManagerApp, StoreKind, StoreMcpInstallModalState, StoreSkillInstallModalState,
    StoreSkillUpdateModalState, StoreUninstallModalState, StoreUninstallTarget,
};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    badge_style, checkbox_indicator, danger_button_style, divider, drawer_style,
    ghost_action_button_style, ghost_danger_button_style, hero_panel_style, kpi_chip,
    list_well_style, modal_card_style, modern_input_style, mono_text, nav_button_style,
    pill_badge_style, primary_button_style, recessed_track_style, section_eyebrow,
    segmented_button_style, selectable_row_style, status_pill_button_style, subtle_button_style,
    surface_card_style, thin_scrollable_style, truncate_single_line, ui_text, UiTokens, FONT_MONO,
    FONT_UI_BOLD,
};
use iced::widget::{
    button, column, container, markdown, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Element, Length};
use skills_manager_core::{
    detect_binary_available, AgentProfile, McpRuntimeKind, Scope, SkillOrigin,
};

fn format_installs(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn compact_runtime_label(rt: McpRuntimeKind) -> &'static str {
    match rt {
        McpRuntimeKind::Npm => "npm",
        McpRuntimeKind::Pypi => "PyPI",
        McpRuntimeKind::Oci => "Docker",
        McpRuntimeKind::Cargo => "Cargo",
        McpRuntimeKind::Nuget => "NuGet",
        McpRuntimeKind::RemoteHttp => "HTTP",
        McpRuntimeKind::RemoteSse => "SSE",
        McpRuntimeKind::CustomStdio => "Stdio",
    }
}

fn center_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let max_w = (app.window_width - 64.0).clamp(540.0, 820.0);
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

/// 独立一级页面：Skills 商店
pub fn view_skill_store<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let skill_actions = row![
        button(
            row![
                ui_icon(UiIcon::Link, 13.0, tokens.text_secondary),
                text(s.btn_manage_sources)
                    .size(12)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 12])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::OpenSettingsSources(StoreKind::Skills)),
        button(ui_icon(UiIcon::Refresh, 14.0, tokens.text_secondary))
            .padding([7, 9])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::SkillStoreSearch(true)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let skill_title_col = column![
        row![
            ui_icon(UiIcon::Store, 20.0, tokens.text_primary),
            text(s.nav_skill_store)
                .size(20)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary)
                .wrapping(text::Wrapping::None),
            Space::with_width(Length::Fixed(6.0)),
            kpi_chip(
                app.skill_store_items.len().to_string(),
                "Skills",
                tokens.text_primary,
                tokens,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(s.skill_store_subtitle)
            .size(12)
            .color(tokens.text_muted),
    ]
    .spacing(5)
    .width(Length::Fill);

    let header_inner: Element<'a, Message> = if app.main_content_width() < 760.0 {
        column![skill_title_col, skill_actions].spacing(10).into()
    } else {
        row![skill_title_col, skill_actions]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
    };

    let header = container(header_inner)
        .padding([16, 20])
        .width(Length::Fill)
        .style(hero_panel_style(tokens));

    let search_bar = row![
        text_input(s.store_search_skills_ph, &app.skill_store_query)
            .on_input(Message::SkillStoreQueryChanged)
            .on_submit(Message::SkillStoreSearch(false))
            .style(modern_input_style(tokens))
            .padding([9, 12])
            .size(13)
            .width(Length::Fill),
        button(
            text(if app.skill_store_loading {
                s.store_loading
            } else {
                s.btn_search
            })
            .size(12)
            .font(FONT_UI_BOLD),
        )
        .padding([9, 18])
        .style(primary_button_style(tokens))
        .on_press(Message::SkillStoreSearch(false)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // 数据源筛选条（全部 / 精选 / skills.sh / 自定义源）
    let mut filter_row = row![
        button(text(s.source_all).size(11))
            .padding([5, 11])
            .style(segmented_button_style(
                tokens,
                app.skill_store_source_filter.is_none()
            ))
            .on_press(Message::SkillStoreFilterSource(None)),
        button(text(s.source_curated).size(11))
            .padding([5, 11])
            .style(segmented_button_style(
                tokens,
                app.skill_store_source_filter.as_deref() == Some("curated")
            ))
            .on_press(Message::SkillStoreFilterSource(Some("curated".into()))),
        button(text(s.source_skills_sh).size(11))
            .padding([5, 11])
            .style(segmented_button_style(
                tokens,
                app.skill_store_source_filter.as_deref() == Some("skills.sh")
            ))
            .on_press(Message::SkillStoreFilterSource(Some("skills.sh".into()))),
    ]
    .spacing(4);

    for src in app
        .settings
        .custom_skill_sources
        .iter()
        .filter(|x| x.enabled)
    {
        let fid = format!("custom:{}", src.id);
        let active = app.skill_store_source_filter.as_deref() == Some(fid.as_str());
        filter_row = filter_row.push(
            button(ui_text(&src.name).size(11))
                .padding([5, 11])
                .style(segmented_button_style(tokens, active))
                .on_press(Message::SkillStoreFilterSource(Some(fid))),
        );
    }

    let filter_bar = container(filter_row)
        .padding(3)
        .style(recessed_track_style(tokens));

    let mut quick_topics = row![].spacing(6).align_y(Alignment::Center);
    for (lbl, q_kw) in [
        ("热门", ""),
        ("Agent", "agent"),
        ("代码", "code"),
        ("设计/UI", "design"),
        ("React", "react"),
        ("测试", "test"),
        ("Git", "git"),
        ("文档", "doc"),
    ] {
        let active = app.skill_store_query.trim().eq_ignore_ascii_case(q_kw);
        quick_topics = quick_topics.push(
            button(text(lbl).size(11).wrapping(text::Wrapping::None))
                .padding([4, 10])
                .style(subtle_button_style(tokens, active))
                .on_press(Message::SkillStoreQuickTopic(q_kw.to_string())),
        );
    }

    let filter_line: Element<'a, Message> = if app.main_content_width() < 860.0 {
        column![filter_bar, quick_topics].spacing(8).into()
    } else {
        row![filter_bar, Space::with_width(Length::Fill), quick_topics]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    };

    let mut page = column![header, search_bar, filter_line]
        .spacing(10)
        .height(Length::Fill);

    if !app.skill_store_warnings.is_empty() {
        page = page.push(
            container(
                ui_text(app.skill_store_warnings.join(" · "))
                    .size(11)
                    .color(tokens.warning),
            )
            .padding([7, 12])
            .width(Length::Fill)
            .style(badge_style(tokens.warning_soft, tokens.warning)),
        );
    }

    let body: Element<'a, Message> = if app.skill_store_loading && app.skill_store_items.is_empty() {
        container(text(s.store_loading).size(13).color(tokens.text_muted))
            .padding(40)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .style(surface_card_style(tokens, false))
            .into()
    } else if app.skill_store_items.is_empty() {
        container(
            column![
                empty_hub_illustration(200.0, tokens),
                text(s.store_empty).size(13).color(tokens.text_secondary),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .padding(36)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into()
    } else {
        let mut list = column![].spacing(8);
        let visible_limit = app.skill_store_visible_limit.max(60);
        let total_items = app.skill_store_items.len();
        let narrow_cards = app.main_content_width() < 620.0;
        for item in app.skill_store_items.iter().take(visible_limit) {
            let selected = app.selected_store_skill_id.as_deref() == Some(item.id.as_str());
            let matched_installed = app.matching_installed_skills(item);
            let installed_agents = distinct_skill_agent_count(&matched_installed);
            let has_update = app.has_store_skill_update(&matched_installed);

            // 徽章统一独立成行并禁止断字，杜绝窄列下被挤压成竖排单字胶囊
            let mut badge_row = row![].spacing(6).align_y(Alignment::Center);
            if installed_agents > 0 {
                badge_row = badge_row.push(
                    container(
                        row![
                            ui_icon(UiIcon::Check, 10.0, tokens.success),
                            text(format!("{} ({installed_agents})", s.badge_installed))
                                .size(10)
                                .color(tokens.success)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(3)
                        .align_y(Alignment::Center),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.success_soft, tokens.success)),
                );
            }
            if has_update {
                badge_row = badge_row.push(
                    container(
                        text(format!("↑ {}", s.badge_update_avail))
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }
            badge_row = badge_row.push(
                container(
                    ui_text(truncate_single_line(&item.source_label, 18))
                        .size(10)
                        .color(tokens.text_secondary)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
            );
            if let Some(cnt) = item.installs {
                badge_row = badge_row.push(
                    container(
                        mono_text(format!("{} installs", format_installs(cnt)))
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }

            let desc_text = if !item.description.trim().is_empty() {
                truncate_single_line(&item.description, 120)
            } else {
                format!("GitHub: {}", item.repo)
            };

            let mut meta_parts = Vec::new();
            if !item.dir_name.eq_ignore_ascii_case(&item.name) {
                meta_parts.push(item.dir_name.clone());
            }
            meta_parts.push(item.repo.clone());
            if let Some(sp) = &item.subpath {
                meta_parts.push(sp.clone());
            }
            for tag in item.tags.iter().take(2) {
                meta_parts.push(format!("#{tag}"));
            }

            let info_btn = button(
                column![
                    ui_text(&item.name)
                        .size(14)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    badge_row,
                    ui_text(desc_text).size(12).color(tokens.text_secondary),
                    mono_text(meta_parts.join("  ·  "))
                        .size(10)
                        .color(tokens.text_muted),
                ]
                .spacing(5),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .style(nav_button_style(tokens, false))
            .on_press(Message::SelectStoreSkill(item.id.clone()));

            let action_area: Element<'a, Message> = if installed_agents > 0 {
                let update_fg = if has_update {
                    tokens.accent
                } else {
                    tokens.text_primary
                };
                let update_btn = button(
                    row![
                        ui_icon(UiIcon::Upgrade, 12.0, update_fg),
                        text(s.btn_update_now)
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .color(update_fg)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(move |theme, status| {
                    if has_update {
                        status_pill_button_style(tokens.accent, tokens.accent_soft)(theme, status)
                    } else {
                        subtle_button_style(tokens, false)(theme, status)
                    }
                })
                .on_press(Message::OpenStoreSkillUpdateModal(item.clone()));

                let uninstall_btn = button(
                    row![
                        ui_icon(UiIcon::Trash, 12.0, tokens.text_muted),
                        text(s.btn_store_uninstall)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(ghost_danger_button_style(tokens))
                .on_press(Message::OpenStoreSkillUninstallModal(item.clone()));

                if narrow_cards {
                    column![update_btn, uninstall_btn]
                        .spacing(5)
                        .align_x(Alignment::End)
                        .into()
                } else {
                    row![update_btn, uninstall_btn]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into()
                }
            } else {
                button(
                    row![
                        ui_icon(UiIcon::Download, 12.0, tokens.text_secondary),
                        text(s.btn_store_install)
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenStoreSkillInstallModal(item.clone()))
                .into()
            };

            let card = container(
                row![info_btn, action_area]
                    .spacing(10)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([11, 15])
            .style(surface_card_style(tokens, selected));

            list = list.push(card);
        }

        if total_items > visible_limit {
            let remaining = total_items - visible_limit;
            list = list.push(
                container(
                    button(
                        text(format!("{}（剩余 {remaining} 条）", s.btn_show_more))
                            .size(12)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([8, 22])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::SkillStoreShowMore),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([8, 0]),
            );
        }

        scrollable(list)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fill)
            .into()
    };

    page.push(body).into()
}

/// 右侧抽屉：Skills 商店条目在线预览
pub fn view_skill_store_drawer<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Option<Element<'a, Message>> {
    let id = app.selected_store_skill_id.as_ref()?;
    let item = app.skill_store_items.iter().find(|it| &it.id == id)?;
    let matched_installed = app.matching_installed_skills(item);
    let installed_agents: Vec<String> = distinct_skill_agent_ids(&matched_installed);
    let is_installed = !installed_agents.is_empty();
    let has_update = app.has_store_skill_update(&matched_installed);
    let uninstalled_more = app.count_uninstalled_skill_agents(&matched_installed);

    let mut header = row![
        text(s.nav_skill_store)
            .size(15)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary)
            .wrapping(text::Wrapping::None),
        Space::with_width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let Some(url) = &item.homepage_url {
        header = header.push(
            button(
                row![
                    ui_icon(UiIcon::External, 12.0, tokens.text_secondary),
                    text(s.btn_open_repo)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([5, 9])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenExternalUrl(url.clone())),
        );
    }

    header = header.push(
        button(ui_icon(UiIcon::X, 13.0, tokens.text_muted))
            .padding([5, 7])
            .style(ghost_action_button_style(tokens))
            .on_press(Message::CloseDetail),
    );

    let mut meta_col = column![
        ui_text(&item.name)
            .size(16)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary),
        mono_text(format!("{}  ·  {}", item.repo, item.dir_name))
            .size(11)
            .color(tokens.text_secondary),
    ]
    .spacing(5);

    if is_installed {
        let mut badge_row = row![
            container(
                row![
                    ui_icon(UiIcon::Check, 10.0, tokens.success),
                    text(format!("{} ({})", s.badge_installed, installed_agents.len()))
                        .size(10)
                        .color(tokens.success)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(3)
                .align_y(Alignment::Center),
            )
            .padding([2, 7])
            .style(pill_badge_style(tokens.success_soft, tokens.success)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for aid in installed_agents.iter().take(6) {
            badge_row = badge_row.push(agent_brand_badge(aid, tokens, 16.0, false));
        }
        if has_update {
            badge_row = badge_row.push(
                container(
                    text(format!("↑ {}", s.badge_update_avail))
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
            );
        }
        meta_col = meta_col.push(badge_row);
    }

    let action_bar: Element<'a, Message> = if is_installed {
        let mut bar = row![
            button(
                row![
                    ui_icon(UiIcon::Upgrade, 12.0, tokens.primary_fg),
                    text(s.btn_update_now)
                        .size(11)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenStoreSkillUpdateModal(item.clone())),
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        if uninstalled_more > 0 {
            bar = bar.push(
                button(
                    row![
                        ui_icon(UiIcon::Plus, 11.0, tokens.text_secondary),
                        text(s.btn_store_install_more)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenStoreSkillInstallModal(item.clone())),
            );
        }

        bar = bar.push(Space::with_width(Length::Fill)).push(
            button(
                row![
                    ui_icon(UiIcon::Trash, 12.0, tokens.danger),
                    text(s.btn_store_uninstall)
                        .size(11)
                        .color(tokens.danger)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(ghost_danger_button_style(tokens))
            .on_press(Message::OpenStoreSkillUninstallModal(item.clone())),
        );
        bar.into()
    } else {
        row![
            button(
                row![
                    ui_icon(UiIcon::Download, 12.0, tokens.primary_fg),
                    text(s.btn_store_install)
                        .size(11)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenStoreSkillInstallModal(item.clone())),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
    };

    meta_col = meta_col.push(action_bar);

    let meta_box = container(meta_col)
        .padding(13)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    let preview_area: Element<'a, Message> = if app.store_skill_preview_loading {
        container(text(s.store_preview_loading).size(12).color(tokens.accent))
            .padding(16)
            .into()
    } else if let Some(err) = &app.store_skill_preview_error {
        let mut err_col = column![
            container(ui_text(err).size(12).color(tokens.warning))
                .padding(13)
                .width(Length::Fill)
                .style(badge_style(tokens.warning_soft, tokens.warning)),
            row![
                button(
                    row![
                        ui_icon(UiIcon::Refresh, 12.0, tokens.text_secondary),
                        text(s.btn_retry)
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::RetryStoreSkillPreview(item.id.clone())),
            ]
            .spacing(8),
        ]
        .spacing(10);

        if !item.description.trim().is_empty() {
            err_col = err_col.push(
                container(
                    ui_text(&item.description)
                        .size(12)
                        .color(tokens.text_secondary),
                )
                .padding(12)
                .width(Length::Fill)
                .style(surface_card_style(tokens, false)),
            );
        }
        err_col.into()
    } else if !app.store_skill_preview_md.is_empty() {
        let md_view = markdown::view(
            &app.store_skill_preview_md,
            markdown::Settings::default(),
            markdown::Style::from_palette(tokens.iced_theme().palette()),
        )
        .map(Message::MarkdownLinkClicked);
        scrollable(container(md_view).padding([4, 6]))
            .style(thin_scrollable_style(tokens))
            .height(Length::Fill)
            .into()
    } else {
        container(
            ui_text(if item.description.is_empty() {
                "点击安装拉取完整 Skill 目录。"
            } else {
                &item.description
            })
            .size(12)
            .color(tokens.text_secondary),
        )
        .padding(12)
        .into()
    };

    let body = column![
        header,
        divider(tokens),
        meta_box,
        section_eyebrow(s.detail_preview, tokens),
        preview_area,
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

/// 独立一级页面：MCP 商店
pub fn view_mcp_store<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Element<'a, Message> {
    let mcp_actions = row![
        button(
            row![
                ui_icon(UiIcon::Link, 13.0, tokens.text_secondary),
                text(s.btn_manage_sources)
                    .size(12)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 12])
        .style(subtle_button_style(tokens, false))
        .on_press(Message::OpenSettingsSources(StoreKind::Mcp)),
        button(ui_icon(UiIcon::Refresh, 14.0, tokens.text_secondary))
            .padding([7, 9])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::McpStoreSearch(true)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mcp_title_col = column![
        row![
            ui_icon(UiIcon::Package, 20.0, tokens.text_primary),
            text(s.nav_mcp_store)
                .size(20)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary)
                .wrapping(text::Wrapping::None),
            Space::with_width(Length::Fixed(6.0)),
            kpi_chip(
                app.mcp_store_items.len().to_string(),
                "MCP",
                tokens.text_primary,
                tokens,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(s.mcp_store_subtitle)
            .size(12)
            .color(tokens.text_muted),
    ]
    .spacing(5)
    .width(Length::Fill);

    let mcp_header_inner: Element<'a, Message> = if app.main_content_width() < 760.0 {
        column![mcp_title_col, mcp_actions].spacing(10).into()
    } else {
        row![mcp_title_col, mcp_actions]
            .spacing(12)
            .align_y(Alignment::Center)
            .into()
    };

    let header = container(mcp_header_inner)
        .padding([16, 20])
        .width(Length::Fill)
        .style(hero_panel_style(tokens));

    let search_bar = row![
        text_input(s.store_search_mcp_ph, &app.mcp_store_query)
            .on_input(Message::McpStoreQueryChanged)
            .on_submit(Message::McpStoreSearch(false))
            .style(modern_input_style(tokens))
            .padding([9, 12])
            .size(13)
            .width(Length::Fill),
        button(
            text(if app.mcp_store_loading {
                s.store_loading
            } else {
                s.btn_search
            })
            .size(12)
            .font(FONT_UI_BOLD),
        )
        .padding([9, 18])
        .style(primary_button_style(tokens))
        .on_press(Message::McpStoreSearch(false)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut filter_row = row![
        button(text(s.source_all).size(11))
            .padding([5, 11])
            .style(segmented_button_style(
                tokens,
                app.mcp_store_source_filter.is_none()
            ))
            .on_press(Message::McpStoreFilterSource(None)),
        button(text(s.source_curated).size(11))
            .padding([5, 11])
            .style(segmented_button_style(
                tokens,
                app.mcp_store_source_filter.as_deref() == Some("curated")
            ))
            .on_press(Message::McpStoreFilterSource(Some("curated".into()))),
        button(text(s.source_official_mcp).size(11))
            .padding([5, 11])
            .style(segmented_button_style(
                tokens,
                app.mcp_store_source_filter.as_deref() == Some("official")
            ))
            .on_press(Message::McpStoreFilterSource(Some("official".into()))),
    ]
    .spacing(4);

    for src in app.settings.custom_mcp_sources.iter().filter(|x| x.enabled) {
        let fid = format!("custom:{}", src.id);
        let active = app.mcp_store_source_filter.as_deref() == Some(fid.as_str());
        filter_row = filter_row.push(
            button(ui_text(&src.name).size(11))
                .padding([5, 11])
                .style(segmented_button_style(tokens, active))
                .on_press(Message::McpStoreFilterSource(Some(fid))),
        );
    }

    let filter_bar = container(filter_row)
        .padding(3)
        .style(recessed_track_style(tokens));

    let mut page = column![header, search_bar, filter_bar]
        .spacing(10)
        .height(Length::Fill);

    if !app.mcp_store_warnings.is_empty() {
        page = page.push(
            container(
                ui_text(app.mcp_store_warnings.join(" · "))
                    .size(11)
                    .color(tokens.warning),
            )
            .padding([7, 12])
            .width(Length::Fill)
            .style(badge_style(tokens.warning_soft, tokens.warning)),
        );
    }

    let body: Element<'a, Message> = if app.mcp_store_loading && app.mcp_store_items.is_empty() {
        container(text(s.store_loading).size(13).color(tokens.text_muted))
            .padding(40)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .style(surface_card_style(tokens, false))
            .into()
    } else if app.mcp_store_items.is_empty() {
        container(
            column![
                empty_hub_illustration(200.0, tokens),
                text(s.store_empty).size(13).color(tokens.text_secondary),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .padding(36)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .style(surface_card_style(tokens, false))
        .into()
    } else {
        let mut list = column![].spacing(8);
        let narrow_cards = app.main_content_width() < 620.0;
        for item in &app.mcp_store_items {
            let selected = app.selected_store_mcp_id.as_deref() == Some(item.id.as_str());
            let matched_installed = app.matching_installed_mcps(item);
            let installed_agents = distinct_mcp_agent_count(&matched_installed);
            let has_update = app.has_store_mcp_update(&matched_installed);

            // 徽章独立成行 + 禁止断字，防止在窄屏或打开详情抽屉时被挤成竖条
            let mut badge_row = row![].spacing(6).align_y(Alignment::Center);
            if installed_agents > 0 {
                badge_row = badge_row.push(
                    container(
                        row![
                            ui_icon(UiIcon::Check, 10.0, tokens.success),
                            text(format!("{} ({installed_agents})", s.badge_installed))
                                .size(10)
                                .color(tokens.success)
                                .wrapping(text::Wrapping::None),
                        ]
                        .spacing(3)
                        .align_y(Alignment::Center),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.success_soft, tokens.success)),
                );
            }
            if has_update {
                badge_row = badge_row.push(
                    container(
                        text(format!("↑ {}", s.badge_update_avail))
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }
            if !item.version.is_empty() {
                let short_ver = truncate_single_line(item.version.trim_start_matches('v'), 14);
                badge_row = badge_row.push(
                    container(
                        mono_text(format!("v{short_ver}"))
                            .size(10)
                            .color(tokens.text_secondary)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                );
            }
            badge_row = badge_row.push(
                container(
                    ui_text(truncate_single_line(&item.source_label, 18))
                        .size(10)
                        .color(tokens.text_secondary)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
            );
            if let Some(dl) = item.downloads {
                badge_row = badge_row.push(
                    container(
                        mono_text(format!("{}{}", format_installs(dl), s.store_downloads_monthly))
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }
            for opt in item.install_options.iter().take(2) {
                badge_row = badge_row.push(
                    container(
                        mono_text(compact_runtime_label(opt.runtime))
                            .size(10)
                            .color(tokens.accent)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                );
            }

            let desc = if item.description.trim().is_empty() {
                "—".to_string()
            } else {
                truncate_single_line(&item.description, 128)
            };

            let info_btn = button(
                column![
                    ui_text(&item.title)
                        .size(14)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    badge_row,
                    ui_text(desc).size(12).color(tokens.text_secondary),
                    mono_text(&item.id).size(10).color(tokens.text_muted),
                ]
                .spacing(5),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .style(nav_button_style(tokens, false))
            .on_press(Message::SelectStoreMcp(item.id.clone()));

            let action_area: Element<'a, Message> = if installed_agents > 0 {
                let update_fg = if has_update {
                    tokens.accent
                } else {
                    tokens.text_primary
                };
                let update_btn = button(
                    row![
                        ui_icon(UiIcon::Upgrade, 12.0, update_fg),
                        text(s.btn_update_now)
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .color(update_fg)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(move |theme, status| {
                    if has_update {
                        status_pill_button_style(tokens.accent, tokens.accent_soft)(theme, status)
                    } else {
                        subtle_button_style(tokens, false)(theme, status)
                    }
                })
                .on_press(Message::OpenStoreMcpUpdate(item.clone()));

                let uninstall_btn = button(
                    row![
                        ui_icon(UiIcon::Trash, 12.0, tokens.text_muted),
                        text(s.btn_store_uninstall)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(ghost_danger_button_style(tokens))
                .on_press(Message::OpenStoreMcpUninstallModal(item.clone()));

                if narrow_cards {
                    column![update_btn, uninstall_btn]
                        .spacing(5)
                        .align_x(Alignment::End)
                        .into()
                } else {
                    row![update_btn, uninstall_btn]
                        .spacing(6)
                        .align_y(Alignment::Center)
                        .into()
                }
            } else {
                button(
                    row![
                        ui_icon(UiIcon::Download, 12.0, tokens.text_secondary),
                        text(s.btn_store_install)
                            .size(11)
                            .font(FONT_UI_BOLD)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([7, 13])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenStoreMcpInstallModal(item.clone()))
                .into()
            };

            list = list.push(
                container(
                    row![info_btn, action_area]
                        .spacing(10)
                        .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([11, 15])
                .style(surface_card_style(tokens, selected)),
            );
        }

        if app.mcp_store_next_cursor.is_some() {
            list = list.push(
                container(
                    button(
                        text(if app.mcp_store_loading {
                            s.store_loading
                        } else {
                            s.btn_load_more
                        })
                        .size(12),
                    )
                    .padding([8, 22])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::McpStoreLoadMore),
                )
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([8, 0]),
            );
        }

        scrollable(list)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fill)
            .into()
    };

    page.push(body).into()
}

/// 右侧抽屉：MCP 商店条目详情预览
pub fn view_mcp_store_drawer<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
) -> Option<Element<'a, Message>> {
    let id = app.selected_store_mcp_id.as_ref()?;
    let item = app.mcp_store_items.iter().find(|it| &it.id == id)?;
    let matched_installed = app.matching_installed_mcps(item);
    let installed_agents = distinct_mcp_agent_ids(&matched_installed);
    let is_installed = !installed_agents.is_empty();
    let has_update = app.has_store_mcp_update(&matched_installed);
    let uninstalled_more = app.count_uninstalled_mcp_agents(&matched_installed);

    let mut header = row![
        text(s.nav_mcp_store)
            .size(15)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary)
            .wrapping(text::Wrapping::None),
        Space::with_width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if let Some(url) = item.repository_url.as_ref().or(item.website_url.as_ref()) {
        header = header.push(
            button(
                row![
                    ui_icon(UiIcon::External, 12.0, tokens.text_secondary),
                    text(s.btn_open_repo)
                        .size(11)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([5, 9])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenExternalUrl(url.clone())),
        );
    }

    header = header.push(
        button(ui_icon(UiIcon::X, 13.0, tokens.text_muted))
            .padding([5, 7])
            .style(ghost_action_button_style(tokens))
            .on_press(Message::CloseDetail),
    );

    let mut meta_sub = format!("{}  ·  v{}", item.id, item.version.trim_start_matches('v'));
    if let Some(dl) = item.downloads {
        meta_sub.push_str(&format!(
            "  ·  {}{}",
            format_installs(dl),
            s.store_downloads_monthly
        ));
    }

    let mut meta_col = column![
        ui_text(&item.title)
            .size(16)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary),
        mono_text(meta_sub)
            .size(11)
            .color(tokens.text_muted),
    ]
    .spacing(6);

    if !item.description.trim().is_empty() {
        meta_col = meta_col.push(
            ui_text(&item.description)
                .size(12)
                .color(tokens.text_secondary),
        );
    }

    if is_installed {
        let mut badge_row = row![
            container(
                row![
                    ui_icon(UiIcon::Check, 10.0, tokens.success),
                    text(format!("{} ({})", s.badge_installed, installed_agents.len()))
                        .size(10)
                        .color(tokens.success)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(3)
                .align_y(Alignment::Center),
            )
            .padding([2, 7])
            .style(pill_badge_style(tokens.success_soft, tokens.success)),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for aid in installed_agents.iter().take(6) {
            badge_row = badge_row.push(agent_brand_badge(aid, tokens, 16.0, false));
        }
        if has_update {
            badge_row = badge_row.push(
                container(
                    text(format!("↑ {}", s.badge_update_avail))
                        .size(10)
                        .color(tokens.accent)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
            );
        }
        meta_col = meta_col.push(badge_row);
    }

    let action_bar: Element<'a, Message> = if is_installed {
        let mut bar = row![
            button(
                row![
                    ui_icon(UiIcon::Upgrade, 12.0, tokens.primary_fg),
                    text(s.btn_update_now)
                        .size(11)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenStoreMcpUpdate(item.clone())),
        ]
        .spacing(7)
        .align_y(Alignment::Center);

        if uninstalled_more > 0 {
            bar = bar.push(
                button(
                    row![
                        ui_icon(UiIcon::Plus, 11.0, tokens.text_secondary),
                        text(s.btn_store_install_more)
                            .size(11)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenStoreMcpInstallModal(item.clone())),
            );
        }

        bar = bar.push(Space::with_width(Length::Fill)).push(
            button(
                row![
                    ui_icon(UiIcon::Trash, 12.0, tokens.danger),
                    text(s.btn_store_uninstall)
                        .size(11)
                        .color(tokens.danger)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(ghost_danger_button_style(tokens))
            .on_press(Message::OpenStoreMcpUninstallModal(item.clone())),
        );
        bar.into()
    } else {
        row![
            button(
                row![
                    ui_icon(UiIcon::Download, 12.0, tokens.primary_fg),
                    text(s.btn_store_install)
                        .size(11)
                        .font(FONT_UI_BOLD)
                        .wrapping(text::Wrapping::None),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(primary_button_style(tokens))
            .on_press(Message::OpenStoreMcpInstallModal(item.clone())),
        ]
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
    };

    meta_col = meta_col.push(action_bar);

    let meta_box = container(meta_col)
        .padding(13)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

    let mut options_col = column![section_eyebrow(s.field_mcp_runtime_mode, tokens)].spacing(8);
    if item.install_options.is_empty() {
        options_col = options_col.push(
            container(
                ui_text("该条目未声明可直接运行的包或远端端点，请打开源码仓库查看配置方式。")
                    .size(12)
                    .color(tokens.text_secondary),
            )
            .padding(12)
            .width(Length::Fill)
            .style(surface_card_style(tokens, false)),
        );
    }
    for opt in &item.install_options {
        let mut opt_card = column![
            row![
                ui_text(&opt.label)
                    .size(13)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                Space::with_width(Length::Fill),
                container(
                    mono_text(opt.base_transport.kind_label())
                        .size(10)
                        .color(tokens.text_secondary)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            mono_text(opt.base_transport.summary())
                .size(11)
                .color(tokens.text_secondary),
        ]
        .spacing(5);

        if let Some(bin) = &opt.required_binary {
            let ok = detect_binary_available(bin);
            let (fg, bg, msg) = if ok {
                (tokens.success, tokens.success_soft, format!("✓ {} ({bin})", s.runtime_ok_hint))
            } else {
                (tokens.warning, tokens.warning_soft, format!("! {} ({bin})", s.runtime_missing_hint))
            };
            opt_card = opt_card.push(
                container(ui_text(msg).size(10).color(fg))
                    .padding([3, 8])
                    .style(badge_style(bg, fg)),
            );
        }

        if !opt.arguments.is_empty() {
            let names: Vec<String> = opt
                .arguments
                .iter()
                .map(|a| if a.required { format!("{}*", a.name) } else { a.name.clone() })
                .collect();
            opt_card = opt_card.push(
                mono_text(format!("Args: {}", names.join(", ")))
                    .size(10)
                    .color(tokens.text_muted),
            );
        }
        if !opt.env_vars.is_empty() {
            let names: Vec<String> = opt
                .env_vars
                .iter()
                .map(|e| if e.required { format!("{}*", e.name) } else { e.name.clone() })
                .collect();
            opt_card = opt_card.push(
                mono_text(format!("ENV: {}", names.join(", ")))
                    .size(10)
                    .color(tokens.text_muted),
            );
        }
        if !opt.headers.is_empty() {
            let names: Vec<String> = opt
                .headers
                .iter()
                .map(|h| if h.required { format!("{}*", h.name) } else { h.name.clone() })
                .collect();
            opt_card = opt_card.push(
                mono_text(format!("Headers: {}", names.join(", ")))
                    .size(10)
                    .color(tokens.text_muted),
            );
        }

        options_col = options_col.push(
            container(opt_card)
                .padding(11)
                .width(Length::Fill)
                .style(surface_card_style(tokens, false)),
        );
    }

    let body = column![
        header,
        divider(tokens),
        meta_box,
        scrollable(options_col)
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

/// 商店 Skill 下载与多 Agent 批量安装弹窗
pub fn view_store_skill_install_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a StoreSkillInstallModalState,
) -> Element<'a, Message> {
    let scope_row = build_scope_selector(
        app,
        tokens,
        s,
        &modal.target_scope,
        Message::StoreSkillInstallScopeChanged,
    );

    let eligible_agents: Vec<AgentProfile> = app
        .engine
        .discover_detected_agents(&modal.target_scope, &app.settings)
        .into_iter()
        .filter(|a| a.supports_skills())
        .collect();

    let agents_grid = build_agent_grid(
        &eligible_agents,
        &modal.target_agent_ids,
        tokens,
        Message::StoreSkillInstallToggleAgent,
    );

    let mut card = column![
        row![
            ui_icon(UiIcon::Store, 20.0, tokens.text_primary),
            column![
                text(s.modal_store_skill_install_title)
                    .size(18)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                mono_text(format!("{}  ·  {}", modal.item.repo, modal.item.dir_name))
                    .size(11)
                    .color(tokens.text_muted),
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
    ]
    .spacing(11)
    .width(Length::Fill);

    if modal.fetching {
        card = card.push(
            container(text(s.fetching_git).size(12).color(tokens.accent))
                .padding([10, 12])
                .width(Length::Fill)
                .style(badge_style(tokens.accent_soft, tokens.accent)),
        );
    } else if let Some(bundle) = &modal.staged_bundle {
        if bundle.candidates.len() > 1 {
            let mut c_list = column![].spacing(5);
            for (idx, cand) in bundle.candidates.iter().enumerate() {
                let checked = modal.selected_candidate_indices.contains(&idx);
                c_list = c_list.push(
                    button(
                        row![
                            checkbox_indicator(
                                tokens,
                                checked,
                                ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                            ),
                            ui_text(&cand.display_name)
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .color(tokens.text_primary),
                            mono_text(&cand.dir_name)
                                .size(10)
                                .color(tokens.text_muted),
                            Space::with_width(Length::Fill),
                            mono_text(format!("{} files", cand.file_count))
                                .size(10)
                                .color(tokens.text_muted),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(selectable_row_style(tokens, checked))
                    .on_press(Message::StoreSkillInstallToggleCandidate(idx)),
                );
            }
            card = card
                .push(row![
                    section_eyebrow(s.select_candidates, tokens),
                    Space::with_width(Length::Fill),
                    button(text(s.btn_select_all).size(11))
                        .padding([3, 8])
                        .style(ghost_action_button_style(tokens))
                        .on_press(Message::StoreSkillInstallSelectAllCandidates),
                    button(text(s.btn_deselect_all).size(11))
                        .padding([3, 8])
                        .style(ghost_action_button_style(tokens))
                        .on_press(Message::StoreSkillInstallClearCandidates),
                ])
                .push(
                    container(
                        scrollable(c_list)
                            .style(thin_scrollable_style(tokens))
                            .height(Length::Fixed(160.0)),
                    )
                    .padding(8)
                    .width(Length::Fill)
                    .style(list_well_style(tokens)),
                );
        }
    }

    card = card
        .push(section_eyebrow(s.modal_copy_target_scope, tokens))
        .push(scope_row)
        .push(row![
            section_eyebrow(s.select_target_agents, tokens),
            Space::with_width(Length::Fill),
            button(text(s.btn_select_all).size(11))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreSkillInstallSelectAllAgents),
            button(text(s.btn_deselect_all).size(11))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreSkillInstallClearAgents),
        ])
        .push(
            container(agents_grid)
                .padding(10)
                .width(Length::Fill)
                .style(list_well_style(tokens)),
        );

    if let Some(err) = &modal.error {
        card = card.push(
            container(ui_text(err).size(12).color(tokens.danger))
                .padding([8, 12])
                .width(Length::Fill)
                .style(badge_style(tokens.danger_soft, tokens.danger)),
        );
    }

    let can_install = !modal.fetching
        && !modal.target_agent_ids.is_empty()
        && modal
            .staged_bundle
            .as_ref()
            .is_some_and(|_| !modal.selected_candidate_indices.is_empty());

    let mut install_btn = button(
        text(format!(
            "{} ({})",
            s.btn_install_now,
            modal.target_agent_ids.len()
        ))
        .size(13)
        .font(FONT_UI_BOLD),
    )
    .padding([9, 18])
    .style(primary_button_style(tokens));

    if can_install {
        install_btn = install_btn.on_press(Message::ExecuteStoreSkillInstall);
    }

    card = card.push(
        row![
            Space::with_width(Length::Fill),
            button(text(s.btn_cancel).size(13))
                .padding([9, 16])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseModal),
            install_btn,
        ]
        .spacing(10),
    );

    center_modal(app, tokens, card.into())
}

/// 商店 MCP 交互式安装引导弹窗（运行方式选择 + 参数/环境变量/Headers 表单 + 本机依赖检测 + 多 Agent 批量写入）
pub fn view_store_mcp_install_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a StoreMcpInstallModalState,
) -> Element<'a, Message> {
    let selected_opt = modal
        .item
        .install_options
        .get(modal.selected_option_idx)
        .or_else(|| modal.item.install_options.first());

    let mut card = column![
        row![
            ui_icon(UiIcon::Package, 20.0, tokens.text_primary),
            column![
                text(s.modal_store_mcp_install_title)
                    .size(18)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                mono_text(format!("{}  ·  v{}", modal.item.title, modal.item.version))
                    .size(11)
                    .color(tokens.text_muted),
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
    ]
    .spacing(10)
    .width(Length::Fill);

    let mut form_body = column![
        section_eyebrow(s.mcp_field_name, tokens),
        text_input("server-name", &modal.server_name)
            .on_input(Message::StoreMcpNameChanged)
            .style(modern_input_style(tokens))
            .font(FONT_MONO)
            .padding([8, 12]),
    ]
    .spacing(9);

    if modal.item.install_options.len() > 1 {
        let mut opt_row = row![].spacing(4);
        for (idx, opt) in modal.item.install_options.iter().enumerate() {
            opt_row = opt_row.push(
                button(ui_text(&opt.label).size(11))
                    .padding([5, 12])
                    .style(segmented_button_style(tokens, idx == modal.selected_option_idx))
                    .on_press(Message::StoreMcpOptionSelected(idx)),
            );
        }
        form_body = form_body
            .push(section_eyebrow(s.field_mcp_runtime_mode, tokens))
            .push(
                container(opt_row)
                    .padding(3)
                    .style(recessed_track_style(tokens)),
            );
    }

    if let Some(opt) = selected_opt {
        let preview_summary = opt.base_transport.summary();
        form_body = form_body.push(
            container(
                column![
                    mono_text(preview_summary)
                        .size(11)
                        .color(tokens.text_secondary),
                ]
                .spacing(4),
            )
            .padding([8, 12])
            .width(Length::Fill)
            .style(list_well_style(tokens)),
        );

        if let Some(bin) = &opt.required_binary {
            let ok = modal
                .runtime_available
                .unwrap_or_else(|| detect_binary_available(bin));
            let (fg, bg, hint) = if ok {
                (
                    tokens.success,
                    tokens.success_soft,
                    format!("✓ {} ({bin})", s.runtime_ok_hint),
                )
            } else {
                (
                    tokens.warning,
                    tokens.warning_soft,
                    format!("! {} ({bin})", s.runtime_missing_hint),
                )
            };
            form_body = form_body.push(
                container(ui_text(hint).size(11).color(fg))
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(badge_style(bg, fg)),
            );
        }

        if !opt.arguments.is_empty() {
            form_body = form_body.push(section_eyebrow(s.field_mcp_required_args, tokens));
            for spec in &opt.arguments {
                let val = modal
                    .arg_values
                    .get(&spec.name)
                    .map(String::as_str)
                    .unwrap_or("");
                let label = if spec.required {
                    format!("{} *", spec.name)
                } else {
                    spec.name.clone()
                };
                let name_clone = spec.name.clone();
                let mut field = column![
                    mono_text(label).size(11).color(tokens.text_primary),
                    text_input(
                        spec.default_value
                            .as_deref()
                            .unwrap_or(&spec.description),
                        val
                    )
                    .secure(spec.secret && modal.mask_secrets)
                    .on_input(move |v| Message::StoreMcpArgChanged(name_clone.clone(), v))
                    .style(modern_input_style(tokens))
                    .font(FONT_MONO)
                    .padding([7, 11]),
                ]
                .spacing(3);
                if !spec.description.is_empty() {
                    field = field.push(ui_text(&spec.description).size(10).color(tokens.text_muted));
                }
                form_body = form_body.push(field);
            }
        }

        if !opt.env_vars.is_empty() {
            form_body = form_body.push(
                row![
                    section_eyebrow(s.field_mcp_required_env, tokens),
                    Space::with_width(Length::Fill),
                    button(
                        text(if modal.mask_secrets {
                            s.secrets_masked
                        } else {
                            s.secrets_visible
                        })
                        .size(10)
                    )
                    .padding([3, 8])
                    .style(subtle_button_style(tokens, modal.mask_secrets))
                    .on_press(Message::StoreMcpToggleMask),
                ]
                .align_y(Alignment::Center),
            );
            for spec in &opt.env_vars {
                let val = modal
                    .env_values
                    .get(&spec.name)
                    .map(String::as_str)
                    .unwrap_or("");
                let label = if spec.required {
                    format!("{} *", spec.name)
                } else {
                    spec.name.clone()
                };
                let name_clone = spec.name.clone();
                let mut field = column![
                    mono_text(label).size(11).color(tokens.text_primary),
                    text_input(
                        spec.default_value.as_deref().unwrap_or(""),
                        val
                    )
                    .secure(spec.secret && modal.mask_secrets)
                    .on_input(move |v| Message::StoreMcpEnvChanged(name_clone.clone(), v))
                    .style(modern_input_style(tokens))
                    .font(FONT_MONO)
                    .padding([7, 11]),
                ]
                .spacing(3);
                if !spec.description.is_empty() {
                    field = field.push(ui_text(&spec.description).size(10).color(tokens.text_muted));
                }
                form_body = form_body.push(field);
            }
        }

        if !opt.headers.is_empty() {
            form_body = form_body.push(
                row![
                    section_eyebrow(s.field_mcp_required_headers, tokens),
                    Space::with_width(Length::Fill),
                    button(
                        text(if modal.mask_secrets {
                            s.secrets_masked
                        } else {
                            s.secrets_visible
                        })
                        .size(10)
                    )
                    .padding([3, 8])
                    .style(subtle_button_style(tokens, modal.mask_secrets))
                    .on_press(Message::StoreMcpToggleMask),
                ]
                .align_y(Alignment::Center),
            );
            for spec in &opt.headers {
                let val = modal
                    .header_values
                    .get(&spec.name)
                    .map(String::as_str)
                    .unwrap_or("");
                let label = if spec.required {
                    format!("{} *", spec.name)
                } else {
                    spec.name.clone()
                };
                let name_clone = spec.name.clone();
                let mut field = column![
                    mono_text(label).size(11).color(tokens.text_primary),
                    text_input(spec.default_value.as_deref().unwrap_or(""), val)
                        .secure(spec.secret && modal.mask_secrets)
                        .on_input(move |v| Message::StoreMcpHeaderChanged(name_clone.clone(), v))
                        .style(modern_input_style(tokens))
                        .font(FONT_MONO)
                        .padding([7, 11]),
                ]
                .spacing(3);
                if !spec.description.is_empty() {
                    field = field.push(ui_text(&spec.description).size(10).color(tokens.text_muted));
                }
                form_body = form_body.push(field);
            }
        }
    }

    let scope_row = build_scope_selector(
        app,
        tokens,
        s,
        &modal.target_scope,
        Message::StoreMcpScopeChanged,
    );
    let eligible_agents: Vec<AgentProfile> = app
        .engine
        .discover_detected_agents(&modal.target_scope, &app.settings)
        .into_iter()
        .filter(|a| a.supports_mcp())
        .collect();
    let agents_grid = build_agent_grid(
        &eligible_agents,
        &modal.target_agent_ids,
        tokens,
        Message::StoreMcpToggleAgent,
    );

    form_body = form_body
        .push(section_eyebrow(s.modal_copy_target_scope, tokens))
        .push(scope_row)
        .push(row![
            section_eyebrow(s.select_target_agents, tokens),
            Space::with_width(Length::Fill),
            button(text(s.btn_select_all).size(11))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreMcpSelectAllAgents),
            button(text(s.btn_deselect_all).size(11))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreMcpClearAgents),
        ])
        .push(
            container(agents_grid)
                .padding(10)
                .width(Length::Fill)
                .style(list_well_style(tokens)),
        );

    card = card.push(
        scrollable(form_body)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fixed(430.0)),
    );

    if let Some(err) = &modal.error {
        card = card.push(
            container(ui_text(err).size(12).color(tokens.danger))
                .padding([8, 12])
                .width(Length::Fill)
                .style(badge_style(tokens.danger_soft, tokens.danger)),
        );
    }

    let can_submit = !modal.server_name.trim().is_empty() && !modal.target_agent_ids.is_empty();
    let mut submit_btn = button(
        text(format!(
            "{} ({})",
            s.btn_install_now,
            modal.target_agent_ids.len()
        ))
        .size(13)
        .font(FONT_UI_BOLD),
    )
    .padding([9, 18])
    .style(primary_button_style(tokens));
    if can_submit {
        submit_btn = submit_btn.on_press(Message::ExecuteStoreMcpInstall);
    }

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

    center_modal(app, tokens, card.into())
}

/// 商店内更新已安装 Skill 确认弹窗（支持多 Agent 勾选与本地修改保护）
pub fn view_store_skill_update_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a StoreSkillUpdateModalState,
) -> Element<'a, Message> {
    let selected_count = modal.choices.iter().filter(|c| c.selected).count();
    let any_selected_modified = modal
        .choices
        .iter()
        .any(|c| c.selected && c.locally_modified);

    let mut info = column![
        ui_text(&modal.item.name)
            .size(14)
            .font(FONT_UI_BOLD)
            .color(tokens.text_primary),
        mono_text(match &modal.item.subpath {
            Some(sp) => format!("{}  ·  {sp}", modal.item.repo),
            None => format!("{}  ·  {}", modal.item.repo, modal.item.dir_name),
        })
        .size(11)
        .color(tokens.text_secondary),
    ]
    .spacing(4);

    if let Some(msg) = &modal.latest_message {
        info = info.push(
            ui_text(format!("最新提交：{msg}"))
                .size(11)
                .color(tokens.text_muted),
        );
    }

    let mut list_col = column![].spacing(6);
    for (idx, choice) in modal.choices.iter().enumerate() {
        let mut r = row![
            checkbox_indicator(
                tokens,
                choice.selected,
                ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
            ),
            agent_brand_badge(&choice.agent_id, tokens, 18.0, false),
            ui_text(&choice.agent_name)
                .size(12)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            mono_text(&choice.skill.dir_name)
                .size(10)
                .color(tokens.text_muted),
            Space::with_width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if choice.locally_modified {
            r = r.push(
                container(
                    text(s.badge_local_modified)
                        .size(10)
                        .color(tokens.warning)
                        .wrapping(text::Wrapping::None),
                )
                .padding([2, 7])
                .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
            );
        }

        list_col = list_col.push(
            button(r)
                .width(Length::Fill)
                .padding([8, 11])
                .style(selectable_row_style(tokens, choice.selected))
                .on_press(Message::StoreSkillUpdateToggleAgent(idx)),
        );
    }

    let mut card = column![
        row![
            ui_icon(UiIcon::Upgrade, 19.0, tokens.accent),
            text(s.modal_store_skill_update_title)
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
            .padding(12)
            .width(Length::Fill)
            .style(list_well_style(tokens)),
        container(
            ui_text(if any_selected_modified {
                "检测到所选副本存在本地修改：继续更新将覆盖当前本地改动，建议先在「设置 → 数据与备份」手动备份。"
            } else {
                "将从商店源拉取最新版本并校验内容指纹；若远端有变动，将同步更新所选副本。"
            })
            .size(11)
            .color(if any_selected_modified {
                tokens.warning
            } else {
                tokens.success
            }),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(badge_style(
            if any_selected_modified {
                tokens.warning_soft
            } else {
                tokens.success_soft
            },
            if any_selected_modified {
                tokens.warning
            } else {
                tokens.success
            },
        )),
        row![
            section_eyebrow(s.select_target_agents, tokens),
            Space::with_width(Length::Fill),
            button(text(s.btn_select_all).size(11).wrapping(text::Wrapping::None))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreSkillUpdateSelectAll),
            button(text(s.btn_deselect_all).size(11).wrapping(text::Wrapping::None))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreSkillUpdateClearAll),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        container(
            scrollable(list_col)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed(190.0)),
        )
        .padding(8)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
    ]
    .spacing(11);

    if let Some(err) = &modal.error {
        card = card.push(ui_text(err).size(12).color(tokens.danger));
    }

    let mut confirm_btn = button(
        text(if modal.running {
            s.btn_updating.to_string()
        } else {
            format!("{} ({selected_count})", s.btn_update_now)
        })
        .size(13)
        .font(FONT_UI_BOLD)
        .wrapping(text::Wrapping::None),
    )
    .padding([9, 18])
    .style(primary_button_style(tokens));
    if !modal.running && selected_count > 0 {
        confirm_btn = confirm_btn.on_press(Message::ExecuteStoreSkillUpdate);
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

/// 商店内卸载已安装 Skill / MCP 确认弹窗（支持多 Agent 勾选卸载）
pub fn view_store_uninstall_modal<'a>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    modal: &'a StoreUninstallModalState,
) -> Element<'a, Message> {
    let selected_count = modal.selected_indices.len();
    let (subtitle, is_skill, all_selected_symlinks) = match &modal.target {
        StoreUninstallTarget::Skill {
            item_name,
            dir_name,
            entries,
        } => {
            let all_sym = selected_count > 0
                && modal.selected_indices.iter().all(|&i| {
                    entries
                        .get(i)
                        .is_some_and(|(_, _, sk)| sk.origin.is_link_like())
                });
            (format!("Skill: {item_name} ({dir_name})"), true, all_sym)
        }
        StoreUninstallTarget::Mcp { item_title, .. } => {
            (format!("MCP: {item_title}"), false, false)
        }
    };

    let mut list_col = column![].spacing(6);
    match &modal.target {
        StoreUninstallTarget::Skill { entries, .. } => {
            for (idx, (aid, aname, sk)) in entries.iter().enumerate() {
                let checked = modal.selected_indices.contains(&idx);
                let mut r = row![
                    checkbox_indicator(
                        tokens,
                        checked,
                        ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                    ),
                    agent_brand_badge(aid, tokens, 18.0, false),
                    ui_text(aname)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    mono_text(&sk.dir_name)
                        .size(10)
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
                        .padding([2, 7])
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
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                    );
                }
                list_col = list_col.push(
                    button(r)
                        .width(Length::Fill)
                        .padding([8, 11])
                        .style(selectable_row_style(tokens, checked))
                        .on_press(Message::StoreUninstallToggle(idx)),
                );
            }
        }
        StoreUninstallTarget::Mcp { entries, .. } => {
            for (idx, (aid, aname, srv)) in entries.iter().enumerate() {
                let checked = modal.selected_indices.contains(&idx);
                let r = row![
                    checkbox_indicator(
                        tokens,
                        checked,
                        ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                    ),
                    agent_brand_badge(aid, tokens, 18.0, false),
                    ui_text(aname)
                        .size(12)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    mono_text(&srv.name)
                        .size(10)
                        .color(tokens.text_muted),
                    Space::with_width(Length::Fill),
                    container(
                        mono_text(srv.transport.kind_label())
                            .size(10)
                            .color(tokens.text_secondary)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                list_col = list_col.push(
                    button(r)
                        .width(Length::Fill)
                        .padding([8, 11])
                        .style(selectable_row_style(tokens, checked))
                        .on_press(Message::StoreUninstallToggle(idx)),
                );
            }
        }
    }

    let hint_text = if is_skill {
        "移入系统回收站可随时还原；软链接条目仅移除链接本身，不会删除原始目标目录。"
    } else {
        "卸载后将从所选 Agent 的 MCP 配置文件中移除该服务；如需保留原配置可先在「设置 → 数据与备份」创建手动备份。"
    };

    let mut actions = row![
        Space::with_width(Length::Fill),
        button(text(s.btn_cancel).size(13).wrapping(text::Wrapping::None))
            .padding([9, 16])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::CloseModal),
    ]
    .spacing(10);

    if is_skill {
        if all_selected_symlinks {
            let mut btn = button(
                text(format!("{} ({selected_count})", s.btn_remove_symlink))
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            )
            .padding([9, 16])
            .style(danger_button_style(tokens));
            if selected_count > 0 {
                btn = btn.on_press(Message::ExecuteStoreUninstall { permanent: false });
            }
            actions = actions.push(btn);
        } else {
            let mut perm_btn = button(
                text(format!("{} ({selected_count})", s.btn_delete_permanent))
                    .size(12)
                    .wrapping(text::Wrapping::None),
            )
            .padding([9, 14])
            .style(danger_button_style(tokens));
            let mut trash_btn = button(
                text(format!("{} ({selected_count})", s.btn_move_trash))
                    .size(12)
                    .font(FONT_UI_BOLD)
                    .wrapping(text::Wrapping::None),
            )
            .padding([9, 16])
            .style(primary_button_style(tokens));
            if selected_count > 0 {
                perm_btn = perm_btn.on_press(Message::ExecuteStoreUninstall { permanent: true });
                trash_btn = trash_btn.on_press(Message::ExecuteStoreUninstall { permanent: false });
            }
            actions = actions.push(perm_btn).push(trash_btn);
        }
    } else {
        let mut confirm_btn = button(
            text(format!("{} ({selected_count})", s.btn_confirm_uninstall))
                .size(13)
                .font(FONT_UI_BOLD)
                .wrapping(text::Wrapping::None),
        )
        .padding([9, 18])
        .style(danger_button_style(tokens));
        if selected_count > 0 {
            confirm_btn = confirm_btn.on_press(Message::ExecuteStoreUninstall { permanent: false });
        }
        actions = actions.push(confirm_btn);
    }

    let card = column![
        row![
            ui_icon(UiIcon::Trash, 19.0, tokens.danger),
            column![
                text(s.modal_store_uninstall_title)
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
        container(ui_text(hint_text).size(11).color(tokens.warning))
            .padding([8, 12])
            .width(Length::Fill)
            .style(badge_style(tokens.warning_soft, tokens.warning)),
        row![
            section_eyebrow(s.modal_store_uninstall_select_agents, tokens),
            Space::with_width(Length::Fill),
            button(text(s.btn_select_all).size(11).wrapping(text::Wrapping::None))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreUninstallSelectAll),
            button(text(s.btn_deselect_all).size(11).wrapping(text::Wrapping::None))
                .padding([3, 8])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::StoreUninstallClearAll),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        container(
            scrollable(list_col)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fixed(190.0)),
        )
        .padding(8)
        .width(Length::Fill)
        .style(list_well_style(tokens)),
        actions,
    ]
    .spacing(11);

    center_modal(app, tokens, card.into())
}

fn distinct_skill_agent_ids(entries: &[skills_manager_core::SkillEntry]) -> Vec<String> {
    let mut out = Vec::new();
    for sk in entries {
        if !out.iter().any(|id| id == &sk.agent_id) {
            out.push(sk.agent_id.clone());
        }
    }
    out
}

fn distinct_skill_agent_count(entries: &[skills_manager_core::SkillEntry]) -> usize {
    distinct_skill_agent_ids(entries).len()
}

fn distinct_mcp_agent_ids(entries: &[skills_manager_core::McpServerEntry]) -> Vec<String> {
    let mut out = Vec::new();
    for m in entries {
        if !out.iter().any(|id| id == &m.agent_id) {
            out.push(m.agent_id.clone());
        }
    }
    out
}

fn distinct_mcp_agent_count(entries: &[skills_manager_core::McpServerEntry]) -> usize {
    distinct_mcp_agent_ids(entries).len()
}

fn build_scope_selector<'a, F>(
    app: &'a SkillsManagerApp,
    tokens: UiTokens,
    s: Strings,
    current: &Scope,
    on_pick: F,
) -> Element<'a, Message>
where
    F: Fn(Scope) -> Message + Copy,
{
    let mut scope_row = row![
        button(
            row![
                ui_icon(
                    UiIcon::Globe,
                    12.0,
                    if *current == Scope::Global {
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
        .style(subtle_button_style(tokens, *current == Scope::Global))
        .on_press(on_pick(Scope::Global)),
    ]
    .spacing(6);

    for proj in &app.settings.pinned_projects {
        let sc = Scope::Project(proj.clone());
        let active = *current == sc;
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
            .on_press(on_pick(sc)),
        );
    }

    scope_row.into()
}

fn build_agent_grid<'a, F>(
    agents: &[AgentProfile],
    selected_ids: &std::collections::HashSet<String>,
    tokens: UiTokens,
    on_toggle: F,
) -> Element<'a, Message>
where
    F: Fn(String) -> Message + Copy,
{
    let mut grid = column![].spacing(6);
    for chunk in agents.chunks(4) {
        let mut r = row![].spacing(8);
        for agent in chunk {
            let active = selected_ids.contains(&agent.id);
            r = r.push(
                button(
                    row![
                        checkbox_indicator(
                            tokens,
                            active,
                            ui_icon(UiIcon::Check, 10.0, tokens.primary_fg)
                        ),
                        agent_brand_badge(&agent.id, tokens, 18.0, false),
                        ui_text(agent.name.clone())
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
                .on_press(on_toggle(agent.id.clone())),
            );
        }
        grid = grid.push(r);
    }
    grid.into()
}
