use crate::i18n::Strings;
use crate::theme::{
    badge_style, danger_button_style, drawer_style, nav_button_style, primary_button_style,
    sidebar_style, subtle_button_style, surface_card_style, UiTokens,
};
use iced::widget::{
    button, column, container, horizontal_rule, markdown, row, scrollable, text, text_input,
    tooltip, Space,
};
use iced::{Alignment, Element, Length, Subscription, Task, Theme};
use skills_manager_core::{
    AppSettings, CoreEngine, CustomAgentSpec, Language, McpFormat, McpToggleCapability, Scope,
    SkillEntry, SkillOrigin, ThemePreference, WorkspaceSnapshot,
};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainNav {
    Matrix,
    Agent(String),
    Backups,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentTab {
    Skills,
    Mcp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillFilter {
    All,
    Enabled,
    Disabled,
    PluginOnly,
}

#[derive(Debug, Clone)]
pub struct CustomAgentForm {
    pub id: String,
    pub name: String,
    pub short_tag: String,
    pub skills_dir: String,
    pub mcp_config_path: String,
    pub mcp_format_idx: usize,
    pub mcp_toggle_idx: usize,
    pub error: Option<String>,
}

impl Default for CustomAgentForm {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            short_tag: String::new(),
            skills_dir: String::new(),
            mcp_config_path: String::new(),
            mcp_format_idx: 0,
            mcp_toggle_idx: 2,
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    WorkspaceScanned(WorkspaceSnapshot),
    Refresh,
    SelectScope(Scope),
    PickProjectFolder,
    ProjectFolderPicked(Option<PathBuf>),
    RemovePinnedProject(PathBuf),
    SelectNav(MainNav),
    SelectAgentTab(AgentTab),
    SearchChanged(String),
    FilterChanged(SkillFilter),
    ToggleShowUninstalled,
    ToggleLanguage,
    CycleTheme,
    SelectSkill(String, String, PathBuf),
    CloseDetail,
    OpenPath(PathBuf),
    MarkdownLinkClicked(markdown::Url),
    // 自定义 Agent 表单
    OpenCustomAgentModal,
    CloseCustomAgentModal,
    CustomIdChanged(String),
    CustomNameChanged(String),
    CustomTagChanged(String),
    CustomSkillsDirChanged(String),
    CustomMcpPathChanged(String),
    PickCustomSkillsDir,
    CustomSkillsDirPicked(Option<PathBuf>),
    PickCustomMcpFile,
    CustomMcpFilePicked(Option<PathBuf>),
    CycleCustomMcpFormat,
    CycleCustomMcpToggle,
    SaveCustomAgent,
    DeleteCustomAgent(String),
}

pub struct SkillsManagerApp {
    engine: CoreEngine,
    settings: AppSettings,
    active_scope: Scope,
    snapshot: WorkspaceSnapshot,
    skill_diffs: HashMap<String, bool>,
    loading: bool,
    nav: MainNav,
    agent_tab: AgentTab,
    search_query: String,
    skill_filter: SkillFilter,
    selected_skill_key: Option<(String, PathBuf)>,
    preview_items: Vec<markdown::Item>,
    custom_agent_modal: Option<CustomAgentForm>,
    status_banner: Option<String>,
}

impl SkillsManagerApp {
    pub fn new() -> (Self, Task<Message>) {
        let engine = CoreEngine::new().expect("无法初始化核心引擎");
        let settings = engine.load_settings().unwrap_or_default();
        let active_scope = Scope::Global;

        let app = Self {
            engine: engine.clone(),
            settings: settings.clone(),
            active_scope: active_scope.clone(),
            snapshot: WorkspaceSnapshot::default(),
            skill_diffs: HashMap::new(),
            loading: true,
            nav: MainNav::Matrix,
            agent_tab: AgentTab::Skills,
            search_query: String::new(),
            skill_filter: SkillFilter::All,
            selected_skill_key: None,
            preview_items: Vec::new(),
            custom_agent_modal: None,
            status_banner: None,
        };

        let task = Self::spawn_scan(engine, active_scope, settings);
        (app, task)
    }

    fn spawn_scan(engine: CoreEngine, scope: Scope, settings: AppSettings) -> Task<Message> {
        Task::perform(
            async move { engine.scan_workspace(&scope, &settings) },
            Message::WorkspaceScanned,
        )
    }

    pub fn title(&self) -> String {
        Strings::for_lang(self.settings.language)
            .app_title
            .to_string()
    }

    pub fn theme(&self) -> Theme {
        UiTokens::resolve(self.settings.theme).iced_theme()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::none()
    }

    fn persist_settings(&mut self) {
        if let Err(err) = self.engine.save_settings(&self.settings) {
            self.status_banner = Some(err.to_string());
        }
    }

    fn load_skill_preview(&mut self, skill_dir: &PathBuf) {
        let md_path = skill_dir.join("SKILL.md");
        let raw = std::fs::read_to_string(&md_path).unwrap_or_else(|_| "(无法读取 SKILL.md)".into());
        self.preview_items = markdown::parse(&raw).collect();
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WorkspaceScanned(snap) => {
                self.loading = false;
                self.skill_diffs = CoreEngine::skill_diff_map(&snap.skills);
                let first_detected = snap
                    .agents
                    .iter()
                    .find(|a| a.detected)
                    .map(|a| a.id.clone());
                self.snapshot = snap;

                // 首次加载时若停留在 Matrix 且已有已安装 Agent，默认切到首个已检测 Agent 方便浏览
                if matches!(self.nav, MainNav::Matrix) && self.selected_skill_key.is_none() {
                    if let Some(agent_id) = first_detected {
                        self.nav = MainNav::Agent(agent_id);
                    }
                }
                Task::none()
            }
            Message::Refresh => {
                self.loading = true;
                self.status_banner = None;
                Self::spawn_scan(
                    self.engine.clone(),
                    self.active_scope.clone(),
                    self.settings.clone(),
                )
            }
            Message::SelectScope(scope) => {
                self.active_scope = scope.clone();
                self.selected_skill_key = None;
                self.preview_items.clear();
                self.loading = true;
                Self::spawn_scan(self.engine.clone(), scope, self.settings.clone())
            }
            Message::PickProjectFolder => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("选择项目工作区目录")
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::ProjectFolderPicked,
            ),
            Message::ProjectFolderPicked(Some(path)) => {
                if !self.settings.pinned_projects.contains(&path) {
                    self.settings.pinned_projects.push(path.clone());
                    self.persist_settings();
                }
                self.active_scope = Scope::Project(path.clone());
                self.selected_skill_key = None;
                self.loading = true;
                Self::spawn_scan(
                    self.engine.clone(),
                    self.active_scope.clone(),
                    self.settings.clone(),
                )
            }
            Message::ProjectFolderPicked(None) => Task::none(),
            Message::RemovePinnedProject(path) => {
                self.settings.pinned_projects.retain(|p| p != &path);
                self.persist_settings();
                if self.active_scope == Scope::Project(path) {
                    self.active_scope = Scope::Global;
                    self.loading = true;
                    return Self::spawn_scan(
                        self.engine.clone(),
                        self.active_scope.clone(),
                        self.settings.clone(),
                    );
                }
                Task::none()
            }
            Message::SelectNav(nav) => {
                self.nav = nav;
                self.selected_skill_key = None;
                self.preview_items.clear();
                Task::none()
            }
            Message::SelectAgentTab(tab) => {
                self.agent_tab = tab;
                self.selected_skill_key = None;
                self.preview_items.clear();
                Task::none()
            }
            Message::SearchChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::FilterChanged(f) => {
                self.skill_filter = f;
                Task::none()
            }
            Message::ToggleShowUninstalled => {
                self.settings.show_uninstalled_agents = !self.settings.show_uninstalled_agents;
                self.persist_settings();
                self.loading = true;
                Self::spawn_scan(
                    self.engine.clone(),
                    self.active_scope.clone(),
                    self.settings.clone(),
                )
            }
            Message::ToggleLanguage => {
                self.settings.language = match self.settings.language {
                    Language::ZhCn => Language::EnUs,
                    Language::EnUs => Language::ZhCn,
                };
                self.persist_settings();
                Task::none()
            }
            Message::CycleTheme => {
                self.settings.theme = match self.settings.theme {
                    ThemePreference::System => ThemePreference::Dark,
                    ThemePreference::Dark => ThemePreference::Light,
                    ThemePreference::Light => ThemePreference::System,
                };
                self.persist_settings();
                Task::none()
            }
            Message::SelectSkill(agent_id, _dir_name, path) => {
                self.load_skill_preview(&path);
                self.selected_skill_key = Some((agent_id, path));
                Task::none()
            }
            Message::CloseDetail => {
                self.selected_skill_key = None;
                self.preview_items.clear();
                Task::none()
            }
            Message::OpenPath(path) => {
                let _ = open::that(path);
                Task::none()
            }
            Message::MarkdownLinkClicked(url) => {
                let _ = open::that(url.to_string());
                Task::none()
            }
            Message::OpenCustomAgentModal => {
                self.custom_agent_modal = Some(CustomAgentForm::default());
                Task::none()
            }
            Message::CloseCustomAgentModal => {
                self.custom_agent_modal = None;
                Task::none()
            }
            Message::CustomIdChanged(v) => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.id = v;
                    f.error = None;
                }
                Task::none()
            }
            Message::CustomNameChanged(v) => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.name = v;
                    f.error = None;
                }
                Task::none()
            }
            Message::CustomTagChanged(v) => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.short_tag = v.chars().take(3).collect::<String>().to_ascii_uppercase();
                }
                Task::none()
            }
            Message::CustomSkillsDirChanged(v) => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.skills_dir = v;
                }
                Task::none()
            }
            Message::CustomMcpPathChanged(v) => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.mcp_config_path = v;
                }
                Task::none()
            }
            Message::PickCustomSkillsDir => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("选择 Skills 目录")
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::CustomSkillsDirPicked,
            ),
            Message::CustomSkillsDirPicked(Some(path)) => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.skills_dir = path.display().to_string();
                }
                Task::none()
            }
            Message::CustomSkillsDirPicked(None) => Task::none(),
            Message::PickCustomMcpFile => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("选择 MCP 配置文件")
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::CustomMcpFilePicked,
            ),
            Message::CustomMcpFilePicked(Some(path)) => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.mcp_config_path = path.display().to_string();
                }
                Task::none()
            }
            Message::CustomMcpFilePicked(None) => Task::none(),
            Message::CycleCustomMcpFormat => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.mcp_format_idx = (f.mcp_format_idx + 1) % 4;
                }
                Task::none()
            }
            Message::CycleCustomMcpToggle => {
                if let Some(f) = &mut self.custom_agent_modal {
                    f.mcp_toggle_idx = (f.mcp_toggle_idx + 1) % 3;
                }
                Task::none()
            }
            Message::SaveCustomAgent => {
                let Some(form) = self.custom_agent_modal.clone() else {
                    return Task::none();
                };
                let id = form.id.trim().to_ascii_lowercase();
                let name = form.name.trim().to_string();
                if id.is_empty() || name.is_empty() {
                    if let Some(f) = &mut self.custom_agent_modal {
                        f.error = Some("ID 与名称不能为空".to_string());
                    }
                    return Task::none();
                }
                let skills_dir = (!form.skills_dir.trim().is_empty())
                    .then(|| PathBuf::from(form.skills_dir.trim()));
                let mcp_config_path = (!form.mcp_config_path.trim().is_empty())
                    .then(|| PathBuf::from(form.mcp_config_path.trim()));
                if skills_dir.is_none() && mcp_config_path.is_none() {
                    if let Some(f) = &mut self.custom_agent_modal {
                        f.error = Some("请至少填写 Skills 目录或 MCP 配置文件路径之一".to_string());
                    }
                    return Task::none();
                }
                let short_tag = if form.short_tag.trim().is_empty() {
                    id.chars().take(2).collect::<String>().to_ascii_uppercase()
                } else {
                    form.short_tag.trim().to_ascii_uppercase()
                };
                let mcp_format = match form.mcp_format_idx {
                    1 => McpFormat::JsonServers,
                    2 => McpFormat::TomlMcpServers,
                    3 => McpFormat::OpencodeJson,
                    _ => McpFormat::JsonMcpServers,
                };
                let mcp_toggle = match form.mcp_toggle_idx {
                    0 => McpToggleCapability::NativeEnabled,
                    1 => McpToggleCapability::NativeDisabled,
                    _ => McpToggleCapability::ManagedStash,
                };

                let spec = CustomAgentSpec {
                    id: id.clone(),
                    name,
                    short_tag,
                    skills_dir,
                    mcp_config_path,
                    mcp_format,
                    mcp_toggle,
                    project_skills_rel: None,
                    project_mcp_rel: None,
                };

                self.settings.custom_agents.retain(|a| a.id != spec.id);
                self.settings.custom_agents.push(spec);
                self.persist_settings();
                self.custom_agent_modal = None;
                self.nav = MainNav::Agent(id);
                self.loading = true;
                Self::spawn_scan(
                    self.engine.clone(),
                    self.active_scope.clone(),
                    self.settings.clone(),
                )
            }
            Message::DeleteCustomAgent(agent_id) => {
                self.settings.custom_agents.retain(|a| a.id != agent_id);
                self.persist_settings();
                self.nav = MainNav::Matrix;
                self.loading = true;
                Self::spawn_scan(
                    self.engine.clone(),
                    self.active_scope.clone(),
                    self.settings.clone(),
                )
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let tokens = UiTokens::resolve(self.settings.theme);
        let s = Strings::for_lang(self.settings.language);

        let sidebar = self.view_sidebar(tokens, s);
        let content = if let Some(form) = &self.custom_agent_modal {
            self.view_custom_agent_modal(tokens, s, form)
        } else {
            self.view_main_area(tokens, s)
        };

        let mut layout = row![sidebar, content]
            .width(Length::Fill)
            .height(Length::Fill);

        if self.custom_agent_modal.is_none() {
            if let Some(detail) = self.view_detail_drawer(tokens, s) {
                layout = layout.push(detail);
            }
        }

        container(layout)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_sidebar<'a>(&'a self, tokens: UiTokens, s: Strings) -> Element<'a, Message> {
        let header = column![
            row![
                text("Skills Manager").size(18).color(tokens.text_primary),
                Space::with_width(Length::Fill),
                button(text(s.refresh).size(12))
                    .style(subtle_button_style(tokens, false))
                    .padding([4, 8])
                    .on_press(Message::Refresh),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        // 作用域切换栏
        let mut scope_col = column![
            row![
                button(text(s.scope_global).size(12))
                    .width(Length::Fill)
                    .padding([5, 8])
                    .style(nav_button_style(tokens, self.active_scope == Scope::Global))
                    .on_press(Message::SelectScope(Scope::Global)),
                button(text(s.add_project).size(12))
                    .padding([5, 8])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::PickProjectFolder),
            ]
            .spacing(6),
        ]
        .spacing(4);

        for proj in &self.settings.pinned_projects {
            let scope = Scope::Project(proj.clone());
            let active = self.active_scope == scope;
            let label = scope.display_label();
            scope_col = scope_col.push(
                row![
                    button(text(format!("📁 {label}")).size(12))
                        .width(Length::Fill)
                        .padding([4, 8])
                        .style(nav_button_style(tokens, active))
                        .on_press(Message::SelectScope(scope)),
                    tooltip(
                        button(text("×").size(12))
                            .padding([4, 6])
                            .style(subtle_button_style(tokens, false))
                            .on_press(Message::RemovePinnedProject(proj.clone())),
                        container(text(s.remove_project).size(11).color(tokens.text_primary))
                            .padding([4, 8])
                            .style(surface_card_style(tokens, false)),
                        tooltip::Position::Right,
                    ),
                ]
                .spacing(4),
            );
        }

        // 主导航
        let matrix_btn = button(text(s.nav_matrix).size(13))
            .width(Length::Fill)
            .padding([7, 10])
            .style(nav_button_style(tokens, self.nav == MainNav::Matrix))
            .on_press(Message::SelectNav(MainNav::Matrix));

        let backups_btn = button(text(s.nav_backups).size(13))
            .width(Length::Fill)
            .padding([7, 10])
            .style(nav_button_style(tokens, self.nav == MainNav::Backups))
            .on_press(Message::SelectNav(MainNav::Backups));

        // Agent 列表
        let mut agents_list = column![].spacing(4);
        let visible_agents: Vec<_> = self
            .snapshot
            .agents
            .iter()
            .filter(|a| a.detected || self.settings.show_uninstalled_agents)
            .collect();

        if visible_agents.is_empty() && !self.loading {
            agents_list = agents_list.push(
                text(s.empty_agents)
                    .size(12)
                    .color(tokens.text_muted),
            );
        } else {
            for agent in visible_agents {
                let skill_count = self
                    .snapshot
                    .skills
                    .iter()
                    .filter(|sk| sk.agent_id == agent.id)
                    .count();
                let active = matches!(&self.nav, MainNav::Agent(id) if id == &agent.id);

                let tag_badge = container(text(&agent.short_tag).size(10).color(if agent.detected {
                    tokens.accent
                } else {
                    tokens.text_muted
                }))
                .padding([2, 5])
                .style(badge_style(
                    if agent.detected {
                        tokens.accent_soft
                    } else {
                        tokens.bg_surface
                    },
                    if agent.detected {
                        tokens.accent
                    } else {
                        tokens.border
                    },
                ));

                let mut label_row = row![
                    tag_badge,
                    text(&agent.name)
                        .size(13)
                        .color(if agent.detected {
                            tokens.text_primary
                        } else {
                            tokens.text_muted
                        }),
                    Space::with_width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                if skill_count > 0 {
                    label_row = label_row.push(
                        container(text(skill_count.to_string()).size(11).color(tokens.text_secondary))
                            .padding([1, 6])
                            .style(badge_style(tokens.bg_elevated, tokens.border)),
                    );
                }

                agents_list = agents_list.push(
                    button(label_row)
                        .width(Length::Fill)
                        .padding([6, 8])
                        .style(nav_button_style(tokens, active))
                        .on_press(Message::SelectNav(MainNav::Agent(agent.id.clone()))),
                );
            }
        }

        let toggle_uninstalled_label = if self.settings.show_uninstalled_agents {
            s.hide_uninstalled
        } else {
            s.show_uninstalled
        };

        let theme_label = match self.settings.theme {
            ThemePreference::System => s.theme_system,
            ThemePreference::Dark => s.theme_dark,
            ThemePreference::Light => s.theme_light,
        };
        let lang_label = match self.settings.language {
            Language::ZhCn => "中 / EN",
            Language::EnUs => "EN / 中",
        };

        let footer = column![
            horizontal_rule(1),
            row![
                button(text(s.add_custom_agent).size(12))
                    .width(Length::Fill)
                    .padding([5, 8])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::OpenCustomAgentModal),
            ],
            row![
                button(text(lang_label).size(11))
                    .padding([4, 8])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::ToggleLanguage),
                button(text(theme_label).size(11))
                    .width(Length::Fill)
                    .padding([4, 8])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::CycleTheme),
            ]
            .spacing(6),
        ]
        .spacing(8);

        let body = column![
            header,
            horizontal_rule(1),
            scope_col,
            horizontal_rule(1),
            matrix_btn,
            backups_btn,
            row![
                text(s.nav_agents).size(11).color(tokens.text_muted),
                Space::with_width(Length::Fill),
                button(text(toggle_uninstalled_label).size(11))
                    .padding([2, 6])
                    .style(subtle_button_style(tokens, self.settings.show_uninstalled_agents))
                    .on_press(Message::ToggleShowUninstalled),
            ]
            .align_y(Alignment::Center),
            scrollable(agents_list).height(Length::Fill),
            footer,
        ]
        .spacing(10)
        .padding(12)
        .height(Length::Fill);

        container(body)
            .width(Length::Fixed(260.0))
            .height(Length::Fill)
            .style(sidebar_style(tokens))
            .into()
    }

    fn view_main_area<'a>(&'a self, tokens: UiTokens, s: Strings) -> Element<'a, Message> {
        if self.loading {
            return container(text(s.loading).size(15).color(tokens.text_muted))
                .width(Length::Fill)
                .height(Length::Fill)
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into();
        }

        let mut root = column![].spacing(12).padding(18).height(Length::Fill);

        if let Some(banner) = &self.status_banner {
            root = root.push(
                container(text(banner).size(12).color(tokens.warning))
                    .padding([8, 12])
                    .width(Length::Fill)
                    .style(badge_style(tokens.warning_soft, tokens.warning)),
            );
        }

        match &self.nav {
            MainNav::Matrix => {
                root = root.push(text(s.nav_matrix).size(20).color(tokens.text_primary));
                root = root.push(
                    container(text(s.matrix_coming_soon).size(14).color(tokens.text_secondary))
                        .padding(20)
                        .width(Length::Fill)
                        .style(surface_card_style(tokens, false)),
                );
            }
            MainNav::Backups => {
                root = root.push(text(s.nav_backups).size(20).color(tokens.text_primary));
                root = root.push(
                    container(text(s.backups_coming_soon).size(14).color(tokens.text_secondary))
                        .padding(20)
                        .width(Length::Fill)
                        .style(surface_card_style(tokens, false)),
                );
            }
            MainNav::Agent(agent_id) => {
                if let Some(agent) = self.snapshot.agents.iter().find(|a| &a.id == agent_id) {
                    let mut title_row = row![
                        text(&agent.name).size(20).color(tokens.text_primary),
                        container(text(&agent.short_tag).size(11).color(tokens.accent))
                            .padding([2, 6])
                            .style(badge_style(tokens.accent_soft, tokens.accent)),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);

                    if !agent.builtin {
                        title_row = title_row.push(
                            container(text(s.badge_custom).size(11).color(tokens.warning))
                                .padding([2, 6])
                                .style(badge_style(tokens.warning_soft, tokens.warning)),
                        );
                    }
                    if !agent.detected {
                        title_row = title_row.push(
                            container(text(s.badge_uninstalled).size(11).color(tokens.text_muted))
                                .padding([2, 6])
                                .style(badge_style(tokens.bg_surface, tokens.border)),
                        );
                    }

                    title_row = title_row.push(Space::with_width(Length::Fill));

                    if let Some(dir) = &agent.primary_skills_dir {
                        title_row = title_row.push(
                            button(text(s.detail_open_dir).size(12))
                                .padding([5, 10])
                                .style(subtle_button_style(tokens, false))
                                .on_press(Message::OpenPath(dir.clone())),
                        );
                    }
                    if !agent.builtin {
                        title_row = title_row.push(
                            button(text(s.delete_custom_agent).size(12))
                                .padding([5, 10])
                                .style(danger_button_style(tokens))
                                .on_press(Message::DeleteCustomAgent(agent.id.clone())),
                        );
                    }

                    root = root.push(title_row);

                    // Agent 内部路径信息提示
                    let path_hint = agent
                        .primary_skills_dir
                        .as_ref()
                        .map(|p| format!("Skills: {}", p.display()))
                        .unwrap_or_else(|| "Skills: —".to_string());
                    let mcp_hint = agent
                        .mcp_config_path
                        .as_ref()
                        .map(|p| format!("MCP ({}): {}", agent.mcp_format.label(), p.display()))
                        .unwrap_or_else(|| "MCP: —".to_string());
                    root = root.push(
                        text(format!("{path_hint}   |   {mcp_hint}"))
                            .size(11)
                            .color(tokens.text_muted),
                    );

                    // Tabs + Search + Filter
                    let tabs_row = row![
                        button(text(s.tab_skills).size(13))
                            .padding([6, 14])
                            .style(subtle_button_style(tokens, self.agent_tab == AgentTab::Skills))
                            .on_press(Message::SelectAgentTab(AgentTab::Skills)),
                        button(text(s.tab_mcp).size(13))
                            .padding([6, 14])
                            .style(subtle_button_style(tokens, self.agent_tab == AgentTab::Mcp))
                            .on_press(Message::SelectAgentTab(AgentTab::Mcp)),
                        Space::with_width(Length::Fixed(12.0)),
                        text_input(s.search_placeholder, &self.search_query)
                            .on_input(Message::SearchChanged)
                            .padding(6)
                            .size(13)
                            .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);

                    root = root.push(tabs_row);

                    match self.agent_tab {
                        AgentTab::Skills => {
                            let filter_row = row![
                                button(text(s.filter_all).size(12))
                                    .padding([4, 10])
                                    .style(subtle_button_style(tokens, self.skill_filter == SkillFilter::All))
                                    .on_press(Message::FilterChanged(SkillFilter::All)),
                                button(text(s.filter_enabled).size(12))
                                    .padding([4, 10])
                                    .style(subtle_button_style(tokens, self.skill_filter == SkillFilter::Enabled))
                                    .on_press(Message::FilterChanged(SkillFilter::Enabled)),
                                button(text(s.filter_disabled).size(12))
                                    .padding([4, 10])
                                    .style(subtle_button_style(tokens, self.skill_filter == SkillFilter::Disabled))
                                    .on_press(Message::FilterChanged(SkillFilter::Disabled)),
                                button(text(s.filter_plugin).size(12))
                                    .padding([4, 10])
                                    .style(subtle_button_style(tokens, self.skill_filter == SkillFilter::PluginOnly))
                                    .on_press(Message::FilterChanged(SkillFilter::PluginOnly)),
                            ]
                            .spacing(6);

                            root = root.push(filter_row);
                            root = root.push(self.view_agent_skills_list(tokens, s, &agent.id));
                        }
                        AgentTab::Mcp => {
                            root = root.push(
                                container(text(s.mcp_coming_soon).size(14).color(tokens.text_secondary))
                                    .padding(20)
                                    .width(Length::Fill)
                                    .style(surface_card_style(tokens, false)),
                            );
                        }
                    }
                }
            }
        }

        container(root)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_agent_skills_list<'a>(
        &'a self,
        tokens: UiTokens,
        s: Strings,
        agent_id: &str,
    ) -> Element<'a, Message> {
        let query = self.search_query.trim().to_ascii_lowercase();
        let filtered: Vec<&SkillEntry> = self
            .snapshot
            .skills
            .iter()
            .filter(|sk| sk.agent_id == agent_id)
            .filter(|sk| match self.skill_filter {
                SkillFilter::All => true,
                SkillFilter::Enabled => sk.enabled && !sk.origin.is_read_only(),
                SkillFilter::Disabled => !sk.enabled,
                SkillFilter::PluginOnly => sk.origin.is_read_only(),
            })
            .filter(|sk| {
                if query.is_empty() {
                    return true;
                }
                sk.display_name.to_ascii_lowercase().contains(&query)
                    || sk.dir_name.to_ascii_lowercase().contains(&query)
                    || sk.description.to_ascii_lowercase().contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            return container(text(s.empty_skills).size(14).color(tokens.text_muted))
                .padding(24)
                .width(Length::Fill)
                .style(surface_card_style(tokens, false))
                .into();
        }

        let mut list = column![].spacing(8);

        for skill in filtered {
            let selected = self
                .selected_skill_key
                .as_ref()
                .is_some_and(|(aid, p)| aid == &skill.agent_id && p == &skill.path);
            let has_diff = self
                .skill_diffs
                .get(&skill.canonical_key())
                .copied()
                .unwrap_or(false);

            let (status_text, status_fg, status_bg) = if skill.origin.is_read_only() {
                (s.status_readonly, tokens.accent, tokens.accent_soft)
            } else if skill.enabled {
                (s.status_enabled, tokens.success, tokens.success_soft)
            } else {
                (s.status_disabled, tokens.text_muted, tokens.bg_elevated)
            };

            let mut header_row = row![
                text(&skill.display_name).size(14).color(tokens.text_primary),
                text(format!("({})", skill.dir_name))
                    .size(11)
                    .color(tokens.text_muted),
                container(text(status_text).size(10).color(status_fg))
                    .padding([2, 6])
                    .style(badge_style(status_bg, status_fg)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if matches!(skill.origin, SkillOrigin::Symlink { .. }) {
                header_row = header_row.push(
                    container(text(s.badge_symlink).size(10).color(tokens.accent))
                        .padding([2, 6])
                        .style(badge_style(tokens.accent_soft, tokens.accent)),
                );
            }
            if has_diff && !skill.origin.is_read_only() {
                header_row = header_row.push(
                    container(text(s.badge_diff).size(10).color(tokens.warning))
                        .padding([2, 6])
                        .style(badge_style(tokens.warning_soft, tokens.warning)),
                );
            }

            let mut meta_parts = vec![format!("{} files", skill.file_count)];
            if skill.has_scripts {
                meta_parts.push("scripts".into());
            }
            if skill.has_references {
                meta_parts.push("refs".into());
            }
            if skill.has_assets {
                meta_parts.push("assets".into());
            }
            if let SkillOrigin::PluginReadOnly { plugin_name } = &skill.origin {
                meta_parts.push(format!("plugin:{plugin_name}"));
            }

            let desc = if skill.description.is_empty() {
                "—"
            } else {
                skill.description.as_str()
            };

            let card_body = column![
                header_row,
                text(desc).size(12).color(tokens.text_secondary),
                text(meta_parts.join(" · "))
                    .size(11)
                    .color(tokens.text_muted),
            ]
            .spacing(5);

            let card = button(card_body)
                .width(Length::Fill)
                .padding([10, 14])
                .style(move |theme, status| {
                    let base = surface_card_style(tokens, selected)(theme);
                    let bg = if matches!(status, button::Status::Hovered) && !selected {
                        Some(iced::Background::Color(tokens.bg_elevated))
                    } else {
                        base.background
                    };
                    button::Style {
                        background: bg,
                        text_color: tokens.text_primary,
                        border: base.border,
                        ..Default::default()
                    }
                })
                .on_press(Message::SelectSkill(
                    skill.agent_id.clone(),
                    skill.dir_name.clone(),
                    skill.path.clone(),
                ));

            list = list.push(card);
        }

        scrollable(list).height(Length::Fill).into()
    }

    fn view_detail_drawer<'a>(
        &'a self,
        tokens: UiTokens,
        s: Strings,
    ) -> Option<Element<'a, Message>> {
        let (agent_id, path) = self.selected_skill_key.as_ref()?;
        let skill = self
            .snapshot
            .skills
            .iter()
            .find(|sk| &sk.agent_id == agent_id && &sk.path == path)?;

        let origin_str = match &skill.origin {
            SkillOrigin::Native => "Native Directory".to_string(),
            SkillOrigin::PluginReadOnly { plugin_name } => format!("Plugin (RO): {plugin_name}"),
            SkillOrigin::Symlink { target } => format!("Symlink -> {}", target.display()),
        };

        let hash_short = if skill.content_hash.len() >= 12 {
            &skill.content_hash[..12]
        } else {
            &skill.content_hash
        };

        let header = row![
            text(s.detail_title).size(15).color(tokens.text_primary),
            Space::with_width(Length::Fill),
            button(text(s.detail_open_dir).size(11))
                .padding([4, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenPath(skill.path.clone())),
            button(text(s.detail_close).size(11))
                .padding([4, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CloseDetail),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let meta_box = container(
            column![
                text(&skill.display_name).size(16).color(tokens.text_primary),
                text(format!("{}: {}", s.detail_path, skill.path.display()))
                    .size(11)
                    .color(tokens.text_muted),
                text(format!("{}: {hash_short}", s.detail_hash))
                    .size(11)
                    .color(tokens.text_muted),
                text(format!(
                    "{}: {} ({} B)",
                    s.detail_files, skill.file_count, skill.total_bytes
                ))
                .size(11)
                .color(tokens.text_muted),
                text(format!("{}: {origin_str}", s.detail_origin))
                    .size(11)
                    .color(tokens.text_muted),
            ]
            .spacing(4),
        )
        .padding(10)
        .width(Length::Fill)
        .style(surface_card_style(tokens, false));

        let md_view = markdown::view(
            &self.preview_items,
            markdown::Settings::default(),
            markdown::Style::from_palette(tokens.iced_theme().palette()),
        )
        .map(Message::MarkdownLinkClicked);

        let body = column![
            header,
            horizontal_rule(1),
            meta_box,
            text(s.detail_preview).size(12).color(tokens.text_muted),
            scrollable(container(md_view).padding([4, 4])).height(Length::Fill),
        ]
        .spacing(10)
        .padding(14)
        .height(Length::Fill);

        Some(
            container(body)
                .width(Length::Fixed(420.0))
                .height(Length::Fill)
                .style(drawer_style(tokens))
                .into(),
        )
    }

    fn view_custom_agent_modal<'a>(
        &'a self,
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
            text(s.modal_custom_agent_title)
                .size(18)
                .color(tokens.text_primary),
            horizontal_rule(1),
            text(s.field_agent_id).size(12).color(tokens.text_secondary),
            text_input("my-agent", &form.id)
                .on_input(Message::CustomIdChanged)
                .padding(8),
            text(s.field_agent_name).size(12).color(tokens.text_secondary),
            text_input("My Custom Agent", &form.name)
                .on_input(Message::CustomNameChanged)
                .padding(8),
            text(s.field_short_tag).size(12).color(tokens.text_secondary),
            text_input("MY", &form.short_tag)
                .on_input(Message::CustomTagChanged)
                .padding(8)
                .width(Length::Fixed(100.0)),
            text(s.field_skills_dir).size(12).color(tokens.text_secondary),
            row![
                text_input("C:\\Users\\...\\.my-agent\\skills", &form.skills_dir)
                    .on_input(Message::CustomSkillsDirChanged)
                    .padding(8)
                    .width(Length::Fill),
                button(text(s.btn_browse).size(12))
                    .padding([8, 12])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::PickCustomSkillsDir),
            ]
            .spacing(8),
            text(s.field_mcp_path).size(12).color(tokens.text_secondary),
            row![
                text_input("C:\\Users\\...\\.my-agent\\mcp.json", &form.mcp_config_path)
                    .on_input(Message::CustomMcpPathChanged)
                    .padding(8)
                    .width(Length::Fill),
                button(text(s.btn_browse).size(12))
                    .padding([8, 12])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::PickCustomMcpFile),
            ]
            .spacing(8),
            row![
                column![
                    text(s.field_mcp_format).size(12).color(tokens.text_secondary),
                    button(text(fmt_label).size(12))
                        .padding([6, 12])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::CycleCustomMcpFormat),
                ]
                .spacing(4),
                column![
                    text(s.field_mcp_toggle).size(12).color(tokens.text_secondary),
                    button(text(toggle_label).size(12))
                        .padding([6, 12])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::CycleCustomMcpToggle),
                ]
                .spacing(4),
            ]
            .spacing(16),
        ]
        .spacing(8)
        .max_width(560);

        if let Some(err) = &form.error {
            card = card.push(text(err).size(12).color(tokens.danger));
        }

        card = card.push(
            row![
                Space::with_width(Length::Fill),
                button(text(s.btn_cancel).size(13))
                    .padding([8, 16])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::CloseCustomAgentModal),
                button(text(s.btn_save).size(13))
                    .padding([8, 16])
                    .style(primary_button_style(tokens))
                    .on_press(Message::SaveCustomAgent),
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
}
