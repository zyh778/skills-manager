use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, app_logo_image, empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    badge_style, checkbox_indicator, danger_button_style, divider, drawer_style,
    ghost_action_button_style, ghost_danger_button_style, hero_panel_style, kpi_chip,
    modern_input_style, mono_text, nav_button_style, pill_badge_style, primary_button_style,
    recessed_track_style, section_eyebrow, segmented_button_style, sidebar_style,
    subtle_button_style, surface_card_style, thin_scrollable_style, truncate_single_line, ui_text,
    UiTokens, FONT_UI, FONT_UI_BOLD,
};
use crate::views::{backups, matrix, mcp, modals};
use iced::futures::SinkExt;
use iced::widget::{
    button, column, container, markdown, row, scrollable, text, text_editor, text_input, tooltip,
    Space,
};
use iced::{Alignment, Element, Length, Subscription, Task, Theme};
use skills_manager_core::{
    AppSettings, BackupEntry, ConflictResolution, CopyOutcome, CoreEngine, CustomAgentSpec,
    Language, McpFormat, McpProbeResult, McpServerEntry, McpToggleCapability, McpTransport, Scope,
    SkillEntry, SkillOrigin, StagedSkillBundle, ThemePreference, WatchPlan, WorkspaceSnapshot,
    WorkspaceWatcher,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
pub enum MatrixTab {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallTab {
    Local,
    Git,
    Template,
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
pub struct CopyModalState {
    pub sources: Vec<SkillEntry>,
    pub target_scope: Scope,
    pub selected_target_ids: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct PendingCopyJob {
    pub source_dir: PathBuf,
    pub dir_name: String,
    pub target_agent_id: String,
    pub target_scope: Scope,
}

#[derive(Debug, Clone)]
pub struct ConflictModalState {
    pub job: PendingCopyJob,
    pub dir_name: String,
    pub target_agent_name: String,
    pub target_path: PathBuf,
    pub source_hash: String,
    pub target_hash: String,
    pub existing_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct DeleteModalState {
    pub skill: SkillEntry,
}

#[derive(Debug, Clone)]
pub struct InstallModalState {
    pub tab: InstallTab,
    pub git_url: String,
    pub fetching: bool,
    pub staged_bundle: Option<Arc<StagedSkillBundle>>,
    pub selected_candidate_indices: HashSet<usize>,
    pub target_agent_ids: HashSet<String>,
    pub tpl_dir_name: String,
    pub tpl_display_name: String,
    pub tpl_description: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpEditorTab {
    Form,
    PasteSnippet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpTransportKind {
    Stdio,
    Http,
    Sse,
}

pub struct McpEditorModalState {
    pub agent_id: String,
    pub editing_existing: bool,
    pub original_name: Option<String>,
    pub existing_extra: BTreeMap<String, serde_json::Value>,
    pub existing_enabled: bool,
    pub existing_stashed: bool,
    pub tab: McpEditorTab,
    pub name: String,
    pub transport_kind: McpTransportKind,
    pub command: String,
    pub args: String,
    pub cwd: String,
    pub url: String,
    pub kv_editor: text_editor::Content,
    pub snippet_editor: text_editor::Content,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CopyMcpModalState {
    pub source: McpServerEntry,
    pub target_scope: Scope,
    pub selected_target_ids: HashSet<String>,
    pub overwrite: bool,
}

pub enum ActiveModal {
    CustomAgent(CustomAgentForm),
    CopySkill(CopyModalState),
    Conflict(ConflictModalState),
    DeleteSkill(DeleteModalState),
    InstallSkill(InstallModalState),
    McpEditor(McpEditorModalState),
    CopyMcp(CopyMcpModalState),
}

#[derive(Debug, Default, Clone)]
struct BatchCopyStats {
    installed: usize,
    skipped_identical: usize,
    renamed: usize,
    skipped: usize,
    errors: Vec<String>,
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
    SelectMatrixTab(MatrixTab),
    SearchChanged(String),
    FilterChanged(SkillFilter),
    ToggleLanguage,
    CycleTheme,
    SelectSkill(String, String, PathBuf),
    CloseDetail,
    OpenPath(PathBuf),
    MarkdownLinkClicked(markdown::Url),
    DismissBanner,
    // Skills 快捷操作
    ToggleSkill {
        agent_id: String,
        path: PathBuf,
        target_enabled: bool,
    },
    ToggleSkillBatchSelect(PathBuf),
    SelectAllVisibleSkills,
    ClearSkillBatchSelect,
    OpenCopyModalForSkill(SkillEntry),
    OpenBatchCopyModal,
    CopyModalScopeChanged(Scope),
    CopyModalToggleTarget(String),
    CopyModalSelectAllTargets,
    CopyModalClearTargets,
    ExecuteCopyModal,
    MatrixQuickInstall {
        source_path: PathBuf,
        dir_name: String,
        target_agent_id: String,
    },
    ResolveConflict(ConflictResolution),
    CancelCopyQueue,
    OpenDeleteModal(SkillEntry),
    ConfirmDeleteSkill {
        permanent: bool,
    },
    // 安装 / 新建 Skill
    OpenInstallModal,
    InstallTabChanged(InstallTab),
    InstallPickLocalDir,
    InstallPickLocalZip,
    InstallLocalPicked(Option<PathBuf>),
    InstallGitUrlChanged(String),
    InstallFetchGit,
    InstallBundleReady(Result<Arc<StagedSkillBundle>, String>),
    InstallToggleCandidate(usize),
    InstallSelectAllCandidates,
    InstallClearCandidates,
    InstallToggleTargetAgent(String),
    InstallSelectAllTargets,
    InstallClearTargets,
    ExecuteInstallStaged,
    InstallTplDirChanged(String),
    InstallTplNameChanged(String),
    InstallTplDescChanged(String),
    ExecuteCreateTemplate,
    // 自定义 Agent 表单
    OpenCustomAgentModal,
    CloseModal,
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
    // MCP 管理与协议探活
    ToggleMaskSecrets,
    SelectMcp(String, String),
    ToggleMcp {
        agent_id: String,
        server_name: String,
        target_enabled: bool,
    },
    DeleteMcp {
        agent_id: String,
        server_name: String,
    },
    ProbeMcp(McpServerEntry),
    McpProbeFinished(McpProbeResult),
    OpenMcpAddModal(String),
    OpenMcpEditModal(McpServerEntry),
    McpEditorTabChanged(McpEditorTab),
    McpFormNameChanged(String),
    McpFormTransportChanged(McpTransportKind),
    McpFormCommandChanged(String),
    McpFormArgsChanged(String),
    McpFormCwdChanged(String),
    McpFormUrlChanged(String),
    McpFormKvAction(text_editor::Action),
    McpSnippetAction(text_editor::Action),
    SaveMcpForm,
    ImportMcpSnippet,
    OpenCopyMcpModal(McpServerEntry),
    CopyMcpScopeChanged(Scope),
    CopyMcpToggleTarget(String),
    CopyMcpSelectAllTargets,
    CopyMcpClearTargets,
    CopyMcpToggleOverwrite,
    ExecuteCopyMcpModal,
    MatrixQuickCopyMcp {
        source: McpServerEntry,
        target_agent_id: String,
    },
    // 快照回滚与文件监听
    ReloadBackups,
    RestoreBackup(String),
    DeleteBackup(String),
    SetMaxBackups(usize),
    ToggleWatcher,
    ExternalFilesChanged,
}

pub struct SkillsManagerApp {
    pub engine: CoreEngine,
    pub settings: AppSettings,
    pub active_scope: Scope,
    pub snapshot: WorkspaceSnapshot,
    pub skill_diffs: HashMap<String, bool>,
    pub matrix_tab: MatrixTab,
    pub search_query: String,
    pub selected_mcp_key: Option<(String, String)>,
    pub probing_mcps: HashSet<(String, String)>,
    pub probe_results: HashMap<(String, String), McpProbeResult>,
    pub backups: Vec<BackupEntry>,
    pub watcher_enabled: bool,
    loading: bool,
    watch_plan: WatchPlan,
    watch_generation: u64,
    last_internal_write: Option<Instant>,
    nav: MainNav,
    agent_tab: AgentTab,
    skill_filter: SkillFilter,
    selected_skill_key: Option<(String, PathBuf)>,
    batch_selected_paths: HashSet<PathBuf>,
    preview_items: Vec<markdown::Item>,
    active_modal: Option<ActiveModal>,
    pending_copy_queue: VecDeque<PendingCopyJob>,
    batch_copy_stats: BatchCopyStats,
    /// 保持暂存解压/克隆目录在队列复制期间存活
    active_install_bundle: Option<Arc<StagedSkillBundle>>,
    status_banner: Option<(String, bool)>,
}

impl SkillsManagerApp {
    pub fn new() -> (Self, Task<Message>) {
        let engine = CoreEngine::new().expect("无法初始化核心引擎");
        let settings = engine.load_settings().unwrap_or_default();
        let active_scope = Scope::Global;
        let backups = engine.list_backups().unwrap_or_default();

        let app = Self {
            engine: engine.clone(),
            settings: settings.clone(),
            active_scope: active_scope.clone(),
            snapshot: WorkspaceSnapshot::default(),
            skill_diffs: HashMap::new(),
            matrix_tab: MatrixTab::Skills,
            search_query: String::new(),
            selected_mcp_key: None,
            probing_mcps: HashSet::new(),
            probe_results: HashMap::new(),
            backups,
            watcher_enabled: true,
            loading: true,
            watch_plan: WatchPlan::default(),
            watch_generation: 0,
            last_internal_write: None,
            nav: MainNav::Matrix,
            agent_tab: AgentTab::Skills,
            skill_filter: SkillFilter::All,
            selected_skill_key: None,
            batch_selected_paths: HashSet::new(),
            preview_items: Vec::new(),
            active_modal: None,
            pending_copy_queue: VecDeque::new(),
            batch_copy_stats: BatchCopyStats::default(),
            active_install_bundle: None,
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

    fn trigger_rescan(&mut self) -> Task<Message> {
        self.loading = true;
        self.last_internal_write = Some(Instant::now());
        self.backups = self.engine.list_backups().unwrap_or_default();
        Self::spawn_scan(
            self.engine.clone(),
            self.active_scope.clone(),
            self.settings.clone(),
        )
    }

    fn trigger_quiet_rescan(&mut self) -> Task<Message> {
        self.backups = self.engine.list_backups().unwrap_or_default();
        Self::spawn_scan(
            self.engine.clone(),
            self.active_scope.clone(),
            self.settings.clone(),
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
        if !self.watcher_enabled || self.watch_plan.is_empty() {
            return Subscription::none();
        }
        let plan = self.watch_plan.clone();
        let sub_id = (
            self.watch_generation,
            self.active_scope.stable_id(),
            plan.recursive_dirs.len(),
            plan.shallow_dirs.len(),
        );
        Subscription::run_with_id(
            sub_id,
            iced::stream::channel(16, move |mut output| async move {
                let Ok((_watcher, mut rx)) = WorkspaceWatcher::start(&plan, 600) else {
                    std::future::pending::<()>().await;
                    return;
                };
                while rx.recv().await.is_some() {
                    if output.send(Message::ExternalFilesChanged).await.is_err() {
                        break;
                    }
                }
            }),
        )
    }

    fn persist_settings(&mut self) {
        if let Err(err) = self.engine.save_settings(&self.settings) {
            self.status_banner = Some((err.to_string(), true));
        }
    }

    fn load_skill_preview(&mut self, skill_dir: &PathBuf) {
        let md_path = skill_dir.join("SKILL.md");
        let raw =
            std::fs::read_to_string(&md_path).unwrap_or_else(|_| "(无法读取 SKILL.md)".into());
        self.preview_items = markdown::parse(&raw).collect();
    }

    fn visible_skills_for_agent(&self, agent_id: &str) -> Vec<&SkillEntry> {
        let query = self.search_query.trim().to_ascii_lowercase();
        self.snapshot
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
            .collect()
    }

    fn drain_copy_queue(&mut self, first_resolution: Option<ConflictResolution>) -> Task<Message> {
        let mut resolution = first_resolution;

        while let Some(job) = self.pending_copy_queue.pop_front() {
            let target_agents = self
                .engine
                .discover_agents(&job.target_scope, &self.settings);
            let Some(target_agent) = target_agents.into_iter().find(|a| a.id == job.target_agent_id)
            else {
                self.batch_copy_stats
                    .errors
                    .push(format!("未找到目标 Agent: {}", job.target_agent_id));
                resolution = None;
                continue;
            };

            match self.engine.copy_skill_dir_to_agent(
                &self.settings,
                &job.source_dir,
                &job.dir_name,
                &target_agent,
                &job.target_scope,
                resolution.take(),
            ) {
                Ok(CopyOutcome::Installed { .. }) => self.batch_copy_stats.installed += 1,
                Ok(CopyOutcome::SkippedIdentical { .. }) => {
                    self.batch_copy_stats.skipped_identical += 1
                }
                Ok(CopyOutcome::Renamed { .. }) => self.batch_copy_stats.renamed += 1,
                Ok(CopyOutcome::Skipped { .. }) => self.batch_copy_stats.skipped += 1,
                Ok(CopyOutcome::Conflict {
                    target_agent_name,
                    target_path,
                    source_hash,
                    target_hash,
                    existing_enabled,
                    ..
                }) => {
                    let dir_name = job.dir_name.clone();
                    self.active_modal = Some(ActiveModal::Conflict(ConflictModalState {
                        job,
                        dir_name,
                        target_agent_name,
                        target_path,
                        source_hash,
                        target_hash,
                        existing_enabled,
                    }));
                    return Task::none();
                }
                Err(e) => self.batch_copy_stats.errors.push(e.to_string()),
            }
        }

        // 队列全部完成：汇总提示并触发扫描刷新
        let st = std::mem::take(&mut self.batch_copy_stats);
        self.active_install_bundle = None;
        let mut parts = Vec::new();
        if st.installed > 0 {
            parts.push(format!("已安装 {}", st.installed));
        }
        if st.renamed > 0 {
            parts.push(format!("重命名安装 {}", st.renamed));
        }
        if st.skipped_identical > 0 {
            parts.push(format!("内容相同跳过 {}", st.skipped_identical));
        }
        if st.skipped > 0 {
            parts.push(format!("已跳过 {}", st.skipped));
        }
        if !st.errors.is_empty() {
            parts.push(format!("失败 {}: {}", st.errors.len(), st.errors[0]));
        }
        let is_err = !st.errors.is_empty();
        if !parts.is_empty() {
            self.status_banner = Some((parts.join(" · "), is_err));
        }
        self.trigger_rescan()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::WorkspaceScanned(snap) => {
                self.loading = false;
                self.skill_diffs = CoreEngine::skill_diff_map(&snap.skills);
                let new_plan = WatchPlan::for_agents(&self.engine.paths, &snap.agents);
                if new_plan.recursive_dirs != self.watch_plan.recursive_dirs
                    || new_plan.shallow_dirs != self.watch_plan.shallow_dirs
                {
                    self.watch_plan = new_plan;
                    self.watch_generation = self.watch_generation.wrapping_add(1);
                }
                self.snapshot = snap;
                self.backups = self.engine.list_backups().unwrap_or_default();
                if let MainNav::Agent(aid) = &self.nav {
                    if !self.snapshot.agents.iter().any(|a| &a.id == aid) {
                        self.nav = MainNav::Matrix;
                        self.selected_skill_key = None;
                        self.selected_mcp_key = None;
                        self.batch_selected_paths.clear();
                    }
                }
                if let Some((aid, path)) = &self.selected_skill_key {
                    let exists = self
                        .snapshot
                        .skills
                        .iter()
                        .any(|sk| &sk.agent_id == aid && &sk.path == path);
                    if !exists {
                        self.selected_skill_key = None;
                        self.preview_items.clear();
                    } else {
                        let p = path.clone();
                        self.load_skill_preview(&p);
                    }
                }
                if let Some((aid, name)) = &self.selected_mcp_key {
                    let exists = self
                        .snapshot
                        .mcp_servers
                        .iter()
                        .any(|m| &m.agent_id == aid && &m.name == name);
                    if !exists {
                        self.selected_mcp_key = None;
                    }
                }
                Task::none()
            }
            Message::Refresh => {
                self.status_banner = None;
                self.trigger_rescan()
            }
            Message::DismissBanner => {
                self.status_banner = None;
                Task::none()
            }
            Message::SelectScope(scope) => {
                self.active_scope = scope;
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.batch_selected_paths.clear();
                self.preview_items.clear();
                self.trigger_rescan()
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
                self.active_scope = Scope::Project(path);
                self.selected_skill_key = None;
                self.batch_selected_paths.clear();
                self.trigger_rescan()
            }
            Message::ProjectFolderPicked(None) => Task::none(),
            Message::RemovePinnedProject(path) => {
                self.settings.pinned_projects.retain(|p| p != &path);
                self.persist_settings();
                if self.active_scope == Scope::Project(path) {
                    self.active_scope = Scope::Global;
                    return self.trigger_rescan();
                }
                Task::none()
            }
            Message::SelectNav(nav) => {
                self.nav = nav;
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.batch_selected_paths.clear();
                self.preview_items.clear();
                Task::none()
            }
            Message::SelectAgentTab(tab) => {
                self.agent_tab = tab;
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.batch_selected_paths.clear();
                self.preview_items.clear();
                Task::none()
            }
            Message::SelectMatrixTab(tab) => {
                self.matrix_tab = tab;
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
                self.selected_mcp_key = None;
                Task::none()
            }
            Message::CloseDetail => {
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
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
            // === Skills 开关 / 批量选中 / 跨 Agent 复制 / 删除 ===
            Message::ToggleSkill {
                agent_id,
                path,
                target_enabled,
            } => {
                let Some(skill) = self
                    .snapshot
                    .skills
                    .iter()
                    .find(|sk| sk.agent_id == agent_id && sk.path == path)
                    .cloned()
                else {
                    return Task::none();
                };
                match self.engine.toggle_skill(&skill, target_enabled) {
                    Ok(new_path) => {
                        if let Some((sel_aid, sel_path)) = &self.selected_skill_key {
                            if sel_aid == &agent_id && sel_path == &path {
                                self.selected_skill_key = Some((agent_id.clone(), new_path));
                            }
                        }
                        let verb = if target_enabled { "已启用" } else { "已禁用（已移入隔离仓）" };
                        self.status_banner =
                            Some((format!("{}: {}", verb, skill.display_name), false));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::ToggleSkillBatchSelect(path) => {
                if !self.batch_selected_paths.remove(&path) {
                    self.batch_selected_paths.insert(path);
                }
                Task::none()
            }
            Message::SelectAllVisibleSkills => {
                if let MainNav::Agent(aid) = &self.nav {
                    let paths: Vec<PathBuf> = self
                        .visible_skills_for_agent(aid)
                        .into_iter()
                        .map(|sk| sk.path.clone())
                        .collect();
                    for p in paths {
                        self.batch_selected_paths.insert(p);
                    }
                }
                Task::none()
            }
            Message::ClearSkillBatchSelect => {
                self.batch_selected_paths.clear();
                Task::none()
            }
            Message::OpenCopyModalForSkill(skill) => {
                self.active_modal = Some(ActiveModal::CopySkill(CopyModalState {
                    sources: vec![skill],
                    target_scope: self.active_scope.clone(),
                    selected_target_ids: HashSet::new(),
                }));
                Task::none()
            }
            Message::OpenBatchCopyModal => {
                let sources: Vec<SkillEntry> = self
                    .snapshot
                    .skills
                    .iter()
                    .filter(|sk| self.batch_selected_paths.contains(&sk.path))
                    .cloned()
                    .collect();
                if sources.is_empty() {
                    return Task::none();
                }
                self.active_modal = Some(ActiveModal::CopySkill(CopyModalState {
                    sources,
                    target_scope: self.active_scope.clone(),
                    selected_target_ids: HashSet::new(),
                }));
                Task::none()
            }
            Message::CopyModalScopeChanged(scope) => {
                if let Some(ActiveModal::CopySkill(m)) = &mut self.active_modal {
                    m.target_scope = scope;
                    m.selected_target_ids.clear();
                }
                Task::none()
            }
            Message::CopyModalToggleTarget(agent_id) => {
                if let Some(ActiveModal::CopySkill(m)) = &mut self.active_modal {
                    if !m.selected_target_ids.remove(&agent_id) {
                        m.selected_target_ids.insert(agent_id);
                    }
                }
                Task::none()
            }
            Message::CopyModalSelectAllTargets => {
                if let Some(ActiveModal::CopySkill(m)) = &mut self.active_modal {
                    let targets = self
                        .engine
                        .discover_detected_agents(&m.target_scope, &self.settings);
                    m.selected_target_ids = targets
                        .into_iter()
                        .filter(|a| a.supports_skills())
                        .filter(|a| {
                            !(m.sources.len() == 1
                                && m.target_scope == self.active_scope
                                && a.id == m.sources[0].agent_id
                                && !m.sources[0].origin.is_read_only())
                        })
                        .map(|a| a.id)
                        .collect();
                }
                Task::none()
            }
            Message::CopyModalClearTargets => {
                if let Some(ActiveModal::CopySkill(m)) = &mut self.active_modal {
                    m.selected_target_ids.clear();
                }
                Task::none()
            }
            Message::ExecuteCopyModal => {
                let Some(ActiveModal::CopySkill(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                self.batch_copy_stats = BatchCopyStats::default();
                self.pending_copy_queue.clear();
                for src in &modal.sources {
                    for target_id in &modal.selected_target_ids {
                        self.pending_copy_queue.push_back(PendingCopyJob {
                            source_dir: src.path.clone(),
                            dir_name: src.dir_name.clone(),
                            target_agent_id: target_id.clone(),
                            target_scope: modal.target_scope.clone(),
                        });
                    }
                }
                self.batch_selected_paths.clear();
                self.drain_copy_queue(None)
            }
            Message::MatrixQuickInstall {
                source_path,
                dir_name,
                target_agent_id,
            } => {
                self.batch_copy_stats = BatchCopyStats::default();
                self.pending_copy_queue.clear();
                self.pending_copy_queue.push_back(PendingCopyJob {
                    source_dir: source_path,
                    dir_name,
                    target_agent_id,
                    target_scope: self.active_scope.clone(),
                });
                self.drain_copy_queue(None)
            }
            Message::ResolveConflict(res) => {
                let Some(ActiveModal::Conflict(conflict)) = self.active_modal.take() else {
                    return Task::none();
                };
                self.pending_copy_queue.push_front(conflict.job);
                self.drain_copy_queue(Some(res))
            }
            Message::CancelCopyQueue => {
                self.active_modal = None;
                self.pending_copy_queue.clear();
                self.active_install_bundle = None;
                self.status_banner = Some(("已取消剩余复制任务".to_string(), false));
                self.trigger_rescan()
            }
            Message::OpenDeleteModal(skill) => {
                self.active_modal = Some(ActiveModal::DeleteSkill(DeleteModalState { skill }));
                Task::none()
            }
            Message::ConfirmDeleteSkill { permanent } => {
                let Some(ActiveModal::DeleteSkill(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                match self.engine.delete_skill(&modal.skill, permanent) {
                    Ok(()) => {
                        self.batch_selected_paths.remove(&modal.skill.path);
                        let msg = if matches!(modal.skill.origin, SkillOrigin::Symlink { .. }) {
                            format!("已移除符号链接: {}", modal.skill.display_name)
                        } else if permanent {
                            format!("已彻底删除: {}", modal.skill.display_name)
                        } else {
                            format!("已移入系统回收站: {}", modal.skill.display_name)
                        };
                        self.status_banner = Some((msg, false));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            // === 安装 / 新建 Skill ===
            Message::OpenInstallModal => {
                let mut defaults = HashSet::new();
                if let MainNav::Agent(aid) = &self.nav {
                    if self
                        .snapshot
                        .agents
                        .iter()
                        .any(|a| &a.id == aid && a.supports_skills())
                    {
                        defaults.insert(aid.clone());
                    }
                }
                if defaults.is_empty() {
                    if let Some(first) = self
                        .snapshot
                        .agents
                        .iter()
                        .find(|a| a.detected && a.supports_skills())
                    {
                        defaults.insert(first.id.clone());
                    }
                }
                self.active_modal = Some(ActiveModal::InstallSkill(InstallModalState {
                    tab: InstallTab::Local,
                    git_url: String::new(),
                    fetching: false,
                    staged_bundle: None,
                    selected_candidate_indices: HashSet::new(),
                    target_agent_ids: defaults,
                    tpl_dir_name: String::new(),
                    tpl_display_name: String::new(),
                    tpl_description: String::new(),
                    error: None,
                }));
                Task::none()
            }
            Message::InstallTabChanged(tab) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.tab = tab;
                    m.error = None;
                }
                Task::none()
            }
            Message::InstallPickLocalDir => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("选择包含 SKILL.md 的目录")
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::InstallLocalPicked,
            ),
            Message::InstallPickLocalZip => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("选择 ZIP 或 .skill 压缩包")
                        .add_filter("Skill Archive", &["zip", "skill"])
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::InstallLocalPicked,
            ),
            Message::InstallLocalPicked(Some(path)) => Task::perform(
                async move {
                    skills_manager_core::skills::inspect_local_source(&path)
                        .map(Arc::new)
                        .map_err(|e| e.to_string())
                },
                Message::InstallBundleReady,
            ),
            Message::InstallLocalPicked(None) => Task::none(),
            Message::InstallGitUrlChanged(url) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.git_url = url;
                    m.error = None;
                }
                Task::none()
            }
            Message::InstallFetchGit => {
                let url = match &mut self.active_modal {
                    Some(ActiveModal::InstallSkill(m)) => {
                        m.fetching = true;
                        m.error = None;
                        m.git_url.clone()
                    }
                    _ => return Task::none(),
                };
                Task::perform(
                    async move {
                        skills_manager_core::skills::fetch_git_source(&url)
                            .await
                            .map(Arc::new)
                            .map_err(|e| e.to_string())
                    },
                    Message::InstallBundleReady,
                )
            }
            Message::InstallBundleReady(res) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.fetching = false;
                    match res {
                        Ok(bundle) => {
                            let all_indices: HashSet<usize> =
                                (0..bundle.candidates.len()).collect();
                            m.staged_bundle = Some(bundle);
                            m.selected_candidate_indices = all_indices;
                            m.error = None;
                        }
                        Err(e) => {
                            m.error = Some(e);
                        }
                    }
                }
                Task::none()
            }
            Message::InstallToggleCandidate(idx) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    if !m.selected_candidate_indices.remove(&idx) {
                        m.selected_candidate_indices.insert(idx);
                    }
                }
                Task::none()
            }
            Message::InstallSelectAllCandidates => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    if let Some(bundle) = &m.staged_bundle {
                        m.selected_candidate_indices = (0..bundle.candidates.len()).collect();
                    }
                }
                Task::none()
            }
            Message::InstallClearCandidates => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.selected_candidate_indices.clear();
                }
                Task::none()
            }
            Message::InstallToggleTargetAgent(aid) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    if !m.target_agent_ids.remove(&aid) {
                        m.target_agent_ids.insert(aid);
                    }
                }
                Task::none()
            }
            Message::InstallSelectAllTargets => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.target_agent_ids = self
                        .snapshot
                        .agents
                        .iter()
                        .filter(|a| a.detected && a.supports_skills())
                        .map(|a| a.id.clone())
                        .collect();
                }
                Task::none()
            }
            Message::InstallClearTargets => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.target_agent_ids.clear();
                }
                Task::none()
            }
            Message::ExecuteInstallStaged => {
                let Some(ActiveModal::InstallSkill(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                let Some(bundle) = modal.staged_bundle else {
                    return Task::none();
                };
                self.batch_copy_stats = BatchCopyStats::default();
                self.pending_copy_queue.clear();
                for idx in 0..bundle.candidates.len() {
                    if !modal.selected_candidate_indices.contains(&idx) {
                        continue;
                    }
                    let cand = &bundle.candidates[idx];
                    for target_id in &modal.target_agent_ids {
                        self.pending_copy_queue.push_back(PendingCopyJob {
                            source_dir: cand.source_dir.clone(),
                            dir_name: cand.dir_name.clone(),
                            target_agent_id: target_id.clone(),
                            target_scope: self.active_scope.clone(),
                        });
                    }
                }
                self.active_install_bundle = Some(bundle);
                self.drain_copy_queue(None)
            }
            Message::InstallTplDirChanged(v) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.tpl_dir_name = v;
                    m.error = None;
                }
                Task::none()
            }
            Message::InstallTplNameChanged(v) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.tpl_display_name = v;
                }
                Task::none()
            }
            Message::InstallTplDescChanged(v) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.tpl_description = v;
                }
                Task::none()
            }
            Message::ExecuteCreateTemplate => {
                let Some(ActiveModal::InstallSkill(modal)) = &mut self.active_modal else {
                    return Task::none();
                };
                let mut created = 0usize;
                let mut first_err: Option<String> = None;
                for aid in &modal.target_agent_ids {
                    if let Some(agent) = self.snapshot.agents.iter().find(|a| &a.id == aid) {
                        match self.engine.create_skill_template(
                            agent,
                            &modal.tpl_dir_name,
                            &modal.tpl_display_name,
                            &modal.tpl_description,
                        ) {
                            Ok(_) => created += 1,
                            Err(e) => {
                                if first_err.is_none() {
                                    first_err = Some(e.to_string());
                                }
                            }
                        }
                    }
                }
                if let Some(err) = first_err {
                    if created == 0 {
                        modal.error = Some(err);
                        return Task::none();
                    }
                    self.status_banner =
                        Some((format!("已创建 {created} 份，部分失败: {err}"), true));
                } else {
                    self.status_banner = Some((format!("已在 {created} 个 Agent 中创建模板 Skill"), false));
                }
                self.active_modal = None;
                self.trigger_rescan()
            }
            // === 自定义 Agent 弹窗 ===
            Message::OpenCustomAgentModal => {
                self.active_modal = Some(ActiveModal::CustomAgent(CustomAgentForm::default()));
                Task::none()
            }
            Message::CloseModal => {
                self.active_modal = None;
                Task::none()
            }
            Message::CustomIdChanged(v) => {
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                    f.id = v;
                    f.error = None;
                }
                Task::none()
            }
            Message::CustomNameChanged(v) => {
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                    f.name = v;
                    f.error = None;
                }
                Task::none()
            }
            Message::CustomTagChanged(v) => {
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                    f.short_tag = v.chars().take(3).collect::<String>().to_ascii_uppercase();
                }
                Task::none()
            }
            Message::CustomSkillsDirChanged(v) => {
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                    f.skills_dir = v;
                }
                Task::none()
            }
            Message::CustomMcpPathChanged(v) => {
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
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
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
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
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                    f.mcp_config_path = path.display().to_string();
                }
                Task::none()
            }
            Message::CustomMcpFilePicked(None) => Task::none(),
            Message::CycleCustomMcpFormat => {
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                    f.mcp_format_idx = (f.mcp_format_idx + 1) % 4;
                }
                Task::none()
            }
            Message::CycleCustomMcpToggle => {
                if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                    f.mcp_toggle_idx = (f.mcp_toggle_idx + 1) % 3;
                }
                Task::none()
            }
            Message::SaveCustomAgent => {
                let form = match &self.active_modal {
                    Some(ActiveModal::CustomAgent(f)) => f.clone(),
                    _ => return Task::none(),
                };
                let id = form.id.trim().to_ascii_lowercase();
                let name = form.name.trim().to_string();
                if id.is_empty() || name.is_empty() {
                    if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                        f.error = Some("ID 与名称不能为空".to_string());
                    }
                    return Task::none();
                }
                let skills_dir = (!form.skills_dir.trim().is_empty())
                    .then(|| PathBuf::from(form.skills_dir.trim()));
                let mcp_config_path = (!form.mcp_config_path.trim().is_empty())
                    .then(|| PathBuf::from(form.mcp_config_path.trim()));
                if skills_dir.is_none() && mcp_config_path.is_none() {
                    if let Some(ActiveModal::CustomAgent(f)) = &mut self.active_modal {
                        f.error =
                            Some("请至少填写 Skills 目录或 MCP 配置文件路径之一".to_string());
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
                self.active_modal = None;
                self.nav = MainNav::Agent(id);
                self.trigger_rescan()
            }
            Message::DeleteCustomAgent(agent_id) => {
                self.settings.custom_agents.retain(|a| a.id != agent_id);
                self.persist_settings();
                self.nav = MainNav::Matrix;
                self.trigger_rescan()
            }
            // === MCP 管理与协议探活 ===
            Message::ToggleMaskSecrets => {
                self.settings.mask_secrets = !self.settings.mask_secrets;
                self.persist_settings();
                Task::none()
            }
            Message::SelectMcp(agent_id, name) => {
                self.selected_mcp_key = Some((agent_id, name));
                self.selected_skill_key = None;
                self.preview_items.clear();
                Task::none()
            }
            Message::ToggleMcp {
                agent_id,
                server_name,
                target_enabled,
            } => {
                let Some(agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == agent_id)
                    .cloned()
                else {
                    return Task::none();
                };
                match self.engine.toggle_mcp_server(
                    &self.settings,
                    &agent,
                    &self.active_scope,
                    &server_name,
                    target_enabled,
                ) {
                    Ok(()) => {
                        let verb = if target_enabled { "已启用 MCP" } else { "已禁用 MCP" };
                        self.status_banner = Some((format!("{verb}: {server_name}"), false));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::DeleteMcp {
                agent_id,
                server_name,
            } => {
                let Some(agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == agent_id)
                    .cloned()
                else {
                    return Task::none();
                };
                match self.engine.delete_mcp_server(
                    &self.settings,
                    &agent,
                    &self.active_scope,
                    &server_name,
                ) {
                    Ok(()) => {
                        self.status_banner =
                            Some((format!("已删除 MCP（已自动备份原配置）: {server_name}"), false));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::ProbeMcp(entry) => {
                let key = (entry.agent_id.clone(), entry.name.clone());
                self.probing_mcps.insert(key.clone());
                self.selected_mcp_key = Some(key);
                self.selected_skill_key = None;
                Task::perform(
                    async move { skills_manager_core::mcp::probe_mcp_server(&entry).await },
                    Message::McpProbeFinished,
                )
            }
            Message::McpProbeFinished(result) => {
                let key = (result.agent_id.clone(), result.server_name.clone());
                self.probing_mcps.remove(&key);
                let msg = if result.ok {
                    format!(
                        "探测成功 {}: 发现 {} 个 Tools ({}ms)",
                        result.server_name,
                        result.tools.len(),
                        result.latency_ms
                    )
                } else if result.auth_required {
                    format!("探测 {}: 服务端需要 OAuth / Token 鉴权", result.server_name)
                } else {
                    format!(
                        "探测失败 {}: {}",
                        result.server_name,
                        result.error_message.as_deref().unwrap_or("未知错误")
                    )
                };
                let is_err = !result.ok && !result.auth_required;
                self.probe_results.insert(key, result);
                self.status_banner = Some((msg, is_err));
                Task::none()
            }
            Message::OpenMcpAddModal(agent_id) => {
                self.active_modal = Some(ActiveModal::McpEditor(McpEditorModalState {
                    agent_id,
                    editing_existing: false,
                    original_name: None,
                    existing_extra: BTreeMap::new(),
                    existing_enabled: true,
                    existing_stashed: false,
                    tab: McpEditorTab::Form,
                    name: String::new(),
                    transport_kind: McpTransportKind::Stdio,
                    command: "npx".to_string(),
                    args: String::new(),
                    cwd: String::new(),
                    url: String::new(),
                    kv_editor: text_editor::Content::new(),
                    snippet_editor: text_editor::Content::new(),
                    error: None,
                }));
                Task::none()
            }
            Message::OpenMcpEditModal(entry) => {
                let (transport_kind, command, args, cwd, url, kv_lines) = match &entry.transport {
                    McpTransport::Stdio {
                        command,
                        args,
                        env,
                        cwd,
                    } => {
                        let kv = env
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        (
                            McpTransportKind::Stdio,
                            command.clone(),
                            args.join(" "),
                            cwd.clone().unwrap_or_default(),
                            String::new(),
                            kv,
                        )
                    }
                    McpTransport::Http { url, headers } => {
                        let kv = headers
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        (
                            McpTransportKind::Http,
                            String::new(),
                            String::new(),
                            String::new(),
                            url.clone(),
                            kv,
                        )
                    }
                    McpTransport::Sse { url, headers } => {
                        let kv = headers
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join("\n");
                        (
                            McpTransportKind::Sse,
                            String::new(),
                            String::new(),
                            String::new(),
                            url.clone(),
                            kv,
                        )
                    }
                };
                self.active_modal = Some(ActiveModal::McpEditor(McpEditorModalState {
                    agent_id: entry.agent_id.clone(),
                    editing_existing: true,
                    original_name: Some(entry.name.clone()),
                    existing_extra: entry.extra_fields,
                    existing_enabled: entry.enabled,
                    existing_stashed: entry.disabled_via_stash,
                    tab: McpEditorTab::Form,
                    name: entry.name,
                    transport_kind,
                    command,
                    args,
                    cwd,
                    url,
                    kv_editor: text_editor::Content::with_text(&kv_lines),
                    snippet_editor: text_editor::Content::new(),
                    error: None,
                }));
                Task::none()
            }
            Message::McpEditorTabChanged(tab) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.tab = tab;
                    m.error = None;
                }
                Task::none()
            }
            Message::McpFormNameChanged(v) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.name = v;
                    m.error = None;
                }
                Task::none()
            }
            Message::McpFormTransportChanged(kind) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.transport_kind = kind;
                    m.error = None;
                }
                Task::none()
            }
            Message::McpFormCommandChanged(v) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.command = v;
                    m.error = None;
                }
                Task::none()
            }
            Message::McpFormArgsChanged(v) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.args = v;
                }
                Task::none()
            }
            Message::McpFormCwdChanged(v) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.cwd = v;
                }
                Task::none()
            }
            Message::McpFormUrlChanged(v) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.url = v;
                    m.error = None;
                }
                Task::none()
            }
            Message::McpFormKvAction(action) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.kv_editor.perform(action);
                }
                Task::none()
            }
            Message::McpSnippetAction(action) => {
                if let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal {
                    m.snippet_editor.perform(action);
                    m.error = None;
                }
                Task::none()
            }
            Message::SaveMcpForm => {
                let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal else {
                    return Task::none();
                };
                let name = m.name.trim().to_string();
                if name.is_empty() {
                    m.error = Some("服务名称不能为空".to_string());
                    return Task::none();
                }
                let kv = parse_kv_lines(&m.kv_editor.text());
                let transport = match m.transport_kind {
                    McpTransportKind::Stdio => {
                        if m.command.trim().is_empty() {
                            m.error = Some("stdio 模式必须填写启动命令".to_string());
                            return Task::none();
                        }
                        let args: Vec<String> = m
                            .args
                            .split_whitespace()
                            .map(|s| s.to_string())
                            .collect();
                        let cwd = (!m.cwd.trim().is_empty()).then(|| m.cwd.trim().to_string());
                        McpTransport::Stdio {
                            command: m.command.trim().to_string(),
                            args,
                            env: kv,
                            cwd,
                        }
                    }
                    McpTransportKind::Http => {
                        if m.url.trim().is_empty() {
                            m.error = Some("HTTP 模式必须填写 URL".to_string());
                            return Task::none();
                        }
                        McpTransport::Http {
                            url: m.url.trim().to_string(),
                            headers: kv,
                        }
                    }
                    McpTransportKind::Sse => {
                        if m.url.trim().is_empty() {
                            m.error = Some("SSE 模式必须填写 URL".to_string());
                            return Task::none();
                        }
                        McpTransport::Sse {
                            url: m.url.trim().to_string(),
                            headers: kv,
                        }
                    }
                };

                let Some(agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == m.agent_id)
                    .cloned()
                else {
                    m.error = Some("未找到目标 Agent".to_string());
                    return Task::none();
                };

                // 若改名，先删除旧名条目
                if let Some(old_name) = &m.original_name {
                    if old_name != &name {
                        let _ = self.engine.delete_mcp_server(
                            &self.settings,
                            &agent,
                            &self.active_scope,
                            old_name,
                        );
                    }
                }

                let entry = McpServerEntry {
                    name: name.clone(),
                    agent_id: agent.id.clone(),
                    scope: self.active_scope.clone(),
                    transport,
                    enabled: m.existing_enabled,
                    disabled_via_stash: m.existing_stashed,
                    extra_fields: m.existing_extra.clone(),
                    config_path: agent.mcp_config_path.clone().unwrap_or_default(),
                };

                match self
                    .engine
                    .upsert_mcp_server(&self.settings, &agent, &self.active_scope, entry)
                {
                    Ok(()) => {
                        self.active_modal = None;
                        self.status_banner = Some((format!("已保存 MCP 服务: {name}"), false));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        m.error = Some(e.to_string());
                        Task::none()
                    }
                }
            }
            Message::ImportMcpSnippet => {
                let Some(ActiveModal::McpEditor(m)) = &mut self.active_modal else {
                    return Task::none();
                };
                let snippet = m.snippet_editor.text();
                let fallback = (!m.name.trim().is_empty()).then_some(m.name.trim());
                let parsed = match skills_manager_core::mcp::parse_mcp_snippet(&snippet, fallback) {
                    Ok(v) => v,
                    Err(e) => {
                        m.error = Some(e.to_string());
                        return Task::none();
                    }
                };
                let Some(agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == m.agent_id)
                    .cloned()
                else {
                    m.error = Some("未找到目标 Agent".to_string());
                    return Task::none();
                };

                let mut imported = 0usize;
                for (name, transport, extra) in parsed {
                    let entry = McpServerEntry {
                        name,
                        agent_id: agent.id.clone(),
                        scope: self.active_scope.clone(),
                        transport,
                        enabled: true,
                        disabled_via_stash: false,
                        extra_fields: extra,
                        config_path: agent.mcp_config_path.clone().unwrap_or_default(),
                    };
                    if let Err(e) = self.engine.upsert_mcp_server(
                        &self.settings,
                        &agent,
                        &self.active_scope,
                        entry,
                    ) {
                        m.error = Some(e.to_string());
                        return Task::none();
                    }
                    imported += 1;
                }
                self.active_modal = None;
                self.status_banner = Some((
                    format!("已成功导入 {} 个 MCP 服务至 {}", imported, agent.name),
                    false,
                ));
                self.trigger_rescan()
            }
            Message::OpenCopyMcpModal(source) => {
                self.active_modal = Some(ActiveModal::CopyMcp(CopyMcpModalState {
                    source,
                    target_scope: self.active_scope.clone(),
                    selected_target_ids: HashSet::new(),
                    overwrite: true,
                }));
                Task::none()
            }
            Message::CopyMcpScopeChanged(scope) => {
                if let Some(ActiveModal::CopyMcp(m)) = &mut self.active_modal {
                    m.target_scope = scope;
                    m.selected_target_ids.clear();
                }
                Task::none()
            }
            Message::CopyMcpToggleTarget(aid) => {
                if let Some(ActiveModal::CopyMcp(m)) = &mut self.active_modal {
                    if !m.selected_target_ids.remove(&aid) {
                        m.selected_target_ids.insert(aid);
                    }
                }
                Task::none()
            }
            Message::CopyMcpSelectAllTargets => {
                if let Some(ActiveModal::CopyMcp(m)) = &mut self.active_modal {
                    let targets = self
                        .engine
                        .discover_detected_agents(&m.target_scope, &self.settings);
                    m.selected_target_ids = targets
                        .into_iter()
                        .filter(|a| a.supports_mcp())
                        .filter(|a| {
                            !(m.target_scope == self.active_scope && a.id == m.source.agent_id)
                        })
                        .map(|a| a.id)
                        .collect();
                }
                Task::none()
            }
            Message::CopyMcpClearTargets => {
                if let Some(ActiveModal::CopyMcp(m)) = &mut self.active_modal {
                    m.selected_target_ids.clear();
                }
                Task::none()
            }
            Message::CopyMcpToggleOverwrite => {
                if let Some(ActiveModal::CopyMcp(m)) = &mut self.active_modal {
                    m.overwrite = !m.overwrite;
                }
                Task::none()
            }
            Message::ExecuteCopyMcpModal => {
                let Some(ActiveModal::CopyMcp(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                let target_agents = self
                    .engine
                    .discover_agents(&modal.target_scope, &self.settings);
                let mut copied = 0usize;
                let mut skipped = 0usize;
                let mut first_err: Option<String> = None;

                for tid in &modal.selected_target_ids {
                    if let Some(target_agent) = target_agents.iter().find(|a| &a.id == tid) {
                        match self.engine.copy_mcp_to_agent(
                            &self.settings,
                            &modal.source,
                            target_agent,
                            &modal.target_scope,
                            modal.overwrite,
                        ) {
                            Ok(true) => copied += 1,
                            Ok(false) => skipped += 1,
                            Err(e) => {
                                if first_err.is_none() {
                                    first_err = Some(e.to_string());
                                }
                            }
                        }
                    }
                }
                let is_err = first_err.is_some();
                let mut summary = format!("MCP '{}' 已复制转译 {} 处", modal.source.name, copied);
                if skipped > 0 {
                    summary.push_str(&format!(" · 跳过 {skipped}"));
                }
                if let Some(err) = first_err {
                    summary.push_str(&format!(" · 错误: {err}"));
                }
                self.status_banner = Some((summary, is_err));
                self.trigger_rescan()
            }
            Message::MatrixQuickCopyMcp {
                source,
                target_agent_id,
            } => {
                let Some(target_agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == target_agent_id)
                    .cloned()
                else {
                    return Task::none();
                };
                match self.engine.copy_mcp_to_agent(
                    &self.settings,
                    &source,
                    &target_agent,
                    &self.active_scope,
                    false,
                ) {
                    Ok(true) => {
                        self.status_banner = Some((
                            format!(
                                "已将 MCP '{}' 自动转译并安装至 {} ({})",
                                source.name,
                                target_agent.name,
                                target_agent.mcp_format.label()
                            ),
                            false,
                        ));
                        self.trigger_rescan()
                    }
                    Ok(false) => {
                        self.status_banner = Some((
                            format!("{} 已存在同名 MCP '{}'", target_agent.name, source.name),
                            false,
                        ));
                        Task::none()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            // === 快照回滚与文件监听 ===
            Message::ReloadBackups => {
                self.backups = self.engine.list_backups().unwrap_or_default();
                Task::none()
            }
            Message::RestoreBackup(backup_id) => {
                match self.engine.restore_backup(&self.settings, &backup_id) {
                    Ok(entry) => {
                        self.status_banner = Some((
                            format!("已回滚快照 '{}' 至 {}", entry.description, entry.original_path.display()),
                            false,
                        ));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::DeleteBackup(backup_id) => {
                if let Err(e) = self.engine.delete_backup(&backup_id) {
                    self.status_banner = Some((e.to_string(), true));
                } else {
                    self.backups = self.engine.list_backups().unwrap_or_default();
                }
                Task::none()
            }
            Message::SetMaxBackups(limit) => {
                self.settings.max_backups = limit;
                self.persist_settings();
                Task::none()
            }
            Message::ToggleWatcher => {
                self.watcher_enabled = !self.watcher_enabled;
                self.watch_generation = self.watch_generation.wrapping_add(1);
                Task::none()
            }
            Message::ExternalFilesChanged => {
                // 抑制本应用自身刚落盘触发的短暂回声事件
                if let Some(ts) = self.last_internal_write {
                    if ts.elapsed() < Duration::from_millis(1400) {
                        return Task::none();
                    }
                }
                self.trigger_quiet_rescan()
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let tokens = UiTokens::resolve(self.settings.theme);
        let s = Strings::for_lang(self.settings.language);

        let sidebar = self.view_sidebar(tokens, s);
        let content = match &self.active_modal {
            Some(ActiveModal::CustomAgent(form)) => modals::view_custom_agent_modal(tokens, s, form),
            Some(ActiveModal::CopySkill(modal)) => modals::view_copy_modal(self, tokens, s, modal),
            Some(ActiveModal::Conflict(conflict)) => {
                modals::view_conflict_modal(tokens, s, conflict)
            }
            Some(ActiveModal::DeleteSkill(modal)) => modals::view_delete_modal(tokens, s, modal),
            Some(ActiveModal::InstallSkill(modal)) => {
                modals::view_install_modal(self, tokens, s, modal)
            }
            Some(ActiveModal::McpEditor(modal)) => mcp::view_mcp_editor_modal(tokens, s, modal),
            Some(ActiveModal::CopyMcp(modal)) => mcp::view_copy_mcp_modal(self, tokens, s, modal),
            None => self.view_main_area(tokens, s),
        };

        let mut layout = row![sidebar, content]
            .width(Length::Fill)
            .height(Length::Fill);

        if self.active_modal.is_none() {
            if let Some(detail) = self.view_detail_drawer(tokens, s) {
                layout = layout.push(detail);
            } else if let Some(mcp_detail) = mcp::view_mcp_detail_drawer(self, tokens, s) {
                layout = layout.push(mcp_detail);
            }
        }

        container(layout)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_sidebar<'a>(&'a self, tokens: UiTokens, s: Strings) -> Element<'a, Message> {
        let detected_count = self.snapshot.agents.iter().filter(|a| a.detected).count();
        let total_skills = self.snapshot.skills.len();
        let total_mcp = self.snapshot.mcp_servers.len();

        let header = row![
            app_logo_image(34.0),
            column![
                text("Skills Manager")
                    .size(15)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                mono_text(format!("{detected_count} Agents · {total_skills}S · {total_mcp}M"))
                    .size(10)
                    .color(tokens.text_muted),
            ]
            .spacing(2),
            Space::with_width(Length::Fill),
            tooltip(
                button(ui_icon(UiIcon::Refresh, 14.0, tokens.text_secondary))
                    .style(subtle_button_style(tokens, false))
                    .padding([6, 7])
                    .on_press(Message::Refresh),
                container(text(s.refresh).size(11).color(tokens.text_primary))
                    .padding([4, 8])
                    .style(surface_card_style(tokens, false)),
                tooltip::Position::Bottom,
            ),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let mut scope_col = column![
            section_eyebrow(s.section_scope, tokens),
            row![
                button(
                    row![
                        container(ui_icon(
                            UiIcon::Globe,
                            14.0,
                            if self.active_scope == Scope::Global {
                                tokens.text_primary
                            } else {
                                tokens.text_muted
                            }
                        ))
                        .width(Length::Fixed(18.0))
                        .height(Length::Fixed(18.0))
                        .center_x(Length::Fixed(18.0))
                        .center_y(Length::Fixed(18.0)),
                        text(s.scope_global).size(12),
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([6, 10])
                .style(nav_button_style(tokens, self.active_scope == Scope::Global))
                .on_press(Message::SelectScope(Scope::Global)),
                button(
                    row![
                        ui_icon(UiIcon::Plus, 12.0, tokens.text_secondary),
                        text(s.add_project.trim_start_matches("+ ")).size(11),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([6, 9])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::PickProjectFolder),
            ]
            .spacing(6),
        ]
        .spacing(6);

        for proj in &self.settings.pinned_projects {
            let scope = Scope::Project(proj.clone());
            let active = self.active_scope == scope;
            let label = scope.display_label();
            scope_col = scope_col.push(
                row![
                    button(
                        row![
                            container(ui_icon(
                                UiIcon::Folder,
                                14.0,
                                if active {
                                    tokens.text_primary
                                } else {
                                    tokens.text_muted
                                }
                            ))
                            .width(Length::Fixed(18.0))
                            .height(Length::Fixed(18.0))
                            .center_x(Length::Fixed(18.0))
                            .center_y(Length::Fixed(18.0)),
                            ui_text(label).size(12),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([5, 10])
                    .style(nav_button_style(tokens, active))
                    .on_press(Message::SelectScope(scope)),
                    tooltip(
                        button(ui_icon(UiIcon::X, 11.0, tokens.text_muted))
                            .padding([5, 6])
                            .style(ghost_action_button_style(tokens))
                            .on_press(Message::RemovePinnedProject(proj.clone())),
                        container(text(s.remove_project).size(11).color(tokens.text_primary))
                            .padding([4, 8])
                            .style(surface_card_style(tokens, false)),
                        tooltip::Position::Right,
                    ),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            );
        }

        let matrix_btn = button(
            row![
                container(ui_icon(
                    UiIcon::Grid,
                    15.0,
                    if self.nav == MainNav::Matrix {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    }
                ))
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0))
                .center_x(Length::Fixed(18.0))
                .center_y(Length::Fixed(18.0)),
                text(s.nav_matrix)
                    .size(13)
                    .font(if self.nav == MainNav::Matrix {
                        FONT_UI_BOLD
                    } else {
                        FONT_UI
                    }),
            ]
            .spacing(9)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([7, 10])
        .style(nav_button_style(tokens, self.nav == MainNav::Matrix))
        .on_press(Message::SelectNav(MainNav::Matrix));

        let mut backups_row = row![
            container(ui_icon(
                UiIcon::History,
                15.0,
                if self.nav == MainNav::Backups {
                    tokens.text_primary
                } else {
                    tokens.text_muted
                }
            ))
            .width(Length::Fixed(18.0))
            .height(Length::Fixed(18.0))
            .center_x(Length::Fixed(18.0))
            .center_y(Length::Fixed(18.0)),
            text(s.nav_backups)
                .size(13)
                .font(if self.nav == MainNav::Backups {
                    FONT_UI_BOLD
                } else {
                    FONT_UI
                }),
            Space::with_width(Length::Fill),
        ]
        .spacing(9)
        .align_y(Alignment::Center);

        if !self.backups.is_empty() {
            backups_row = backups_row.push(
                container(
                    mono_text(self.backups.len().to_string())
                        .size(10)
                        .color(tokens.text_muted),
                )
                .padding([1, 6])
                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
            );
        }

        let backups_btn = button(backups_row)
            .width(Length::Fill)
            .padding([7, 10])
            .style(nav_button_style(tokens, self.nav == MainNav::Backups))
            .on_press(Message::SelectNav(MainNav::Backups));

        let mut agents_list = column![].spacing(3);
        let visible_agents: Vec<_> = self
            .snapshot
            .agents
            .iter()
            .filter(|a| a.detected)
            .collect();

        if visible_agents.is_empty() && !self.loading {
            agents_list = agents_list.push(text(s.empty_agents).size(12).color(tokens.text_muted));
        } else {
            for agent in visible_agents {
                let skill_count = self
                    .snapshot
                    .skills
                    .iter()
                    .filter(|sk| sk.agent_id == agent.id)
                    .count();
                let mcp_count = self
                    .snapshot
                    .mcp_servers
                    .iter()
                    .filter(|m| m.agent_id == agent.id)
                    .count();
                let active = matches!(&self.nav, MainNav::Agent(id) if id == &agent.id);

                let mut label_row = row![
                    agent_brand_badge(&agent.id, tokens, 18.0, false),
                    ui_text(&agent.name)
                        .size(13)
                        .font(if active { FONT_UI_BOLD } else { FONT_UI })
                        .color(if active {
                            tokens.text_primary
                        } else {
                            tokens.text_secondary
                        }),
                    Space::with_width(Length::Fill),
                ]
                .spacing(9)
                .align_y(Alignment::Center);

                if skill_count > 0 || mcp_count > 0 {
                    let count_str = if mcp_count > 0 && skill_count > 0 {
                        format!("{skill_count} · {mcp_count}M")
                    } else if mcp_count > 0 {
                        format!("{mcp_count}M")
                    } else {
                        skill_count.to_string()
                    };
                    label_row = label_row.push(
                        container(
                            mono_text(count_str)
                                .size(10)
                                .color(if active {
                                    tokens.text_secondary
                                } else {
                                    tokens.text_muted
                                }),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(
                            if active {
                                tokens.bg_surface
                            } else {
                                tokens.bg_recessed
                            },
                            tokens.border_strong,
                        )),
                    );
                }

                agents_list = agents_list.push(
                    button(label_row)
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(nav_button_style(tokens, active))
                        .on_press(Message::SelectNav(MainNav::Agent(agent.id.clone()))),
                );
            }
        }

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
            divider(tokens),
            button(
                row![
                    ui_icon(UiIcon::Plus, 13.0, tokens.text_secondary),
                    text(s.add_custom_agent.trim_start_matches("+ ")).size(12),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenCustomAgentModal),
            row![
                button(ui_text(lang_label).size(11))
                    .padding([5, 9])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::ToggleLanguage),
                button(
                    row![
                        ui_icon(UiIcon::Sun, 12.0, tokens.text_secondary),
                        text(theme_label).size(11),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([5, 9])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::CycleTheme),
            ]
            .spacing(6),
        ]
        .spacing(8);

        let body = column![
            header,
            divider(tokens),
            scope_col,
            divider(tokens),
            section_eyebrow(s.section_workspace, tokens),
            matrix_btn,
            backups_btn,
            divider(tokens),
            row![
                section_eyebrow(s.nav_agents, tokens),
                Space::with_width(Length::Fill),
                container(
                    mono_text(detected_count.to_string())
                        .size(10)
                        .color(tokens.text_muted),
                )
                .padding([1, 7])
                .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
            ]
            .align_y(Alignment::Center),
            scrollable(agents_list)
                .style(thin_scrollable_style(tokens))
                .height(Length::Fill),
            footer,
        ]
        .spacing(9)
        .padding(14)
        .height(Length::Fill);

        container(body)
            .width(Length::Fixed(278.0))
            .height(Length::Fill)
            .style(sidebar_style(tokens))
            .into()
    }

    fn view_main_area<'a>(&'a self, tokens: UiTokens, s: Strings) -> Element<'a, Message> {
        if self.loading {
            return container(
                column![
                    app_logo_image(56.0),
                    text(s.loading).size(14).color(tokens.text_muted),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
        }

        let mut root = column![].spacing(12).padding(18).height(Length::Fill);

        if let Some((banner, is_err)) = &self.status_banner {
            let (fg, bg) = if *is_err {
                (tokens.danger, tokens.danger_soft)
            } else {
                (tokens.success, tokens.success_soft)
            };
            root = root.push(
                container(
                    row![
                        ui_text(banner).size(12).color(fg),
                        Space::with_width(Length::Fill),
                        button(ui_icon(UiIcon::X, 11.0, fg))
                            .padding([4, 6])
                            .style(ghost_action_button_style(tokens))
                            .on_press(Message::DismissBanner),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .width(Length::Fill)
                .style(badge_style(bg, fg)),
            );
        }

        match &self.nav {
            MainNav::Matrix => {
                root = root.push(matrix::view_matrix(self, tokens, s));
            }
            MainNav::Backups => {
                root = root.push(backups::view_backups(self, tokens, s));
            }
            MainNav::Agent(agent_id) => {
                if let Some(agent) = self.snapshot.agents.iter().find(|a| &a.id == agent_id) {
                    let agent_skills_cnt = self
                        .snapshot
                        .skills
                        .iter()
                        .filter(|sk| sk.agent_id == agent.id)
                        .count();
                    let agent_mcp_cnt = self
                        .snapshot
                        .mcp_servers
                        .iter()
                        .filter(|m| m.agent_id == agent.id)
                        .count();
                    let mut badges_row = row![
                        ui_text(&agent.name)
                            .size(20)
                            .font(FONT_UI_BOLD)
                            .color(tokens.text_primary),
                        kpi_chip(
                            agent_skills_cnt.to_string(),
                            "Skills",
                            tokens.text_primary,
                            tokens,
                        ),
                        kpi_chip(
                            agent_mcp_cnt.to_string(),
                            "MCP",
                            tokens.text_primary,
                            tokens,
                        ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);

                    if !agent.builtin {
                        badges_row = badges_row.push(
                            container(text(s.badge_custom).size(10).color(tokens.text_secondary))
                                .padding([2, 7])
                                .style(pill_badge_style(tokens.bg_elevated, tokens.border_strong)),
                        );
                    }

                    let path_hint = agent
                        .primary_skills_dir
                        .as_ref()
                        .map(|p| format!("Skills  {}", p.display()))
                        .unwrap_or_else(|| "Skills  —".to_string());
                    let mcp_hint = agent
                        .mcp_config_path
                        .as_ref()
                        .map(|p| format!("MCP ({})  {}", agent.mcp_format.label(), p.display()))
                        .unwrap_or_else(|| "MCP  —".to_string());

                    let mut header_actions = row![].spacing(8).align_y(Alignment::Center);
                    if agent.supports_skills() {
                        header_actions = header_actions.push(
                            button(
                                row![
                                    ui_icon(UiIcon::Plus, 13.0, tokens.primary_fg),
                                    text(s.btn_install_skill.trim_start_matches("+ "))
                                        .size(12)
                                        .font(FONT_UI_BOLD),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                            )
                            .padding([8, 15])
                            .style(primary_button_style(tokens))
                            .on_press(Message::OpenInstallModal),
                        );
                    }
                    if let Some(dir) = &agent.primary_skills_dir {
                        header_actions = header_actions.push(
                            button(
                                row![
                                    ui_icon(UiIcon::External, 13.0, tokens.text_secondary),
                                    text(s.detail_open_dir).size(12),
                                ]
                                .spacing(5)
                                .align_y(Alignment::Center),
                            )
                            .padding([8, 12])
                            .style(subtle_button_style(tokens, false))
                            .on_press(Message::OpenPath(dir.clone())),
                        );
                    }
                    if !agent.builtin {
                        header_actions = header_actions.push(
                            button(text(s.delete_custom_agent).size(12))
                                .padding([8, 12])
                                .style(danger_button_style(tokens))
                                .on_press(Message::DeleteCustomAgent(agent.id.clone())),
                        );
                    }

                    let hero_card = container(
                        row![
                            agent_brand_badge(&agent.id, tokens, 36.0, false),
                            column![
                                badges_row,
                                mono_text(format!("{path_hint}   ·   {mcp_hint}"))
                                    .size(10)
                                    .color(tokens.text_muted),
                            ]
                            .spacing(5)
                            .width(Length::Fill),
                            header_actions,
                        ]
                        .spacing(14)
                        .align_y(Alignment::Center),
                    )
                    .padding([16, 20])
                    .width(Length::Fill)
                    .style(hero_panel_style(tokens));

                    root = root.push(hero_card);

                    let search_ph = match self.agent_tab {
                        AgentTab::Skills => s.search_placeholder,
                        AgentTab::Mcp => s.mcp_search_placeholder,
                    };
                    let seg_tabs = container(
                        row![
                            button(
                                text(format!("{} ({agent_skills_cnt})", s.tab_skills))
                                    .size(12)
                                    .font(FONT_UI_BOLD)
                            )
                            .padding([6, 15])
                            .style(segmented_button_style(
                                tokens,
                                self.agent_tab == AgentTab::Skills
                            ))
                            .on_press(Message::SelectAgentTab(AgentTab::Skills)),
                            button(
                                text(format!("{} ({agent_mcp_cnt})", s.tab_mcp))
                                    .size(12)
                                    .font(FONT_UI_BOLD)
                            )
                            .padding([6, 15])
                            .style(segmented_button_style(
                                tokens,
                                self.agent_tab == AgentTab::Mcp
                            ))
                            .on_press(Message::SelectAgentTab(AgentTab::Mcp)),
                        ]
                        .spacing(4),
                    )
                    .padding(3)
                    .style(recessed_track_style(tokens));

                    let tabs_row = row![
                        seg_tabs,
                        Space::with_width(Length::Fixed(8.0)),
                        text_input(search_ph, &self.search_query)
                            .on_input(Message::SearchChanged)
                            .style(modern_input_style(tokens))
                            .padding([8, 12])
                            .size(13)
                            .width(Length::Fill),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);

                    root = root.push(tabs_row);

                    match self.agent_tab {
                        AgentTab::Skills => {
                            let visible_skills = self.visible_skills_for_agent(&agent.id);
                            let visible_total = visible_skills.len();
                            let selected_visible = visible_skills
                                .iter()
                                .filter(|sk| self.batch_selected_paths.contains(&sk.path))
                                .count();

                            let filter_seg = container(
                                row![
                                    button(text(s.filter_all).size(11))
                                        .padding([5, 11])
                                        .style(segmented_button_style(
                                            tokens,
                                            self.skill_filter == SkillFilter::All
                                        ))
                                        .on_press(Message::FilterChanged(SkillFilter::All)),
                                    button(text(s.filter_enabled).size(11))
                                        .padding([5, 11])
                                        .style(segmented_button_style(
                                            tokens,
                                            self.skill_filter == SkillFilter::Enabled
                                        ))
                                        .on_press(Message::FilterChanged(SkillFilter::Enabled)),
                                    button(text(s.filter_disabled).size(11))
                                        .padding([5, 11])
                                        .style(segmented_button_style(
                                            tokens,
                                            self.skill_filter == SkillFilter::Disabled
                                        ))
                                        .on_press(Message::FilterChanged(SkillFilter::Disabled)),
                                    button(text(s.filter_plugin).size(11))
                                        .padding([5, 11])
                                        .style(segmented_button_style(
                                            tokens,
                                            self.skill_filter == SkillFilter::PluginOnly
                                        ))
                                        .on_press(Message::FilterChanged(SkillFilter::PluginOnly)),
                                ]
                                .spacing(3),
                            )
                            .padding(3)
                            .style(recessed_track_style(tokens));

                            let mut select_all_btn = button(text(s.btn_select_all).size(11))
                                .padding([5, 10])
                                .style(ghost_action_button_style(tokens));
                            if visible_total > 0 && selected_visible < visible_total {
                                select_all_btn =
                                    select_all_btn.on_press(Message::SelectAllVisibleSkills);
                            }

                            let mut clear_sel_btn = button(text(s.btn_deselect_all).size(11))
                                .padding([5, 10])
                                .style(ghost_action_button_style(tokens));
                            if !self.batch_selected_paths.is_empty() {
                                clear_sel_btn =
                                    clear_sel_btn.on_press(Message::ClearSkillBatchSelect);
                            }

                            let mut filter_row = row![
                                filter_seg,
                                Space::with_width(Length::Fill),
                                select_all_btn,
                                clear_sel_btn,
                            ]
                            .spacing(7)
                            .align_y(Alignment::Center);

                            if !self.batch_selected_paths.is_empty() {
                                filter_row = filter_row.push(
                                    button(
                                        row![
                                            ui_icon(UiIcon::Copy, 12.0, tokens.primary_fg),
                                            text(format!(
                                                "{} ({})",
                                                s.btn_batch_copy,
                                                self.batch_selected_paths.len()
                                            ))
                                            .size(12)
                                            .font(FONT_UI_BOLD),
                                        ]
                                        .spacing(5)
                                        .align_y(Alignment::Center),
                                    )
                                    .padding([6, 13])
                                    .style(primary_button_style(tokens))
                                    .on_press(Message::OpenBatchCopyModal),
                                );
                            }

                            root = root.push(filter_row);
                            root = root.push(self.view_agent_skills_list(tokens, s, &agent.id));
                        }
                        AgentTab::Mcp => {
                            root = root.push(mcp::view_agent_mcp_panel(self, tokens, s, agent));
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
        let filtered = self.visible_skills_for_agent(agent_id);

        if filtered.is_empty() {
            return container(
                column![
                    empty_hub_illustration(220.0, tokens),
                    text(s.empty_skills).size(13).color(tokens.text_secondary),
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

        let mut list = column![].spacing(8);

        for skill in filtered {
            let selected = self
                .selected_skill_key
                .as_ref()
                .is_some_and(|(aid, p)| aid == &skill.agent_id && p == &skill.path);
            let batch_checked = self.batch_selected_paths.contains(&skill.path);
            let has_diff = self
                .skill_diffs
                .get(&skill.canonical_key())
                .copied()
                .unwrap_or(false);

            let (status_text, status_fg, status_bg) = if skill.origin.is_read_only() {
                (s.status_readonly, tokens.text_secondary, tokens.bg_recessed)
            } else if skill.enabled {
                (s.status_enabled, tokens.success, tokens.success_soft)
            } else {
                (s.status_disabled, tokens.text_muted, tokens.bg_recessed)
            };

            let mut header_row = row![
                ui_text(&skill.display_name)
                    .size(14)
                    .font(FONT_UI_BOLD)
                    .color(tokens.text_primary),
                mono_text(format!("({})", skill.dir_name))
                    .size(11)
                    .color(tokens.text_muted),
                container(text(status_text).size(10).color(status_fg))
                    .padding([2, 7])
                    .style(pill_badge_style(status_bg, status_fg)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            if matches!(skill.origin, SkillOrigin::Symlink { .. }) {
                header_row = header_row.push(
                    container(text(s.badge_symlink).size(10).color(tokens.text_secondary))
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                );
            }
            if has_diff && !skill.origin.is_read_only() {
                header_row = header_row.push(
                    container(text(s.badge_diff).size(10).color(tokens.warning))
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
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

            let desc = if skill.description.trim().is_empty() {
                "—".to_string()
            } else {
                truncate_single_line(&skill.description, 118)
            };

            let info_btn = button(
                column![
                    header_row,
                    ui_text(desc).size(12).color(tokens.text_secondary),
                    mono_text(meta_parts.join(" · "))
                        .size(10)
                        .color(tokens.text_muted),
                ]
                .spacing(4),
            )
            .width(Length::Fill)
            .padding([4, 6])
            .style(nav_button_style(tokens, false))
            .on_press(Message::SelectSkill(
                skill.agent_id.clone(),
                skill.dir_name.clone(),
                skill.path.clone(),
            ));

            // 右侧克制中性快捷按钮栏（禁用/启用、复制到其他 Agent、删除）
            let mut action_row = row![].spacing(6).align_y(Alignment::Center);

            if !skill.origin.is_read_only() {
                let toggle_label = if skill.enabled {
                    s.btn_disable
                } else {
                    s.btn_enable
                };
                let toggle_icon_color = if skill.enabled {
                    tokens.text_muted
                } else {
                    tokens.text_primary
                };
                action_row = action_row.push(
                    button(
                        row![
                            ui_icon(UiIcon::Power, 12.0, toggle_icon_color),
                            text(toggle_label).size(11),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                    )
                    .padding([6, 10])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::ToggleSkill {
                        agent_id: skill.agent_id.clone(),
                        path: skill.path.clone(),
                        target_enabled: !skill.enabled,
                    }),
                );
            }

            let copy_label = if skill.origin.is_read_only() {
                s.btn_export_to
            } else {
                s.btn_copy_to
            };
            action_row = action_row.push(
                button(
                    row![
                        ui_icon(UiIcon::Copy, 12.0, tokens.text_secondary),
                        text(copy_label).size(11),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenCopyModalForSkill(skill.clone())),
            );

            if !skill.origin.is_read_only() {
                action_row = action_row.push(
                    button(ui_icon(UiIcon::Trash, 13.0, tokens.text_muted))
                        .padding([6, 8])
                        .style(ghost_danger_button_style(tokens))
                        .on_press(Message::OpenDeleteModal(skill.clone())),
                );
            }

            let check_box = checkbox_indicator(
                tokens,
                batch_checked,
                ui_icon(UiIcon::Check, 11.0, tokens.primary_fg),
            );

            let card_row = row![
                button(check_box)
                    .padding([4, 4])
                    .style(nav_button_style(tokens, false))
                    .on_press(Message::ToggleSkillBatchSelect(skill.path.clone())),
                info_btn,
                action_row,
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let card = container(card_row)
                .width(Length::Fill)
                .padding([11, 15])
                .style(surface_card_style(tokens, selected || batch_checked));

            list = list.push(card);
        }

        scrollable(list)
            .style(thin_scrollable_style(tokens))
            .height(Length::Fill)
            .into()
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
            text(s.detail_title)
                .size(15)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary),
            Space::with_width(Length::Fill),
            button(
                row![
                    ui_icon(UiIcon::Copy, 12.0, tokens.text_secondary),
                    text(s.btn_copy_to).size(11),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 9])
            .style(subtle_button_style(tokens, false))
            .on_press(Message::OpenCopyModalForSkill(skill.clone())),
            button(ui_icon(UiIcon::External, 13.0, tokens.text_secondary))
                .padding([5, 7])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenPath(skill.path.clone())),
            button(ui_icon(UiIcon::X, 13.0, tokens.text_muted))
                .padding([5, 7])
                .style(ghost_action_button_style(tokens))
                .on_press(Message::CloseDetail),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let meta_box = container(
            column![
                row![
                    agent_brand_badge(&skill.agent_id, tokens, 22.0, false),
                    ui_text(&skill.display_name)
                        .size(16)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                ]
                .spacing(9)
                .align_y(Alignment::Center),
                row![
                    text(format!("{}:", s.detail_path))
                        .size(11)
                        .color(tokens.text_muted),
                    mono_text(skill.path.display().to_string())
                        .size(10)
                        .color(tokens.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(format!("{}:", s.detail_hash))
                        .size(11)
                        .color(tokens.text_muted),
                    mono_text(hash_short).size(10).color(tokens.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(format!("{}:", s.detail_files))
                        .size(11)
                        .color(tokens.text_muted),
                    mono_text(format!("{} ({} B)", skill.file_count, skill.total_bytes))
                        .size(10)
                        .color(tokens.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                row![
                    text(format!("{}:", s.detail_origin))
                        .size(11)
                        .color(tokens.text_muted),
                    mono_text(origin_str).size(10).color(tokens.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(5),
        )
        .padding(13)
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
            divider(tokens),
            meta_box,
            section_eyebrow(s.detail_preview, tokens),
            scrollable(container(md_view).padding([4, 6]))
                .style(thin_scrollable_style(tokens))
                .height(Length::Fill),
        ]
        .spacing(12)
        .padding(16)
        .height(Length::Fill);

        Some(
            container(body)
                .width(Length::Fixed(440.0))
                .height(Length::Fill)
                .style(drawer_style(tokens))
                .into(),
        )
    }
}

fn parse_kv_lines(raw: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                map.insert(key.to_string(), v.trim().to_string());
            }
        }
    }
    map
}
