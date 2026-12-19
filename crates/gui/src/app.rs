use crate::anim::{cyclic_phase, AnimatedValue};
use crate::i18n::Strings;
use crate::icons::{agent_brand_badge, app_logo_image, empty_hub_illustration, ui_icon, UiIcon};
use crate::theme::{
    activity_bar, badge_style, checkbox_indicator, countdown_hairline, danger_button_style,
    divider, drawer_style, ghost_action_button_style, ghost_danger_button_style, hero_panel_style,
    kpi_chip, modern_input_style, mono_text, nav_button_style, pill_badge_style,
    primary_button_style, pulsing_dot, recessed_track_style, section_eyebrow,
    segmented_button_style, sidebar_style, subtle_button_style, surface_card_style,
    thin_scrollable_style, truncate_single_line, ui_text, UiTokens, FONT_UI, FONT_UI_BOLD,
};
use crate::tray::{subscribe_tray_actions, TrayAction, TrayController};
use crate::views::{matrix, mcp, modals, settings, store, updates};
use iced::futures::SinkExt;
use iced::keyboard::{self, key::Named, Key};
use iced::widget::{
    button, column, container, markdown, mouse_area, opaque, row, scrollable, stack, text,
    text_editor, text_input, tooltip, Space,
};
use iced::{
    event, mouse, window, Alignment, Background, Color, Element, Event, Length, Subscription, Task,
    Theme,
};
use skills_manager_core::{
    apply_mcp_update, apply_skill_updates, bind_mcp_registry_source, bind_skill_git_source,
    check_app_update, check_single_mcp_update, check_workspace_updates, derive_skill_dir_aliases,
    detect_binary_available, expand_user_path, fetch_skill_preview, find_linked_mcp_peers,
    find_linked_skill_peers, infer_mcp_source, materialize_mcp_transport, mcp_source_key,
    probe_github_connection, query_auto_start_enabled, query_mcp_store, query_skills_store,
    skill_source_key, sort_mcp_store_items, sync_auto_start, sync_managed_mcp_to_enabled_agents,
    AppSettings, AppUpdateChannel, AppUpdateCheckResult, BackupEntry, CloseBehavior,
    ConflictResolution, CopyOutcome, CoreEngine, CustomAgentSpec, CustomSourceKind,
    CustomStoreSource, DataDirSwitchOutcome, GithubQuotaProbeResult, Language, LinkKind,
    ManagedConflictChoice, ManagedDisableReport, ManagedMigrationPlan, ManagedMigrationReport,
    ManagedMigrationResolutions, ManualBackupSummary, ManualRestoreSummary, McpFormat,
    McpProbeResult, McpRuntimeKind, McpServerEntry, McpSourceKind, McpSourceRecord,
    McpStoreResponse, McpToggleCapability, McpTransport, McpUpdateAction, McpUpdateKind,
    McpUpdateStatus, McpUpgradeMode, Scope, SkillEntry, SkillOrigin, SkillSourceRecord,
    SkillStoreResponse, SkillUpdateBatchOutcome, SkillUpdateKind, SkillUpdateStatus,
    SkillUpdateTarget, SourcesRegistry, StagedSkillBundle, StorageStats, StoreMcpItem,
    StoreSkillItem, StoreSkillPreview, ThemePreference, WatchPlan, WorkspaceSnapshot,
    WorkspaceUpdateReport, WorkspaceWatcher,
};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainNav {
    Matrix,
    SkillStore,
    McpStore,
    Agent(String),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Network,
    Sources,
    DataBackups,
    About,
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
pub struct PendingSkillProvenance {
    pub git_url: String,
    pub github_owner_repo: Option<(String, String)>,
    pub branch: Option<String>,
    pub subpath: Option<String>,
    pub commit_sha: Option<String>,
    pub store_item_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PendingCopyJob {
    pub source_dir: PathBuf,
    pub dir_name: String,
    pub target_agent_id: String,
    pub target_scope: Scope,
    pub inherit_from: Option<(Scope, String, String)>,
    pub record_source: Option<PendingSkillProvenance>,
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
pub struct BatchDeleteModalState {
    pub skills: Vec<SkillEntry>,
}

#[derive(Debug, Clone)]
pub struct InstallModalState {
    pub tab: InstallTab,
    pub git_url: String,
    pub fetching: bool,
    pub fetch_seq: u64,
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
    pub is_managed: bool,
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

#[derive(Debug, Clone)]
pub struct StoreSkillInstallModalState {
    pub item: StoreSkillItem,
    pub target_scope: Scope,
    pub target_agent_ids: HashSet<String>,
    pub fetching: bool,
    pub fetch_seq: u64,
    pub staged_bundle: Option<Arc<StagedSkillBundle>>,
    pub selected_candidate_indices: HashSet<usize>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StoreMcpInstallModalState {
    pub item: StoreMcpItem,
    pub server_name: String,
    pub selected_option_idx: usize,
    pub env_values: BTreeMap<String, String>,
    pub header_values: BTreeMap<String, String>,
    pub arg_values: BTreeMap<String, String>,
    pub mask_secrets: bool,
    pub target_scope: Scope,
    pub target_agent_ids: HashSet<String>,
    pub runtime_available: Option<bool>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreKind {
    Skills,
    Mcp,
}

#[derive(Debug, Clone)]
pub enum BatchUpdateItemKind {
    Skill {
        skill: SkillEntry,
        status: Box<SkillUpdateStatus>,
    },
    Mcp {
        entry: McpServerEntry,
        status: Box<McpUpdateStatus>,
        action: McpUpdateAction,
        upgrade_mode: McpUpgradeMode,
    },
}

#[derive(Debug, Clone)]
pub struct BatchUpdateReviewItem {
    pub agent_id: String,
    pub agent_name: String,
    pub title: String,
    pub detail_line: String,
    pub selected: bool,
    pub kind: BatchUpdateItemKind,
}

#[derive(Debug, Clone)]
pub struct BatchUpdateReviewModalState {
    pub scope_label: String,
    pub items: Vec<BatchUpdateReviewItem>,
    pub running: bool,
}

#[derive(Debug, Clone)]
pub enum BindSourceTarget {
    Skill {
        agent_id: String,
        dir_name: String,
        display_name: String,
        content_hash: String,
    },
    Mcp {
        entry: McpServerEntry,
    },
}

#[derive(Debug, Clone)]
pub struct BindSourceModalState {
    pub target: BindSourceTarget,
    pub input: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LinkedSkillPeerChoice {
    pub agent_id: String,
    pub agent_name: String,
    pub skill: SkillEntry,
    pub locally_modified: bool,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct UpdateSkillModalState {
    pub primary_agent_name: String,
    pub primary_skill: SkillEntry,
    pub status: SkillUpdateStatus,
    pub linked_peers: Vec<LinkedSkillPeerChoice>,
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LinkedMcpPeerChoice {
    pub agent_id: String,
    pub agent_name: String,
    pub entry: McpServerEntry,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct UpdateMcpModalState {
    pub primary_agent_name: String,
    pub primary_entry: McpServerEntry,
    pub status: McpUpdateStatus,
    pub linked_peers: Vec<LinkedMcpPeerChoice>,
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StoreSkillUpdateAgentChoice {
    pub agent_id: String,
    pub agent_name: String,
    pub skill: SkillEntry,
    pub locally_modified: bool,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct StoreSkillUpdateModalState {
    pub item: StoreSkillItem,
    pub choices: Vec<StoreSkillUpdateAgentChoice>,
    pub known_latest_commit: Option<String>,
    pub latest_message: Option<String>,
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum StoreUninstallTarget {
    Skill {
        item_name: String,
        dir_name: String,
        entries: Vec<(String, String, SkillEntry)>,
    },
    Mcp {
        item_title: String,
        entries: Vec<(String, String, McpServerEntry)>,
    },
}

#[derive(Debug, Clone)]
pub struct StoreUninstallModalState {
    pub target: StoreUninstallTarget,
    pub selected_indices: HashSet<usize>,
}

#[derive(Debug, Clone)]
pub struct DeleteMcpModalState {
    pub entry: McpServerEntry,
}

#[derive(Debug, Clone)]
pub struct ManagedEnableModalState {
    pub plan: ManagedMigrationPlan,
    pub resolutions: ManagedMigrationResolutions,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MatrixDeleteSkillsModalState {
    /// (dir_name, display_name, is_managed, agent_count)
    pub items: Vec<(String, String, bool, usize)>,
}

#[derive(Debug, Clone)]
pub struct MatrixDeleteMcpsModalState {
    /// (server_name, summary, is_managed, agent_count)
    pub items: Vec<(String, String, bool, usize)>,
}

pub enum ActiveModal {
    CustomAgent(CustomAgentForm),
    CopySkill(CopyModalState),
    Conflict(ConflictModalState),
    DeleteSkill(DeleteModalState),
    DeleteMcp(DeleteMcpModalState),
    BatchDeleteSkills(BatchDeleteModalState),
    MatrixDeleteSkills(MatrixDeleteSkillsModalState),
    MatrixDeleteMcps(MatrixDeleteMcpsModalState),
    InstallSkill(InstallModalState),
    McpEditor(Box<McpEditorModalState>),
    CopyMcp(CopyMcpModalState),
    StoreSkillInstall(Box<StoreSkillInstallModalState>),
    StoreSkillUpdate(Box<StoreSkillUpdateModalState>),
    StoreMcpInstall(Box<StoreMcpInstallModalState>),
    StoreUninstall(StoreUninstallModalState),
    BatchUpdateReview(BatchUpdateReviewModalState),
    BindSource(BindSourceModalState),
    UpdateSkill(Box<UpdateSkillModalState>),
    UpdateMcp(Box<UpdateMcpModalState>),
    ManagedEnable(Box<ManagedEnableModalState>),
    ManagedDisable,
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
    ToggleSkillBatchSelect(String, PathBuf),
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
    OpenBatchDeleteModal,
    ConfirmBatchDeleteSkills {
        permanent: bool,
    },
    BatchDeleteSkillsFinished {
        deleted: usize,
        removed_keys: Vec<(String, PathBuf)>,
        errors: Vec<String>,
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
    InstallBundleReady(u64, Result<Arc<StagedSkillBundle>, String>),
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
    ProbeAllAgentMcps(String),
    ProbeAllMatrixMcps,
    BatchMcpProbeItemFinished {
        result: McpProbeResult,
        mirror_keys: Vec<(String, String)>,
    },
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
    // 手动备份、存储清理与文件监听
    ReloadBackups,
    RestoreBackup(String),
    BackupEntryRestored(Result<BackupEntry, String>),
    DeleteBackup(String),
    ArmClearAllBackups,
    CancelClearAllBackups,
    ConfirmClearAllBackups,
    CreateManualBackupSnapshot,
    PickExportBackupZip,
    ExportBackupZipPicked(Option<PathBuf>),
    PickRestoreBackupZip,
    RestoreBackupZipPicked(Option<PathBuf>),
    ManualBackupFinished(Result<ManualBackupSummary, String>),
    ManualRestoreFinished(Result<ManualRestoreSummary, String>),
    ClearStoreCache,
    ToggleWatcher,
    ExternalFilesChanged,
    // Skills 商店
    SkillStoreQueryChanged(String),
    SkillStoreSearch(bool),
    SkillStoreQuickTopic(String),
    SkillStoreShowMore,
    SkillStoreFilterSource(Option<String>),
    SkillStoreLoaded(SkillStoreResponse),
    SelectStoreSkill(String),
    RetryStoreSkillPreview(String),
    StoreSkillPreviewLoaded(String, Result<StoreSkillPreview, String>),
    OpenStoreSkillInstallModal(StoreSkillItem),
    OpenStoreSkillUpdateModal(StoreSkillItem),
    StoreSkillUpdateToggleAgent(usize),
    StoreSkillUpdateSelectAll,
    StoreSkillUpdateClearAll,
    ExecuteStoreSkillUpdate,
    OpenStoreSkillUninstallModal(StoreSkillItem),
    StoreSkillInstallScopeChanged(Scope),
    StoreSkillInstallToggleAgent(String),
    StoreSkillInstallSelectAllAgents,
    StoreSkillInstallClearAgents,
    StoreSkillInstallToggleCandidate(usize),
    StoreSkillInstallSelectAllCandidates,
    StoreSkillInstallClearCandidates,
    StoreSkillBundleReady(u64, Result<Arc<StagedSkillBundle>, String>),
    ExecuteStoreSkillInstall,
    // MCP 商店
    McpStoreQueryChanged(String),
    McpStoreSearch(bool),
    McpStoreLoadMore,
    McpStoreFilterSource(Option<String>),
    McpStoreLoaded {
        append: bool,
        response: McpStoreResponse,
    },
    SelectStoreMcp(String),
    OpenStoreMcpInstallModal(StoreMcpItem),
    OpenStoreMcpUpdate(StoreMcpItem),
    StoreMcpUpdateChecked {
        item: Box<StoreMcpItem>,
        primary: McpServerEntry,
        peers: Vec<McpServerEntry>,
        status: Box<McpUpdateStatus>,
    },
    OpenStoreMcpUninstallModal(StoreMcpItem),
    StoreUninstallToggle(usize),
    StoreUninstallSelectAll,
    StoreUninstallClearAll,
    ExecuteStoreUninstall {
        permanent: bool,
    },
    StoreMcpNameChanged(String),
    StoreMcpOptionSelected(usize),
    StoreMcpEnvChanged(String, String),
    StoreMcpHeaderChanged(String, String),
    StoreMcpArgChanged(String, String),
    StoreMcpToggleMask,
    StoreMcpScopeChanged(Scope),
    StoreMcpToggleAgent(String),
    StoreMcpSelectAllAgents,
    StoreMcpClearAgents,
    ExecuteStoreMcpInstall,
    // 独立设置中心、自定义源、数据目录、窗口与系统托盘
    AnimationTick(Instant),
    EscapePressed,
    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),
    WindowResized(window::Id, f32, f32),
    TrayEvent(TrayAction),
    ToggleSidebarCollapsed,
    SidebarResizeStart,
    SidebarResizeMove(f32),
    SidebarResizeEnd,
    SidebarResizeHover(bool),
    SidebarResizeReset,
    SelectSettingsTab(SettingsTab),
    OpenSettingsSources(StoreKind),
    SetLanguage(Language),
    SetTheme(ThemePreference),
    CheckAppUpdateNow,
    AppUpdateChecked(AppUpdateCheckResult),
    SettingsToggleAppAutoCheck,
    SettingsSetAppUpdateChannel(AppUpdateChannel),
    SettingsToggleAutoStart,
    SettingsSetCloseBehavior(CloseBehavior),
    SettingsDataDirChanged(String),
    SettingsPickDataDir,
    SettingsDataDirPicked(Option<PathBuf>),
    SettingsApplyDataDir,
    SettingsResetDataDir,
    SettingsTokenChanged(String),
    SettingsToggleShowToken,
    SettingsProxyChanged(String),
    SaveNetworkSettings,
    ResetNetworkSettings,
    TestGithubConnection,
    GithubConnectionProbed(GithubQuotaProbeResult),
    SettingsToggleAutoCheck,
    SettingsSetCooldown(u64),
    SettingsSelectSourceKind(StoreKind),
    SettingsCycleNewSourceKind,
    SettingsNewSourceNameChanged(String),
    SettingsNewSourceLocationChanged(String),
    SettingsAddCustomSource,
    ToggleCustomStoreSource(StoreKind, String),
    DeleteCustomStoreSource(StoreKind, String),
    // 更新检测、来源绑定与升级
    CheckUpdatesNow,
    UpdatesChecked(WorkspaceUpdateReport),
    OpenBindSkillSourceModal(SkillEntry),
    OpenBindMcpSourceModal(McpServerEntry),
    BindSourceInputChanged(String),
    SaveBindSource,
    AcceptSuggestedSkillMatch {
        skill: SkillEntry,
        item: StoreSkillItem,
    },
    OpenUpdateSkillModal {
        skill: SkillEntry,
        status: SkillUpdateStatus,
    },
    UpdateSkillTogglePeer(usize),
    ExecuteUpdateSkillModal,
    OpenUpdateMcpModal {
        entry: McpServerEntry,
        status: McpUpdateStatus,
    },
    UpdateMcpTogglePeer(usize),
    ExecuteUpdateMcpModal(McpUpgradeMode),
    UpdateAllAvailable {
        agent_filter: Option<String>,
    },
    BatchReviewToggleItem(usize),
    BatchReviewSelectAll,
    BatchReviewClearAll,
    BatchReviewSetMcpMode(usize, McpUpgradeMode),
    ExecuteBatchUpdateReview,
    BatchSkillUpdatesFinished(SkillUpdateBatchOutcome),
    BatchMcpUpdatesFinished {
        result: Result<String, String>,
        synced_keys: Vec<(String, String, Option<String>)>,
    },
    BatchAllUpdatesFinished {
        skill_outcome: SkillUpdateBatchOutcome,
        mcp_updated: usize,
        mcp_synced_keys: Vec<(String, String, Option<String>)>,
        mcp_errors: Vec<String>,
    },
    OpenExternalUrl(String),
    // 中心仓托管模式
    OpenManagedSettings,
    OpenManagedEnableModal,
    ManagedPlanReady(std::result::Result<ManagedMigrationPlan, String>),
    ManagedSetSkillChoice(String, ManagedConflictChoice),
    ManagedSetMcpChoice(String, ManagedConflictChoice),
    ConfirmEnableManagedMode,
    ManagedEnableFinished(std::result::Result<ManagedMigrationReport, String>),
    OpenManagedDisableModal,
    ConfirmDisableManagedMode,
    ManagedDisableFinished(std::result::Result<ManagedDisableReport, String>),
    ConfirmPurgeManagedSkill {
        dir_name: String,
        permanent: bool,
    },
    OpenDeleteMcpModal(McpServerEntry),
    ConfirmUnlinkManagedMcp {
        agent_id: String,
        server_name: String,
    },
    ConfirmPurgeManagedMcp {
        server_name: String,
        permanent: bool,
    },
    // 矩阵跨全端统一管理（批量启停、批量探活、统一删除与快捷新增 MCP）
    OpenMatrixAddMcpModal,
    MatrixToggleSelectSkill(String),
    MatrixSelectAllVisibleSkills,
    MatrixClearSkillSelection,
    MatrixToggleSelectMcp(String),
    MatrixSelectAllVisibleMcps,
    MatrixClearMcpSelection,
    MatrixToggleSkillAllAgents {
        dir_name: String,
        target_enabled: bool,
    },
    MatrixBatchToggleSkillsAllAgents {
        target_enabled: bool,
    },
    MatrixToggleMcpAllAgents {
        server_name: String,
        target_enabled: bool,
    },
    MatrixBatchToggleMcpsAllAgents {
        target_enabled: bool,
    },
    OpenMatrixDeleteSkillsModal(Vec<(String, String, bool, usize)>),
    OpenMatrixBatchDeleteSkillsModal,
    ConfirmMatrixDeleteSkills {
        permanent: bool,
    },
    MatrixDeleteSkillsFinished {
        deleted: usize,
        errors: Vec<String>,
        permanent: bool,
    },
    OpenMatrixDeleteMcpsModal(Vec<(String, String, bool, usize)>),
    OpenMatrixBatchDeleteMcpsModal,
    ConfirmMatrixDeleteMcps {
        permanent: bool,
    },
    MatrixDeleteMcpsFinished {
        deleted: usize,
        errors: Vec<String>,
        permanent: bool,
    },
    ProbeSelectedMatrixMcps,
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
    pub batch_probe_active: bool,
    pub batch_probe_total: usize,
    pub batch_probe_done: usize,
    pub batch_probe_ok: usize,
    pub batch_probe_auth: usize,
    pub batch_probe_fail: usize,
    pub backups: Vec<BackupEntry>,
    pub watcher_enabled: bool,
    // 商店状态（Skills 商店 & MCP 商店）
    pub skill_store_query: String,
    pub skill_store_source_filter: Option<String>,
    pub skill_store_items: Vec<StoreSkillItem>,
    pub skill_store_warnings: Vec<String>,
    pub skill_store_loading: bool,
    pub skill_store_loaded: bool,
    pub skill_store_visible_limit: usize,
    pub selected_store_skill_id: Option<String>,
    pub store_skill_preview_loading: bool,
    pub store_skill_preview: Option<StoreSkillPreview>,
    pub store_skill_preview_md: Vec<markdown::Item>,
    pub store_skill_preview_error: Option<String>,
    pub mcp_store_query: String,
    pub mcp_store_source_filter: Option<String>,
    pub mcp_store_items: Vec<StoreMcpItem>,
    pub mcp_store_next_cursor: Option<String>,
    pub mcp_store_warnings: Vec<String>,
    pub mcp_store_loading: bool,
    pub mcp_store_loaded: bool,
    pub selected_store_mcp_id: Option<String>,
    // 窗口实时尺寸（用于自适应响应式布局）
    pub window_width: f32,
    pub window_height: f32,
    pub sidebar_resizing: bool,
    pub sidebar_resize_hovered: bool,
    last_sash_click: Option<Instant>,
    pub matrix_skills_scroll_id: scrollable::Id,
    pub matrix_mcp_scroll_id: scrollable::Id,
    pub matrix_selected_skills: HashSet<String>,
    pub matrix_selected_mcps: HashSet<String>,
    // 独立设置中心状态
    pub settings_tab: SettingsTab,
    pub checking_app_update: bool,
    pub app_update_result: Option<AppUpdateCheckResult>,
    pub auto_app_update_dispatched: bool,
    pub settings_github_token: String,
    pub settings_show_token: bool,
    pub settings_http_proxy: String,
    pub settings_error: Option<String>,
    pub probing_github: bool,
    pub github_probe_result: Option<GithubQuotaProbeResult>,
    pub settings_source_kind: StoreKind,
    pub settings_new_source_name: String,
    pub settings_new_source_kind: CustomSourceKind,
    pub settings_new_source_location: String,
    pub settings_source_error: Option<String>,
    pub storage_stats: StorageStats,
    pub confirm_clear_backups: bool,
    pub settings_data_dir_input: String,
    pub settings_data_dir_error: Option<String>,
    pub backup_op_in_progress: bool,
    pub managed_op_in_progress: bool,
    pub batch_delete_in_progress: bool,
    // 来源追踪与后台更新报告
    pub sources_registry: SourcesRegistry,
    pub update_report: WorkspaceUpdateReport,
    pub checking_updates: bool,
    pub updating_in_progress: bool,
    pub active_update_jobs: usize,
    pub active_update_label: Option<String>,
    main_window_id: Option<window::Id>,
    tray: TrayController,
    auto_check_dispatched: bool,
    loading: bool,
    initial_scan_done: bool,
    watch_plan: WatchPlan,
    watch_generation: u64,
    last_internal_write: Option<Instant>,
    nav: MainNav,
    agent_tab: AgentTab,
    skill_filter: SkillFilter,
    selected_skill_key: Option<(String, PathBuf)>,
    batch_selected_keys: HashSet<(String, PathBuf)>,
    modal_fetch_seq: u64,
    preview_items: Vec<markdown::Item>,
    active_modal: Option<ActiveModal>,
    pending_copy_queue: VecDeque<PendingCopyJob>,
    batch_copy_stats: BatchCopyStats,
    /// 保持暂存解压/克隆目录在队列复制期间存活
    active_install_bundle: Option<Arc<StagedSkillBundle>>,
    status_banner: Option<(String, bool)>,
    status_banner_set_at: Option<Instant>,
    // 帧率无关的按需原生动画状态（静止时零 CPU 占用）
    anim_now: Instant,
    anim_epoch: Instant,
    sidebar_width_anim: AnimatedValue,
    drawer_width_anim: AnimatedValue,
    drawer_closing: bool,
    modal_anim: AnimatedValue,
    app_auto_check_anim: AnimatedValue,
    matrix_batch_bar_anim: AnimatedValue,
}

impl SkillsManagerApp {
    pub fn new() -> (Self, Task<Message>) {
        let engine = CoreEngine::new().expect("无法初始化核心引擎");
        let mut settings = engine.load_settings().unwrap_or_default();
        // 与当前 OS 真实自启动状态对齐（避免用户手动从系统管理删除后 UI 显示不同步）
        let os_auto_start = query_auto_start_enabled();
        if settings.auto_start != os_auto_start {
            settings.auto_start = os_auto_start;
        }
        let active_scope = Scope::Global;
        let backups = engine.list_manual_backups().unwrap_or_default();
        let storage_stats = engine.storage_stats();
        let sources_registry = engine.load_sources().unwrap_or_default();
        let data_dir_str = engine.paths.root.display().to_string();
        let tray = TrayController::new(
            settings.language,
            settings.close_behavior == CloseBehavior::MinimizeToTray,
        );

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
            batch_probe_active: false,
            batch_probe_total: 0,
            batch_probe_done: 0,
            batch_probe_ok: 0,
            batch_probe_auth: 0,
            batch_probe_fail: 0,
            backups,
            watcher_enabled: true,
            skill_store_query: String::new(),
            skill_store_source_filter: None,
            skill_store_items: Vec::new(),
            skill_store_warnings: Vec::new(),
            skill_store_loading: false,
            skill_store_loaded: false,
            skill_store_visible_limit: 60,
            selected_store_skill_id: None,
            store_skill_preview_loading: false,
            store_skill_preview: None,
            store_skill_preview_md: Vec::new(),
            store_skill_preview_error: None,
            mcp_store_query: String::new(),
            mcp_store_source_filter: None,
            mcp_store_items: Vec::new(),
            mcp_store_next_cursor: None,
            mcp_store_warnings: Vec::new(),
            mcp_store_loading: false,
            mcp_store_loaded: false,
            selected_store_mcp_id: None,
            window_width: 1360.0,
            window_height: 860.0,
            sidebar_resizing: false,
            sidebar_resize_hovered: false,
            last_sash_click: None,
            matrix_skills_scroll_id: scrollable::Id::unique(),
            matrix_mcp_scroll_id: scrollable::Id::unique(),
            matrix_selected_skills: HashSet::new(),
            matrix_selected_mcps: HashSet::new(),
            settings_tab: SettingsTab::General,
            checking_app_update: false,
            app_update_result: None,
            auto_app_update_dispatched: false,
            settings_github_token: settings.github_token.clone().unwrap_or_default(),
            settings_show_token: false,
            settings_http_proxy: settings.http_proxy.clone().unwrap_or_default(),
            settings_error: None,
            probing_github: false,
            github_probe_result: None,
            settings_source_kind: StoreKind::Skills,
            settings_new_source_name: String::new(),
            settings_new_source_kind: CustomSourceKind::GithubRepo,
            settings_new_source_location: String::new(),
            settings_source_error: None,
            storage_stats,
            confirm_clear_backups: false,
            settings_data_dir_input: data_dir_str,
            settings_data_dir_error: None,
            backup_op_in_progress: false,
            managed_op_in_progress: false,
            batch_delete_in_progress: false,
            sources_registry,
            update_report: WorkspaceUpdateReport::default(),
            checking_updates: false,
            updating_in_progress: false,
            active_update_jobs: 0,
            active_update_label: None,
            main_window_id: None,
            tray,
            auto_check_dispatched: false,
            loading: true,
            initial_scan_done: false,
            watch_plan: WatchPlan::default(),
            watch_generation: 0,
            last_internal_write: None,
            nav: MainNav::Matrix,
            agent_tab: AgentTab::Skills,
            skill_filter: SkillFilter::All,
            selected_skill_key: None,
            batch_selected_keys: HashSet::new(),
            modal_fetch_seq: 0,
            preview_items: Vec::new(),
            active_modal: None,
            pending_copy_queue: VecDeque::new(),
            batch_copy_stats: BatchCopyStats::default(),
            active_install_bundle: None,
            status_banner: None,
            status_banner_set_at: None,
            anim_now: Instant::now(),
            anim_epoch: Instant::now(),
            sidebar_width_anim: AnimatedValue::new(
                if settings.sidebar_collapsed {
                    66.0
                } else {
                    settings
                        .sidebar_width
                        .map(|w| w as f32)
                        .unwrap_or(264.0)
                        .clamp(196.0, 440.0)
                },
                Instant::now(),
            ),
            drawer_width_anim: AnimatedValue::new(0.0, Instant::now()),
            drawer_closing: false,
            modal_anim: AnimatedValue::new(0.0, Instant::now()),
            app_auto_check_anim: AnimatedValue::new(
                if settings.app_auto_check_updates {
                    1.0
                } else {
                    0.0
                },
                Instant::now(),
            ),
            matrix_batch_bar_anim: AnimatedValue::new(0.0, Instant::now()),
        };

        let scan_task = Self::spawn_scan(engine, active_scope, settings);
        let win_task = window::get_oldest().then(|opt| match opt {
            Some(id) => Task::done(Message::WindowOpened(id)),
            None => Task::none(),
        });
        (app, Task::batch([scan_task, win_task]))
    }

    fn spawn_scan(engine: CoreEngine, scope: Scope, settings: AppSettings) -> Task<Message> {
        Task::perform(
            async move { engine.scan_workspace(&scope, &settings) },
            Message::WorkspaceScanned,
        )
    }

    fn trigger_rescan(&mut self) -> Task<Message> {
        // 首次启动后不再触发全屏 loading 闪屏，避免滚动容器卸载重置到顶部
        if !self.initial_scan_done {
            self.loading = true;
        }
        self.last_internal_write = Some(Instant::now());
        self.backups = self.engine.list_manual_backups().unwrap_or_default();
        Self::spawn_scan(
            self.engine.clone(),
            self.active_scope.clone(),
            self.settings.clone(),
        )
    }

    fn trigger_quiet_rescan(&mut self) -> Task<Message> {
        self.backups = self.engine.list_manual_backups().unwrap_or_default();
        Self::spawn_scan(
            self.engine.clone(),
            self.active_scope.clone(),
            self.settings.clone(),
        )
    }

    fn dispatch_app_update_check(&mut self) -> Task<Message> {
        if self.checking_app_update {
            return Task::none();
        }
        self.checking_app_update = true;
        let settings = self.settings.clone();
        let channel = settings.app_update_channel;
        let current = env!("CARGO_PKG_VERSION").to_string();
        Task::perform(
            async move {
                check_app_update(&settings, "zyh778/skills-manager", &current, channel).await
            },
            Message::AppUpdateChecked,
        )
    }

    fn start_batch_mcp_probe(&mut self, entries: Vec<McpServerEntry>) -> Task<Message> {
        if entries.is_empty() || self.batch_probe_active {
            return Task::none();
        }

        // 按 (server_name_lower + transport 序列化) 去重，避免矩阵中多 Agent 相同 MCP 重复拉起多个子进程
        let mut groups: Vec<(McpServerEntry, Vec<(String, String)>)> = Vec::new();
        let mut group_idx_by_sig: HashMap<String, usize> = HashMap::new();

        for srv in entries {
            let key = (srv.agent_id.clone(), srv.name.clone());
            self.probing_mcps.insert(key.clone());
            let sig = format!(
                "{}::{}",
                srv.canonical_key(),
                serde_json::to_string(&srv.transport).unwrap_or_default()
            );
            if let Some(&idx) = group_idx_by_sig.get(&sig) {
                groups[idx].1.push(key);
            } else {
                let idx = groups.len();
                group_idx_by_sig.insert(sig, idx);
                groups.push((srv, vec![key]));
            }
        }

        self.batch_probe_active = true;
        self.batch_probe_total = groups.len();
        self.batch_probe_done = 0;
        self.batch_probe_ok = 0;
        self.batch_probe_auth = 0;
        self.batch_probe_fail = 0;

        let settings = self.settings.clone();
        Task::stream(iced::stream::channel(32, move |mut output| async move {
            let sem = Arc::new(tokio::sync::Semaphore::new(5));
            let (tx, mut rx) =
                tokio::sync::mpsc::unbounded_channel::<(McpProbeResult, Vec<(String, String)>)>();

            for (entry, mirror_keys) in groups {
                let sem_cl = sem.clone();
                let tx_cl = tx.clone();
                let settings_cl = settings.clone();
                tokio::spawn(async move {
                    let Ok(_permit) = sem_cl.acquire_owned().await else {
                        return;
                    };
                    let res = skills_manager_core::mcp::probe_mcp_server_with_settings(
                        &entry,
                        Some(&settings_cl),
                    )
                    .await;
                    let _ = tx_cl.send((res, mirror_keys));
                });
            }
            drop(tx);

            while let Some((result, mirror_keys)) = rx.recv().await {
                if output
                    .send(Message::BatchMcpProbeItemFinished {
                        result,
                        mirror_keys,
                    })
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }))
    }

    pub fn title(&self) -> String {
        Strings::for_lang(self.settings.language)
            .app_title
            .to_string()
    }

    pub fn theme(&self) -> Theme {
        UiTokens::resolve(self.settings.theme).iced_theme()
    }

    fn default_expanded_sidebar_width(&self) -> f32 {
        if self.window_width < 1120.0 {
            248.0
        } else if self.window_width >= 1560.0 {
            280.0
        } else {
            264.0
        }
    }

    pub fn max_sidebar_width(&self) -> f32 {
        (self.window_width - 520.0).clamp(220.0, 440.0)
    }

    pub fn sidebar_width(&self) -> f32 {
        if self.settings.sidebar_collapsed {
            66.0
        } else {
            self.settings
                .sidebar_width
                .map(|w| w as f32)
                .unwrap_or_else(|| self.default_expanded_sidebar_width())
                .clamp(196.0, self.max_sidebar_width())
        }
    }

    pub fn current_sidebar_width(&self) -> f32 {
        self.sidebar_width_anim
            .value(self.anim_now)
            .clamp(66.0, self.max_sidebar_width())
    }

    pub fn current_drawer_width(&self) -> f32 {
        self.drawer_width_anim
            .value(self.anim_now)
            .clamp(0.0, self.drawer_width())
    }

    pub fn app_auto_check_progress(&self) -> f32 {
        self.app_auto_check_anim.value(self.anim_now)
    }

    pub fn matrix_batch_bar_progress(&self) -> f32 {
        self.matrix_batch_bar_anim.value(self.anim_now)
    }

    pub fn has_open_drawer(&self) -> bool {
        !self.drawer_closing && self.has_any_drawer_selection()
    }

    fn has_any_drawer_selection(&self) -> bool {
        self.selected_skill_key.is_some()
            || self.selected_mcp_key.is_some()
            || self.selected_store_skill_id.is_some()
            || self.selected_store_mcp_id.is_some()
    }

    fn current_drawer_identity(&self) -> Option<String> {
        if let Some((aid, path)) = &self.selected_skill_key {
            Some(format!("skill:{aid}:{}", path.display()))
        } else if let Some((aid, name)) = &self.selected_mcp_key {
            Some(format!("mcp:{aid}:{name}"))
        } else if let Some(id) = &self.selected_store_skill_id {
            Some(format!("store-skill:{id}"))
        } else {
            self.selected_store_mcp_id
                .as_ref()
                .map(|id| format!("store-mcp:{id}"))
        }
    }

    fn has_background_activity(&self) -> bool {
        (self.loading && !self.initial_scan_done)
            || self.updating_in_progress
            || self.checking_updates
            || self.backup_op_in_progress
            || self.managed_op_in_progress
            || self.batch_probe_active
            || self.batch_delete_in_progress
    }

    fn has_auto_dismiss_banner(&self) -> bool {
        matches!(&self.status_banner, Some((_, false))) && self.status_banner_set_at.is_some()
    }

    fn has_active_animations(&self) -> bool {
        let now = self.anim_now;
        self.sidebar_width_anim.is_animating(now)
            || self.drawer_width_anim.is_animating(now)
            || (self.active_modal.is_some() && self.modal_anim.is_animating(now))
            || self.app_auto_check_anim.is_animating(now)
            || self.matrix_batch_bar_anim.is_animating(now)
            || self.has_background_activity()
            || self.has_auto_dismiss_banner()
    }

    pub fn is_network_settings_dirty(&self) -> bool {
        let draft_token = self.settings_github_token.trim();
        let saved_token = self.settings.github_token.as_deref().unwrap_or("").trim();
        let draft_proxy = self.settings_http_proxy.trim();
        let saved_proxy = self.settings.http_proxy.as_deref().unwrap_or("").trim();
        draft_token != saved_token || draft_proxy != saved_proxy
    }

    pub fn drawer_width(&self) -> f32 {
        (self.window_width * 0.31).clamp(340.0, 460.0)
    }

    pub fn main_content_width(&self) -> f32 {
        let drawer = self.current_drawer_width();
        let sidebar_w = self.current_sidebar_width();
        let sash = if !self.settings.sidebar_collapsed && sidebar_w >= 155.0 {
            6.0
        } else {
            0.0
        };
        (self.window_width - sidebar_w - sash - drawer - 36.0).max(520.0)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let open_sub = window::open_events().map(Message::WindowOpened);
        let close_sub = window::close_requests().map(Message::WindowCloseRequested);
        let resize_sub =
            window::resize_events().map(|(id, size)| Message::WindowResized(id, size.width, size.height));
        let tray_sub = Subscription::run_with_id(
            "skills-manager-system-tray",
            iced::stream::channel(16, |mut output| async move {
                let mut rx = subscribe_tray_actions();
                loop {
                    match rx.recv().await {
                        Ok(act) => {
                            if output.send(Message::TrayEvent(act)).await.is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            }),
        );

        let mut subs = vec![open_sub, close_sub, resize_sub, tray_sub];

        if self.sidebar_resizing {
            let drag_sub = event::listen_with(|evt, _status, _window_id| match evt {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Message::SidebarResizeMove(position.x))
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                | Event::Window(window::Event::Unfocused) => Some(Message::SidebarResizeEnd),
                _ => None,
            });
            subs.push(drag_sub);
        }

        if self.active_modal.is_some() || self.has_open_drawer() {
            let esc_sub = event::listen_with(|evt, _status, _window_id| match evt {
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                }) => Some(Message::EscapePressed),
                _ => None,
            });
            subs.push(esc_sub);
        }

        if self.has_active_animations() {
            subs.push(window::frames().map(Message::AnimationTick));
        }

        if self.watcher_enabled && !self.watch_plan.is_empty() {
            let plan = self.watch_plan.clone();
            let sub_id = (
                self.watch_generation,
                self.active_scope.stable_id(),
                plan.recursive_dirs.len(),
                plan.shallow_dirs.len(),
                plan.shallow_targets.len(),
            );
            let watch_sub = Subscription::run_with_id(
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
            );
            subs.push(watch_sub);
        }

        Subscription::batch(subs)
    }

    fn start_background_update(&mut self, label: String) {
        self.active_update_jobs += 1;
        self.updating_in_progress = true;
        self.active_update_label = Some(label);
        self.active_modal = None;
    }

    fn finish_background_update(&mut self) {
        self.active_update_jobs = self.active_update_jobs.saturating_sub(1);
        self.updating_in_progress = self.active_update_jobs > 0;
        if self.active_update_jobs == 0 {
            self.active_update_label = None;
        }
    }

    fn mark_skills_synced_in_report(&mut self, synced: &[(String, String, Option<String>)]) {
        for (agent_id, canonical_key, latest_commit) in synced {
            if let Some(st) = self
                .update_report
                .skills
                .get_mut(&(agent_id.clone(), canonical_key.clone()))
            {
                st.kind = SkillUpdateKind::UpToDate;
                st.locally_modified = false;
                if let Some(sha) = latest_commit {
                    st.current_commit = Some(sha.clone());
                    st.latest_commit = Some(sha.clone());
                } else if let Some(lat) = st.latest_commit.clone() {
                    st.current_commit = Some(lat);
                }
            }
        }
    }

    fn mark_mcps_synced_in_report(&mut self, synced: &[(String, String, Option<String>)]) {
        for (agent_id, canonical_key, latest_ver) in synced {
            if let Some(st) = self
                .update_report
                .mcps
                .get_mut(&(agent_id.clone(), canonical_key.clone()))
            {
                st.kind = McpUpdateKind::UpToDate;
                if let Some(ver) = latest_ver {
                    st.current_version = Some(ver.clone());
                    st.latest_version = Some(ver.clone());
                } else if let Some(lat) = st.latest_version.clone() {
                    st.current_version = Some(lat);
                }
            }
        }
    }

    fn persist_settings(&mut self) {
        if let Err(err) = self.engine.save_settings(&self.settings) {
            self.status_banner = Some((err.to_string(), true));
        }
    }

    fn load_skill_preview(&mut self, skill_dir: &Path) {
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

    pub fn count_actionable_updates(&self, agent_filter: Option<&str>) -> usize {
        let sk_cnt = self
            .update_report
            .skills
            .values()
            .filter(|st| {
                agent_filter.is_none_or(|aid| st.agent_id == aid) && st.has_actionable_update()
            })
            .count();
        let mcp_cnt = self
            .update_report
            .mcps
            .values()
            .filter(|st| {
                agent_filter.is_none_or(|aid| st.agent_id == aid) && st.has_actionable_update()
            })
            .count();
        sk_cnt + mcp_cnt
    }

    /// 查找当前作用域内与指定商店 Skill 条目匹配的已安装本地副本（排除只读插件副本）
    pub fn matching_installed_skills(&self, item: &StoreSkillItem) -> Vec<SkillEntry> {
        let mut candidate_dirs: Vec<String> = Vec::new();
        let mut push_dir = |d: &str| {
            let trimmed = d.trim();
            if !trimmed.is_empty()
                && !candidate_dirs
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(trimmed))
            {
                candidate_dirs.push(trimmed.to_string());
            }
        };
        push_dir(&item.dir_name);
        if let Some(sp) = &item.subpath {
            if let Some(tail) = sp.trim_matches('/').rsplit('/').next() {
                push_dir(tail);
            }
        }
        if let Some((owner, _)) = item.repo.split_once('/') {
            for alias in derive_skill_dir_aliases(owner, &item.dir_name) {
                push_dir(&alias);
            }
        }

        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for sk in &self.snapshot.skills {
            if sk.origin.is_read_only() {
                continue;
            }
            let by_dir = candidate_dirs
                .iter()
                .any(|d| sk.dir_name.eq_ignore_ascii_case(d));
            let by_source = self
                .sources_registry
                .skills
                .get(&skill_source_key(&self.active_scope, &sk.agent_id, &sk.dir_name))
                .is_some_and(|rec| rec.store_item_id.as_deref() == Some(item.id.as_str()));
            if (by_dir || by_source) && seen.insert((sk.agent_id.clone(), sk.path.clone())) {
                out.push(sk.clone());
            }
        }
        out
    }

    /// 查找当前作用域内与指定商店 MCP 条目匹配的已安装服务配置
    pub fn matching_installed_mcps(&self, item: &StoreMcpItem) -> Vec<McpServerEntry> {
        let pkg_ids: Vec<&str> = item
            .install_options
            .iter()
            .filter_map(|o| o.package_identifier.as_deref())
            .filter(|s| !s.trim().is_empty())
            .collect();

        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for m in &self.snapshot.mcp_servers {
            let by_name = m.name.eq_ignore_ascii_case(&item.suggested_name);
            let by_source = self
                .sources_registry
                .mcps
                .get(&mcp_source_key(&self.active_scope, &m.agent_id, &m.name))
                .is_some_and(|rec| match &rec.source {
                    McpSourceKind::OfficialRegistry {
                        registry_name,
                        package_identifier,
                        ..
                    } => {
                        item.official_registry_name
                            .as_deref()
                            .is_some_and(|r| r.eq_ignore_ascii_case(registry_name))
                            || package_identifier
                                .as_deref()
                                .is_some_and(|pid| pkg_ids.iter().any(|p| p.eq_ignore_ascii_case(pid)))
                    }
                    McpSourceKind::RemoteRegistry { registry_name } => item
                        .official_registry_name
                        .as_deref()
                        .is_some_and(|r| r.eq_ignore_ascii_case(registry_name)),
                    McpSourceKind::NpmPackage { package_name }
                    | McpSourceKind::PypiPackage { package_name } => {
                        pkg_ids.iter().any(|p| p.eq_ignore_ascii_case(package_name))
                    }
                    McpSourceKind::DockerImage { image } => {
                        pkg_ids.iter().any(|p| p.eq_ignore_ascii_case(image))
                    }
                    McpSourceKind::LocalGit { .. } => false,
                });
            let by_inferred = if !by_name && !by_source && !pkg_ids.is_empty() {
                infer_mcp_source(m).is_some_and(|(kind, _)| match kind {
                    McpSourceKind::NpmPackage { package_name }
                    | McpSourceKind::PypiPackage { package_name } => {
                        pkg_ids.iter().any(|p| p.eq_ignore_ascii_case(&package_name))
                    }
                    McpSourceKind::DockerImage { image } => {
                        pkg_ids.iter().any(|p| p.eq_ignore_ascii_case(&image))
                    }
                    _ => false,
                })
            } else {
                false
            };

            if (by_name || by_source || by_inferred)
                && seen.insert((m.agent_id.clone(), m.name.to_ascii_lowercase()))
            {
                out.push(m.clone());
            }
        }
        out
    }

    pub fn has_store_skill_update(&self, installed: &[SkillEntry]) -> bool {
        installed.iter().any(|sk| {
            self.update_report
                .skills
                .get(&(sk.agent_id.clone(), sk.canonical_key()))
                .is_some_and(SkillUpdateStatus::has_actionable_update)
        })
    }

    pub fn has_store_mcp_update(&self, installed: &[McpServerEntry]) -> bool {
        installed.iter().any(|m| {
            self.update_report
                .mcps
                .get(&(m.agent_id.clone(), m.canonical_key()))
                .is_some_and(McpUpdateStatus::has_actionable_update)
        })
    }

    pub fn count_uninstalled_skill_agents(&self, installed: &[SkillEntry]) -> usize {
        let installed_ids: HashSet<&str> = installed.iter().map(|s| s.agent_id.as_str()).collect();
        self.snapshot
            .agents
            .iter()
            .filter(|a| a.detected && a.supports_skills() && !installed_ids.contains(a.id.as_str()))
            .count()
    }

    pub fn count_uninstalled_mcp_agents(&self, installed: &[McpServerEntry]) -> usize {
        let installed_ids: HashSet<&str> = installed.iter().map(|m| m.agent_id.as_str()).collect();
        self.snapshot
            .agents
            .iter()
            .filter(|a| a.detected && a.supports_mcp() && !installed_ids.contains(a.id.as_str()))
            .count()
    }

    fn dispatch_store_skill_preview(&mut self, id: String, force_refresh: bool) -> Task<Message> {
        self.selected_store_skill_id = Some(id.clone());
        self.selected_store_mcp_id = None;
        self.selected_skill_key = None;
        self.selected_mcp_key = None;
        self.store_skill_preview = None;
        self.store_skill_preview_md.clear();
        self.store_skill_preview_error = None;

        let Some(item) = self.skill_store_items.iter().find(|it| it.id == id).cloned() else {
            return Task::none();
        };
        self.store_skill_preview_loading = true;
        let paths = self.engine.paths.clone();
        let settings = self.settings.clone();
        Task::perform(
            async move {
                let res = fetch_skill_preview(&paths, &settings, &item, force_refresh)
                    .await
                    .map_err(|e| e.to_string());
                (id, res)
            },
            |(id, res)| Message::StoreSkillPreviewLoaded(id, res),
        )
    }

    fn open_update_mcp_modal_with_peers(
        &mut self,
        entry: McpServerEntry,
        status: McpUpdateStatus,
        extra_peers: Vec<McpServerEntry>,
    ) {
        let primary_agent_name = self
            .snapshot
            .agents
            .iter()
            .find(|a| a.id == entry.agent_id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| entry.agent_id.clone());

        let mut seen = HashSet::new();
        seen.insert((entry.agent_id.clone(), entry.canonical_key()));

        let mut all_peers = Vec::new();
        for peer in extra_peers {
            if seen.insert((peer.agent_id.clone(), peer.canonical_key())) {
                all_peers.push(peer);
            }
        }
        for peer in find_linked_mcp_peers(
            &self.sources_registry,
            &self.active_scope,
            &self.snapshot.mcp_servers,
            &entry,
        ) {
            if seen.insert((peer.agent_id.clone(), peer.canonical_key())) {
                all_peers.push(peer.clone());
            }
        }

        let linked_peers = all_peers
            .into_iter()
            .map(|p| {
                let peer_name = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == p.agent_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| p.agent_id.clone());
                LinkedMcpPeerChoice {
                    agent_id: p.agent_id.clone(),
                    agent_name: peer_name,
                    entry: p,
                    selected: true,
                }
            })
            .collect();

        self.active_modal = Some(ActiveModal::UpdateMcp(Box::new(UpdateMcpModalState {
            primary_agent_name,
            primary_entry: entry,
            status,
            linked_peers,
            running: false,
            error: None,
        })));
    }

    fn dispatch_skill_store_query(&mut self, force_refresh: bool) -> Task<Message> {
        self.skill_store_loading = true;
        self.skill_store_loaded = true;
        let paths = self.engine.paths.clone();
        let settings = self.settings.clone();
        let query = self.skill_store_query.clone();
        let filter = self.skill_store_source_filter.clone();
        Task::perform(
            async move {
                query_skills_store(&paths, &settings, &query, filter.as_deref(), force_refresh).await
            },
            Message::SkillStoreLoaded,
        )
    }

    fn dispatch_mcp_store_query(
        &mut self,
        cursor: Option<String>,
        append: bool,
        force_refresh: bool,
    ) -> Task<Message> {
        self.mcp_store_loading = true;
        self.mcp_store_loaded = true;
        let paths = self.engine.paths.clone();
        let settings = self.settings.clone();
        let query = self.mcp_store_query.clone();
        let filter = self.mcp_store_source_filter.clone();
        Task::perform(
            async move {
                let response = query_mcp_store(
                    &paths,
                    &settings,
                    &query,
                    filter.as_deref(),
                    cursor.as_deref(),
                    force_refresh,
                )
                .await;
                (append, response)
            },
            |(append, response)| Message::McpStoreLoaded { append, response },
        )
    }

    fn dispatch_update_check(&mut self, mark_auto_check: bool) -> Task<Message> {
        self.checking_updates = true;
        let paths = self.engine.paths.clone();
        let settings = self.settings.clone();
        let snapshot = self.snapshot.clone();
        Task::perform(
            async move { check_workspace_updates(&paths, &settings, &snapshot, mark_auto_check).await },
            Message::UpdatesChecked,
        )
    }

    fn record_provenance_for_installed_skill(
        &self,
        job: &PendingCopyJob,
        target_agent: &skills_manager_core::AgentProfile,
        installed_dir_name: &str,
        target_path: &Path,
    ) {
        let scanned_hash = skills_manager_core::skills::compute_skill_scan_hash(target_path);

        if let Some(prov) = &job.record_source {
            let _ = self.engine.record_skill_source(SkillSourceRecord {
                scope_id: job.target_scope.stable_id(),
                agent_id: target_agent.id.clone(),
                dir_name: installed_dir_name.to_string(),
                git_url: prov.git_url.clone(),
                github_owner_repo: prov.github_owner_repo.clone(),
                branch: prov.branch.clone(),
                subpath: prov.subpath.clone(),
                installed_commit: prov.commit_sha.clone(),
                installed_content_hash: scanned_hash,
                store_item_id: prov.store_item_id.clone(),
                updated_at: chrono::Utc::now(),
            });
        } else if let Some((from_scope, from_agent, from_dir)) = &job.inherit_from {
            let _ = skills_manager_core::updater::inherit_skill_source(
                &self.engine.paths,
                from_scope,
                from_agent,
                from_dir,
                &job.target_scope,
                &target_agent.id,
                installed_dir_name,
                &scanned_hash,
            );
        }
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
                Ok(CopyOutcome::Installed { target_path, .. }) => {
                    self.record_provenance_for_installed_skill(
                        &job,
                        &target_agent,
                        &job.dir_name,
                        &target_path,
                    );
                    self.batch_copy_stats.installed += 1;
                }
                Ok(CopyOutcome::SkippedIdentical { .. }) => {
                    self.batch_copy_stats.skipped_identical += 1
                }
                Ok(CopyOutcome::Renamed {
                    new_dir_name,
                    target_path,
                    ..
                }) => {
                    self.record_provenance_for_installed_skill(
                        &job,
                        &target_agent,
                        &new_dir_name,
                        &target_path,
                    );
                    self.batch_copy_stats.renamed += 1;
                }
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
        if let Message::AnimationTick(now) = message {
            self.anim_now = now;
            if self.drawer_closing
                && !self.drawer_width_anim.is_animating(now)
                && self.drawer_width_anim.value(now) <= 1.0
            {
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.selected_store_skill_id = None;
                self.selected_store_mcp_id = None;
                self.preview_items.clear();
                self.drawer_closing = false;
            }
            if matches!(&self.status_banner, Some((_, false)))
                && self
                    .status_banner_set_at
                    .is_some_and(|t| now.saturating_duration_since(t) >= Duration::from_millis(4500))
            {
                self.status_banner = None;
                self.status_banner_set_at = None;
            }
            return Task::none();
        }

        let is_window_resize = matches!(message, Message::WindowResized(..));
        let prev_has_modal = self.active_modal.is_some();
        let prev_drawer_id = self.current_drawer_identity();
        let prev_banner = self.status_banner.clone();

        let task = self.update_inner(message);

        let now = Instant::now();
        self.anim_now = now;

        // 1. 状态提示条变更（成功消息 4.5 秒后平滑倒计时自动收起，错误消息保持常驻）
        if self.status_banner != prev_banner {
            self.status_banner_set_at = self.status_banner.as_ref().map(|_| now);
        }

        // 2. 弹窗遮罩淡入动画（170ms）
        if !prev_has_modal && self.active_modal.is_some() {
            self.modal_anim.set_immediate(0.0, now);
            self.modal_anim
                .set_target(1.0, now, Duration::from_millis(170));
        }

        // 3. 侧边栏折叠/展开与宽度重置过渡动画（手动拖拽实时跟手无延迟）
        let target_sidebar_w = self.sidebar_width();
        if self.sidebar_resizing || is_window_resize {
            self.sidebar_width_anim.set_immediate(target_sidebar_w, now);
        } else if (self.sidebar_width_anim.target() - target_sidebar_w).abs() > 0.5 {
            self.sidebar_width_anim
                .set_target(target_sidebar_w, now, Duration::from_millis(220));
        }

        // 4. 右侧详情抽屉滑入 / 滑出过渡动画（180~200ms）
        let curr_drawer_id = self.current_drawer_identity();
        if curr_drawer_id.is_none() || curr_drawer_id != prev_drawer_id {
            self.drawer_closing = false;
        }
        let drawer_open = !self.drawer_closing && curr_drawer_id.is_some();
        let target_drawer_w = if drawer_open { self.drawer_width() } else { 0.0 };
        if is_window_resize && drawer_open {
            self.drawer_width_anim.set_immediate(target_drawer_w, now);
        } else if (self.drawer_width_anim.target() - target_drawer_w).abs() > 0.5 {
            if drawer_open {
                self.drawer_width_anim
                    .set_target(target_drawer_w, now, Duration::from_millis(200));
            } else if self.drawer_closing {
                self.drawer_width_anim
                    .set_target(0.0, now, Duration::from_millis(180));
            } else {
                self.drawer_width_anim.set_immediate(0.0, now);
            }
        }

        // 5. 设置页自动更新胶囊开关平滑过渡（180ms）
        let target_auto_check = if self.settings.app_auto_check_updates {
            1.0
        } else {
            0.0
        };
        if (self.app_auto_check_anim.target() - target_auto_check).abs() > 0.01 {
            self.app_auto_check_anim
                .set_target(target_auto_check, now, Duration::from_millis(180));
        }

        // 6. Matrix 批量操作条平滑展开过渡（170ms）
        let matrix_has_sel = match self.matrix_tab {
            MatrixTab::Skills => !self.matrix_selected_skills.is_empty(),
            MatrixTab::Mcp => !self.matrix_selected_mcps.is_empty(),
        };
        let target_batch_bar = if matrix_has_sel { 1.0 } else { 0.0 };
        if (self.matrix_batch_bar_anim.target() - target_batch_bar).abs() > 0.01 {
            self.matrix_batch_bar_anim
                .set_target(target_batch_bar, now, Duration::from_millis(170));
        }

        task
    }

    fn update_inner(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AnimationTick(_) => Task::none(),
            Message::EscapePressed => {
                if self.active_modal.is_some() {
                    let can_dismiss = !self.managed_op_in_progress
                        && !self.batch_delete_in_progress
                        && !matches!(&self.active_modal, Some(ActiveModal::Conflict(_)));
                    if can_dismiss {
                        self.active_modal = None;
                    }
                } else if self.has_open_drawer() {
                    self.drawer_closing = true;
                }
                Task::none()
            }
            Message::WorkspaceScanned(snap) => {
                self.loading = false;
                self.initial_scan_done = true;
                self.skill_diffs = CoreEngine::skill_diff_map(&snap.skills);
                let new_plan = WatchPlan::for_agents(&self.engine.paths, &snap.agents);
                if new_plan != self.watch_plan {
                    self.watch_plan = new_plan;
                    self.watch_generation = self.watch_generation.wrapping_add(1);
                }
                self.snapshot = snap;
                self.backups = self.engine.list_manual_backups().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                self.sources_registry = self.engine.load_sources().unwrap_or_default();
                if let MainNav::Agent(aid) = &self.nav {
                    if !self.snapshot.agents.iter().any(|a| &a.id == aid) {
                        self.nav = MainNav::Matrix;
                        self.selected_skill_key = None;
                        self.selected_mcp_key = None;
                        self.batch_selected_keys.clear();
                    }
                }
                let live_skill_pairs: HashSet<(String, PathBuf)> = self
                    .snapshot
                    .skills
                    .iter()
                    .map(|sk| (sk.agent_id.clone(), sk.path.clone()))
                    .collect();
                self.batch_selected_keys
                    .retain(|k| live_skill_pairs.contains(k));
                if let Some((aid, path)) = &self.selected_skill_key {
                    let exists = self
                        .snapshot
                        .skills
                        .iter()
                        .chain(self.snapshot.hub_only_skills.iter())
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
                        .chain(self.snapshot.hub_only_mcps.iter())
                        .any(|m| &m.agent_id == aid && &m.name == name);
                    if !exists {
                        self.selected_mcp_key = None;
                    }
                }
                let live_skill_keys: HashSet<String> = self
                    .snapshot
                    .skills
                    .iter()
                    .chain(self.snapshot.hub_only_skills.iter())
                    .map(|sk| sk.canonical_key())
                    .collect();
                self.matrix_selected_skills
                    .retain(|k| live_skill_keys.contains(k));
                let live_mcp_keys: HashSet<String> = self
                    .snapshot
                    .mcp_servers
                    .iter()
                    .chain(self.snapshot.hub_only_mcps.iter())
                    .map(|m| m.canonical_key())
                    .collect();
                self.matrix_selected_mcps
                    .retain(|k| live_mcp_keys.contains(k));
                let mut follow_tasks: Vec<Task<Message>> = Vec::new();
                // 首次启动时按冷却策略后台静默检查 Skills/MCP 更新（不阻塞界面）
                if !self.auto_check_dispatched
                    && (!self.snapshot.skills.is_empty() || !self.snapshot.mcp_servers.is_empty())
                    && self.engine.should_run_auto_check(&self.settings)
                {
                    self.auto_check_dispatched = true;
                    follow_tasks.push(self.dispatch_update_check(true));
                }
                // 首次启动时按应用更新设置静默检查应用新版本（12 小时冷却）
                if !self.auto_app_update_dispatched && self.settings.app_auto_check_updates {
                    let due = self
                        .settings
                        .app_last_update_check
                        .map(|ts| chrono::Utc::now() - ts >= chrono::Duration::hours(12))
                        .unwrap_or(true);
                    self.auto_app_update_dispatched = true;
                    if due {
                        follow_tasks.push(self.dispatch_app_update_check());
                    }
                }
                if follow_tasks.is_empty() {
                    Task::none()
                } else {
                    Task::batch(follow_tasks)
                }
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
                self.active_modal = None;
                self.pending_copy_queue.clear();
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.batch_selected_keys.clear();
                self.preview_items.clear();
                self.update_report = WorkspaceUpdateReport::default();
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
                self.batch_selected_keys.clear();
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
                self.nav = nav.clone();
                // 切换侧边栏任意页面时自动关闭可能停留的弹窗，防止界面被弹窗锁死
                self.active_modal = None;
                self.pending_copy_queue.clear();
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.selected_store_skill_id = None;
                self.selected_store_mcp_id = None;
                self.batch_selected_keys.clear();
                self.preview_items.clear();
                match nav {
                    MainNav::SkillStore if !self.skill_store_loaded => {
                        self.dispatch_skill_store_query(false)
                    }
                    MainNav::McpStore if !self.mcp_store_loaded => {
                        self.dispatch_mcp_store_query(None, false, false)
                    }
                    MainNav::Settings => {
                        self.backups = self.engine.list_manual_backups().unwrap_or_default();
                        self.storage_stats = self.engine.storage_stats();
                        self.settings_github_token =
                            self.settings.github_token.clone().unwrap_or_default();
                        self.settings_http_proxy =
                            self.settings.http_proxy.clone().unwrap_or_default();
                        self.settings_error = None;
                        self.settings_source_error = None;
                        self.confirm_clear_backups = false;
                        Task::none()
                    }
                    _ => Task::none(),
                }
            }
            Message::SelectAgentTab(tab) => {
                self.agent_tab = tab;
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.batch_selected_keys.clear();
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
            Message::SelectSkill(agent_id, _dir_name, path) => {
                self.load_skill_preview(&path);
                self.selected_skill_key = Some((agent_id, path));
                self.selected_mcp_key = None;
                Task::none()
            }
            Message::CloseDetail => {
                if self.has_any_drawer_selection() {
                    self.drawer_closing = true;
                } else {
                    self.selected_skill_key = None;
                    self.selected_mcp_key = None;
                    self.selected_store_skill_id = None;
                    self.selected_store_mcp_id = None;
                    self.preview_items.clear();
                    self.drawer_closing = false;
                }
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
                        let was_managed = skill.origin.is_managed();
                        let new_link_kind = if was_managed && target_enabled {
                            skills_manager_core::safety::detect_link_kind(&new_path)
                        } else {
                            None
                        };
                        // 原地实时更新当前条目状态与路径，无需全页刷新与滚动回顶
                        if let Some(entry) = self
                            .snapshot
                            .skills
                            .iter_mut()
                            .find(|sk| sk.agent_id == agent_id && sk.path == path)
                        {
                            entry.enabled = target_enabled;
                            entry.path = new_path.clone();
                            if let SkillOrigin::Managed { link_kind, .. } = &mut entry.origin {
                                *link_kind = new_link_kind;
                            }
                        }
                        if self
                            .batch_selected_keys
                            .remove(&(agent_id.clone(), path.clone()))
                        {
                            self.batch_selected_keys
                                .insert((agent_id.clone(), new_path.clone()));
                        }
                        if let Some((sel_aid, sel_path)) = &self.selected_skill_key {
                            if sel_aid == &agent_id && sel_path == &path {
                                self.selected_skill_key = Some((agent_id.clone(), new_path));
                            }
                        }
                        self.skill_diffs = CoreEngine::skill_diff_map(&self.snapshot.skills);
                        self.last_internal_write = Some(Instant::now());
                        let verb = match (was_managed, target_enabled) {
                            (true, true) => "已启用（已创建软链接）",
                            (true, false) => "已禁用（已移除软链接，中心仓保留）",
                            (false, true) => "已启用",
                            (false, false) => "已禁用（已移入隔离仓）",
                        };
                        self.status_banner =
                            Some((format!("{}: {}", verb, skill.display_name), false));
                        if was_managed {
                            self.trigger_quiet_rescan()
                        } else {
                            Task::none()
                        }
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::ToggleSkillBatchSelect(agent_id, path) => {
                let key = (agent_id, path);
                if !self.batch_selected_keys.remove(&key) {
                    self.batch_selected_keys.insert(key);
                }
                Task::none()
            }
            Message::SelectAllVisibleSkills => {
                if let MainNav::Agent(aid) = &self.nav {
                    let keys: Vec<(String, PathBuf)> = self
                        .visible_skills_for_agent(aid)
                        .into_iter()
                        .map(|sk| (sk.agent_id.clone(), sk.path.clone()))
                        .collect();
                    for k in keys {
                        self.batch_selected_keys.insert(k);
                    }
                }
                Task::none()
            }
            Message::ClearSkillBatchSelect => {
                self.batch_selected_keys.clear();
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
                let active_aid = match &self.nav {
                    MainNav::Agent(aid) => Some(aid.as_str()),
                    _ => None,
                };
                let sources: Vec<SkillEntry> = self
                    .snapshot
                    .skills
                    .iter()
                    .filter(|sk| {
                        active_aid.is_none_or(|aid| sk.agent_id == aid)
                            && self
                                .batch_selected_keys
                                .contains(&(sk.agent_id.clone(), sk.path.clone()))
                    })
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
                            inherit_from: Some((
                                src.scope.clone(),
                                src.agent_id.clone(),
                                src.dir_name.clone(),
                            )),
                            record_source: None,
                        });
                    }
                }
                self.batch_selected_keys.clear();
                self.drain_copy_queue(None)
            }
            Message::MatrixQuickInstall {
                source_path,
                dir_name,
                target_agent_id,
            } => {
                let inherit_from = self
                    .snapshot
                    .skills
                    .iter()
                    .find(|sk| sk.path == source_path)
                    .map(|sk| (sk.scope.clone(), sk.agent_id.clone(), sk.dir_name.clone()));
                self.batch_copy_stats = BatchCopyStats::default();
                self.pending_copy_queue.clear();
                self.pending_copy_queue.push_back(PendingCopyJob {
                    source_dir: source_path,
                    dir_name,
                    target_agent_id,
                    target_scope: self.active_scope.clone(),
                    inherit_from,
                    record_source: None,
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
                        self.batch_selected_keys
                            .remove(&(modal.skill.agent_id.clone(), modal.skill.path.clone()));
                        let msg = if modal.skill.origin.is_managed() {
                            format!("已取消 {} 的托管关联（中心仓保留）", modal.skill.display_name)
                        } else if matches!(modal.skill.origin, SkillOrigin::Symlink { .. }) {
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
            Message::OpenBatchDeleteModal => {
                let active_aid = match &self.nav {
                    MainNav::Agent(aid) => Some(aid.as_str()),
                    _ => None,
                };
                let skills: Vec<SkillEntry> = self
                    .snapshot
                    .skills
                    .iter()
                    .filter(|sk| {
                        active_aid.is_none_or(|aid| sk.agent_id == aid)
                            && self
                                .batch_selected_keys
                                .contains(&(sk.agent_id.clone(), sk.path.clone()))
                            && !sk.origin.is_read_only()
                    })
                    .cloned()
                    .collect();
                if skills.is_empty() {
                    return Task::none();
                }
                self.active_modal = Some(ActiveModal::BatchDeleteSkills(BatchDeleteModalState {
                    skills,
                }));
                Task::none()
            }
            Message::ConfirmBatchDeleteSkills { permanent } => {
                if self.batch_delete_in_progress {
                    return Task::none();
                }
                let Some(ActiveModal::BatchDeleteSkills(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                self.batch_delete_in_progress = true;
                let engine = self.engine.clone();
                let skills = modal.skills;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut deleted = 0usize;
                            let mut removed_keys = Vec::new();
                            let mut errors = Vec::new();
                            for sk in skills {
                                match engine.delete_skill(&sk, permanent) {
                                    Ok(()) => {
                                        deleted += 1;
                                        removed_keys.push((sk.agent_id, sk.path));
                                    }
                                    Err(e) => {
                                        errors.push(format!("{}: {e}", sk.display_name));
                                    }
                                }
                            }
                            (deleted, removed_keys, errors)
                        })
                        .await
                        .unwrap_or_else(|e| (0, Vec::new(), vec![format!("批量删除任务中断: {e}")]))
                    },
                    move |(deleted, removed_keys, errors)| Message::BatchDeleteSkillsFinished {
                        deleted,
                        removed_keys,
                        errors,
                        permanent,
                    },
                )
            }
            Message::BatchDeleteSkillsFinished {
                deleted,
                removed_keys,
                errors,
                permanent,
            } => {
                self.batch_delete_in_progress = false;
                for k in &removed_keys {
                    self.batch_selected_keys.remove(k);
                    if self.selected_skill_key.as_ref() == Some(k) {
                        self.selected_skill_key = None;
                        self.preview_items.clear();
                    }
                }
                let mut parts = Vec::new();
                if deleted > 0 {
                    let msg = match (self.settings.language, permanent) {
                        (Language::ZhCn, true) => format!("已彻底删除 {deleted} 个 Skills"),
                        (Language::ZhCn, false) => format!("已移入系统回收站 {deleted} 个 Skills"),
                        (Language::EnUs, true) => format!("Permanently deleted {deleted} skill(s)"),
                        (Language::EnUs, false) => format!("Moved {deleted} skill(s) to Trash"),
                    };
                    parts.push(msg);
                }
                if !errors.is_empty() {
                    parts.push(format!("失败 {}: {}", errors.len(), errors[0]));
                }
                if !parts.is_empty() {
                    self.status_banner = Some((parts.join(" · "), !errors.is_empty()));
                }
                self.trigger_rescan()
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
                self.modal_fetch_seq = self.modal_fetch_seq.wrapping_add(1);
                let seq = self.modal_fetch_seq;
                self.active_modal = Some(ActiveModal::InstallSkill(InstallModalState {
                    tab: InstallTab::Local,
                    git_url: String::new(),
                    fetching: false,
                    fetch_seq: seq,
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
            Message::InstallLocalPicked(Some(path)) => {
                self.modal_fetch_seq = self.modal_fetch_seq.wrapping_add(1);
                let seq = self.modal_fetch_seq;
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.fetch_seq = seq;
                    m.fetching = true;
                    m.error = None;
                }
                Task::perform(
                    async move {
                        skills_manager_core::skills::inspect_local_source(&path)
                            .map(Arc::new)
                            .map_err(|e| e.to_string())
                    },
                    move |res| Message::InstallBundleReady(seq, res),
                )
            }
            Message::InstallLocalPicked(None) => Task::none(),
            Message::InstallGitUrlChanged(url) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    m.git_url = url;
                    m.error = None;
                }
                Task::none()
            }
            Message::InstallFetchGit => {
                self.modal_fetch_seq = self.modal_fetch_seq.wrapping_add(1);
                let seq = self.modal_fetch_seq;
                let url = match &mut self.active_modal {
                    Some(ActiveModal::InstallSkill(m)) => {
                        m.fetching = true;
                        m.fetch_seq = seq;
                        m.error = None;
                        m.git_url.clone()
                    }
                    _ => return Task::none(),
                };
                let settings = self.settings.clone();
                Task::perform(
                    async move {
                        skills_manager_core::skills::fetch_git_source_with_settings(&url, &settings)
                            .await
                            .map(Arc::new)
                            .map_err(|e| e.to_string())
                    },
                    move |res| Message::InstallBundleReady(seq, res),
                )
            }
            Message::InstallBundleReady(seq, res) => {
                if let Some(ActiveModal::InstallSkill(m)) = &mut self.active_modal {
                    if m.fetch_seq != seq {
                        return Task::none();
                    }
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
                    let record_source = bundle.git_spec.as_ref().map(|spec| {
                        let subpath = if cand.rel_path == "." {
                            spec.subpath.clone()
                        } else {
                            match &spec.subpath {
                                Some(base) => {
                                    Some(format!("{}/{}", base.trim_end_matches('/'), cand.rel_path))
                                }
                                None => Some(cand.rel_path.clone()),
                            }
                        };
                        PendingSkillProvenance {
                            git_url: spec.clone_url.clone(),
                            github_owner_repo: spec.github_owner_repo.clone(),
                            branch: spec.branch.clone(),
                            subpath,
                            commit_sha: bundle.commit_sha.clone(),
                            store_item_id: None,
                        }
                    });
                    for target_id in &modal.target_agent_ids {
                        self.pending_copy_queue.push_back(PendingCopyJob {
                            source_dir: cand.source_dir.clone(),
                            dir_name: cand.dir_name.clone(),
                            target_agent_id: target_id.clone(),
                            target_scope: self.active_scope.clone(),
                            inherit_from: None,
                            record_source: record_source.clone(),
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
                        match self.engine.create_skill_template_in_scope(
                            &self.active_scope,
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
                        let mut is_managed = false;
                        if let Some(srv) = self
                            .snapshot
                            .mcp_servers
                            .iter_mut()
                            .find(|m| m.agent_id == agent_id && m.name == server_name)
                        {
                            is_managed = srv.managed;
                            srv.enabled = target_enabled;
                            srv.disabled_via_stash = !target_enabled
                                && !srv.managed
                                && agent.mcp_toggle == McpToggleCapability::ManagedStash;
                        }
                        self.last_internal_write = Some(Instant::now());
                        let verb = match (is_managed, target_enabled) {
                            (true, true) => "已启用托管 MCP（已同步配置）",
                            (true, false) => "已禁用托管 MCP（已从配置移除，中心仓保留）",
                            (false, true) => "已启用 MCP",
                            (false, false) => "已禁用 MCP",
                        };
                        self.status_banner = Some((format!("{verb}: {server_name}"), false));
                        self.trigger_quiet_rescan()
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
                            Some((format!("已删除 MCP: {server_name}"), false));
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
                let settings = self.settings.clone();
                Task::perform(
                    async move {
                        skills_manager_core::mcp::probe_mcp_server_with_settings(
                            &entry,
                            Some(&settings),
                        )
                        .await
                    },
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
                // 若多个 Agent 共享同配置 MCP（如中心托管模式），镜像同步探活结果至全部同源条目
                let probed_transport = self
                    .snapshot
                    .mcp_servers
                    .iter()
                    .chain(self.snapshot.hub_only_mcps.iter())
                    .find(|m| m.agent_id == result.agent_id && m.name == result.server_name)
                    .map(|m| m.transport.clone());
                if let Some(tr) = probed_transport {
                    let target_ckey = result.server_name.to_ascii_lowercase();
                    for peer in self
                        .snapshot
                        .mcp_servers
                        .iter()
                        .chain(self.snapshot.hub_only_mcps.iter())
                    {
                        if peer.canonical_key() == target_ckey && peer.transport == tr {
                            let pk = (peer.agent_id.clone(), peer.name.clone());
                            self.probing_mcps.remove(&pk);
                            let mut mirrored = result.clone();
                            mirrored.agent_id = peer.agent_id.clone();
                            mirrored.server_name = peer.name.clone();
                            self.probe_results.insert(pk, mirrored);
                        }
                    }
                }
                self.probe_results.insert(key, result);
                self.status_banner = Some((msg, is_err));
                Task::none()
            }
            Message::ProbeAllAgentMcps(agent_id) => {
                let query = self.search_query.trim().to_ascii_lowercase();
                let entries: Vec<McpServerEntry> = self
                    .snapshot
                    .mcp_servers
                    .iter()
                    .filter(|m| m.agent_id == agent_id)
                    .filter(|m| {
                        query.is_empty()
                            || m.name.to_ascii_lowercase().contains(&query)
                            || m.transport.summary().to_ascii_lowercase().contains(&query)
                    })
                    .cloned()
                    .collect();
                self.start_batch_mcp_probe(entries)
            }
            Message::ProbeAllMatrixMcps => {
                let query = self.search_query.trim().to_ascii_lowercase();
                let entries: Vec<McpServerEntry> = self
                    .snapshot
                    .mcp_servers
                    .iter()
                    .chain(self.snapshot.hub_only_mcps.iter())
                    .filter(|m| {
                        query.is_empty()
                            || m.name.to_ascii_lowercase().contains(&query)
                            || m.transport.summary().to_ascii_lowercase().contains(&query)
                    })
                    .cloned()
                    .collect();
                self.start_batch_mcp_probe(entries)
            }
            Message::BatchMcpProbeItemFinished {
                result,
                mirror_keys,
            } => {
                for (aid, name) in mirror_keys {
                    let k = (aid.clone(), name.clone());
                    self.probing_mcps.remove(&k);
                    let mut cloned = result.clone();
                    cloned.agent_id = aid;
                    cloned.server_name = name;
                    self.probe_results.insert(k, cloned);
                }
                self.batch_probe_done = self.batch_probe_done.saturating_add(1);
                if result.ok {
                    self.batch_probe_ok += 1;
                } else if result.auth_required {
                    self.batch_probe_auth += 1;
                } else {
                    self.batch_probe_fail += 1;
                }
                if self.batch_probe_done >= self.batch_probe_total {
                    self.batch_probe_active = false;
                    let summary = match self.settings.language {
                        Language::ZhCn => format!(
                            "MCP 一键探活完成：正常 {} · 需鉴权 {} · 失败 {}",
                            self.batch_probe_ok, self.batch_probe_auth, self.batch_probe_fail
                        ),
                        Language::EnUs => format!(
                            "MCP Probe All complete: {} OK · {} Auth Required · {} Failed",
                            self.batch_probe_ok, self.batch_probe_auth, self.batch_probe_fail
                        ),
                    };
                    self.status_banner = Some((summary, self.batch_probe_fail > 0));
                }
                Task::none()
            }
            Message::OpenMcpAddModal(agent_id) => {
                let is_managed = matches!(self.active_scope, Scope::Global)
                    && self.snapshot.managed.enabled;
                self.active_modal = Some(ActiveModal::McpEditor(Box::new(McpEditorModalState {
                    agent_id,
                    editing_existing: false,
                    original_name: None,
                    existing_extra: BTreeMap::new(),
                    existing_enabled: true,
                    existing_stashed: false,
                    is_managed,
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
                })));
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
                            format_args_for_input(args),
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
                self.active_modal = Some(ActiveModal::McpEditor(Box::new(McpEditorModalState {
                    agent_id: entry.agent_id.clone(),
                    editing_existing: true,
                    original_name: Some(entry.name.clone()),
                    existing_extra: entry.extra_fields,
                    existing_enabled: entry.enabled,
                    existing_stashed: entry.disabled_via_stash,
                    is_managed: entry.managed
                        || (matches!(self.active_scope, Scope::Global)
                            && self.snapshot.managed.enabled),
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
                })));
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
                        let args = parse_args_from_input(&m.args);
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

                let original_name = m.original_name.clone();
                let is_managed_edit = m.is_managed;

                let entry = McpServerEntry {
                    name: name.clone(),
                    agent_id: agent.id.clone(),
                    scope: self.active_scope.clone(),
                    transport,
                    enabled: m.existing_enabled,
                    disabled_via_stash: m.existing_stashed,
                    managed: m.is_managed,
                    extra_fields: m.existing_extra.clone(),
                    config_path: agent.mcp_config_path.clone().unwrap_or_default(),
                };

                // 先原子写入新条目，确认保存成功后再删除旧名条目，避免写入失败导致旧配置丢失
                match self
                    .engine
                    .upsert_mcp_server(&self.settings, &agent, &self.active_scope, entry)
                {
                    Ok(()) => {
                        if let Some(old_name) = &original_name {
                            let same_canonical =
                                is_managed_edit && old_name.eq_ignore_ascii_case(&name);
                            if old_name != &name && !same_canonical {
                                let _ = self.engine.delete_mcp_server(
                                    &self.settings,
                                    &agent,
                                    &self.active_scope,
                                    old_name,
                                );
                            }
                        }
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
                        managed: matches!(self.active_scope, Scope::Global)
                            && self.snapshot.managed.enabled,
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
            // === 手动备份恢复、存储清理与文件监听 ===
            Message::ReloadBackups => {
                self.backups = self.engine.list_manual_backups().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                self.confirm_clear_backups = false;
                Task::none()
            }
            Message::RestoreBackup(backup_id) => {
                if self.backup_op_in_progress {
                    return Task::none();
                }
                self.confirm_clear_backups = false;
                self.backup_op_in_progress = true;
                let engine = self.engine.clone();
                let settings = self.settings.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            engine.restore_backup(&settings, &backup_id).map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("恢复任务异常中断: {e}")))
                    },
                    Message::BackupEntryRestored,
                )
            }
            Message::BackupEntryRestored(res) => {
                self.backup_op_in_progress = false;
                self.last_internal_write = Some(Instant::now());
                self.backups = self.engine.list_manual_backups().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                match res {
                    Ok(entry) => {
                        let msg = match self.settings.language {
                            Language::ZhCn => format!("已恢复备份「{}」", entry.description),
                            Language::EnUs => format!("Restored backup '{}'", entry.description),
                        };
                        self.status_banner = Some((msg, false));
                        self.trigger_quiet_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e, true));
                        Task::none()
                    }
                }
            }
            Message::CreateManualBackupSnapshot => {
                if self.backup_op_in_progress {
                    return Task::none();
                }
                self.backup_op_in_progress = true;
                let engine = self.engine.clone();
                let snapshot = self.snapshot.clone();
                let note = match self.settings.language {
                    Language::ZhCn => "手动全量备份".to_string(),
                    Language::EnUs => "Manual Full Backup".to_string(),
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            engine
                                .create_manual_backup(&snapshot, note)
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("备份任务异常中断: {e}")))
                    },
                    Message::ManualBackupFinished,
                )
            }
            Message::PickExportBackupZip => {
                if self.backup_op_in_progress {
                    return Task::none();
                }
                let default_name = format!(
                    "skills-manager-backup-{}.zip",
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                );
                Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("导出完整备份包 (ZIP)")
                            .set_file_name(&default_name)
                            .add_filter("ZIP Archive", &["zip"])
                            .save_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::ExportBackupZipPicked,
                )
            }
            Message::ExportBackupZipPicked(Some(dest_path)) => {
                self.backup_op_in_progress = true;
                let engine = self.engine.clone();
                let snapshot = self.snapshot.clone();
                let note = match self.settings.language {
                    Language::ZhCn => "手动导出备份包".to_string(),
                    Language::EnUs => "Exported Manual Backup".to_string(),
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            engine
                                .export_manual_backup(&snapshot, &dest_path, note)
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("导出备份任务异常中断: {e}")))
                    },
                    Message::ManualBackupFinished,
                )
            }
            Message::ExportBackupZipPicked(None) => Task::none(),
            Message::ManualBackupFinished(res) => {
                self.backup_op_in_progress = false;
                self.backups = self.engine.list_manual_backups().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                match res {
                    Ok(summary) => {
                        let kb = (summary.bytes as f64 / 1024.0).max(0.1);
                        let msg = match self.settings.language {
                            Language::ZhCn => format!(
                                "手动备份完成（MCP {} · Skills {} · {:.1} KB）：{}",
                                summary.mcp_count,
                                summary.skill_count,
                                kb,
                                summary.archive_path.display()
                            ),
                            Language::EnUs => format!(
                                "Manual backup created (MCP {} · Skills {} · {:.1} KB): {}",
                                summary.mcp_count,
                                summary.skill_count,
                                kb,
                                summary.archive_path.display()
                            ),
                        };
                        self.status_banner = Some((msg, false));
                    }
                    Err(e) => {
                        self.status_banner = Some((e, true));
                    }
                }
                Task::none()
            }
            Message::PickRestoreBackupZip => {
                if self.backup_op_in_progress {
                    return Task::none();
                }
                Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title("选择要恢复的备份包 (ZIP)")
                            .add_filter("ZIP Archive", &["zip"])
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::RestoreBackupZipPicked,
                )
            }
            Message::RestoreBackupZipPicked(Some(zip_path)) => {
                self.backup_op_in_progress = true;
                let engine = self.engine.clone();
                let settings = self.settings.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            engine
                                .restore_manual_backup_zip(&settings, &zip_path)
                                .map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("恢复备份任务异常中断: {e}")))
                    },
                    Message::ManualRestoreFinished,
                )
            }
            Message::RestoreBackupZipPicked(None) => Task::none(),
            Message::ManualRestoreFinished(res) => {
                self.backup_op_in_progress = false;
                self.last_internal_write = Some(Instant::now());
                self.backups = self.engine.list_manual_backups().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                self.sources_registry = self.engine.load_sources().unwrap_or_default();
                match res {
                    Ok(summary) => {
                        let mut msg = match self.settings.language {
                            Language::ZhCn => format!(
                                "手动备份恢复完成：MCP 配置 {} 项 · Skill 目录 {} 项",
                                summary.mcp_restored, summary.skills_restored
                            ),
                            Language::EnUs => format!(
                                "Backup restored: {} MCP config(s) · {} Skill folder(s)",
                                summary.mcp_restored, summary.skills_restored
                            ),
                        };
                        if !summary.warnings.is_empty() {
                            msg.push_str(&format!(" · 警告 {}: {}", summary.warnings.len(), summary.warnings[0]));
                        }
                        self.status_banner = Some((msg, !summary.warnings.is_empty()));
                        self.trigger_quiet_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e, true));
                        Task::none()
                    }
                }
            }
            Message::DeleteBackup(backup_id) => {
                self.confirm_clear_backups = false;
                if let Err(e) = self.engine.delete_backup(&backup_id) {
                    self.status_banner = Some((e.to_string(), true));
                } else {
                    self.backups = self.engine.list_manual_backups().unwrap_or_default();
                    self.storage_stats = self.engine.storage_stats();
                }
                Task::none()
            }
            Message::ArmClearAllBackups => {
                self.confirm_clear_backups = true;
                Task::none()
            }
            Message::CancelClearAllBackups => {
                self.confirm_clear_backups = false;
                Task::none()
            }
            Message::ConfirmClearAllBackups => {
                self.confirm_clear_backups = false;
                match self.engine.clear_all_backups() {
                    Ok(removed) => {
                        self.backups = self.engine.list_manual_backups().unwrap_or_default();
                        self.storage_stats = self.engine.storage_stats();
                        let msg = match self.settings.language {
                            Language::ZhCn => format!("已清空 {removed} 条本地备份记录"),
                            Language::EnUs => format!("Cleared {removed} local backup(s)"),
                        };
                        self.status_banner = Some((msg, false));
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                    }
                }
                Task::none()
            }
            Message::ClearStoreCache => {
                match self.engine.clear_store_cache() {
                    Ok(removed) => {
                        self.storage_stats = self.engine.storage_stats();
                        let msg = match self.settings.language {
                            Language::ZhCn => format!("已清理 {removed} 个商店缓存文件"),
                            Language::EnUs => format!("Cleared {removed} store cache file(s)"),
                        };
                        self.status_banner = Some((msg, false));
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                    }
                }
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
            // === Skills 商店 ===
            Message::SkillStoreQueryChanged(q) => {
                self.skill_store_query = q;
                Task::none()
            }
            Message::SkillStoreSearch(force) => {
                self.skill_store_visible_limit = 60;
                self.dispatch_skill_store_query(force)
            }
            Message::SkillStoreQuickTopic(topic) => {
                self.skill_store_query = topic;
                self.skill_store_visible_limit = 60;
                self.dispatch_skill_store_query(false)
            }
            Message::SkillStoreShowMore => {
                self.skill_store_visible_limit = self.skill_store_visible_limit.saturating_add(60);
                Task::none()
            }
            Message::SkillStoreFilterSource(filter) => {
                self.skill_store_source_filter = filter;
                self.skill_store_visible_limit = 60;
                self.dispatch_skill_store_query(false)
            }
            Message::SkillStoreLoaded(resp) => {
                self.skill_store_loading = false;
                self.skill_store_items = resp.items;
                self.skill_store_warnings = resp.warnings;
                Task::none()
            }
            Message::SelectStoreSkill(id) => self.dispatch_store_skill_preview(id, false),
            Message::RetryStoreSkillPreview(id) => self.dispatch_store_skill_preview(id, true),
            Message::StoreSkillPreviewLoaded(id, res) => {
                if self.selected_store_skill_id.as_deref() != Some(id.as_str()) {
                    return Task::none();
                }
                self.store_skill_preview_loading = false;
                match res {
                    Ok(preview) => {
                        self.store_skill_preview_md = markdown::parse(&preview.markdown).collect();
                        if let Some(it) = self.skill_store_items.iter_mut().find(|x| x.id == id) {
                            if it.description.trim().is_empty() && !preview.description.is_empty() {
                                it.description = preview.description.clone();
                            }
                            if it.branch.is_none() {
                                it.branch = preview.resolved_branch.clone();
                            }
                            if it.subpath.is_none() {
                                it.subpath = preview.resolved_subpath.clone();
                            }
                        }
                        self.store_skill_preview = Some(preview);
                    }
                    Err(e) => {
                        // 若该 Skill 本机已安装且在线预览失败，自动回退展示本地 SKILL.md，不阻断阅读
                        let local_md = self
                            .skill_store_items
                            .iter()
                            .find(|x| x.id == id)
                            .cloned()
                            .and_then(|item| {
                                self.matching_installed_skills(&item)
                                    .into_iter()
                                    .find_map(|sk| std::fs::read_to_string(sk.skill_md_path()).ok())
                                    .filter(|md| !md.trim().is_empty())
                            });
                        if let Some(md) = local_md {
                            self.store_skill_preview_md = markdown::parse(&md).collect();
                            self.store_skill_preview_error = None;
                        } else {
                            self.store_skill_preview_error = Some(e);
                        }
                    }
                }
                Task::none()
            }
            Message::OpenStoreSkillInstallModal(item) => {
                let target_scope = self.active_scope.clone();
                let installed_ids: HashSet<String> = self
                    .matching_installed_skills(&item)
                    .into_iter()
                    .map(|sk| sk.agent_id)
                    .collect();
                let detected_agents: Vec<_> = self
                    .engine
                    .discover_detected_agents(&target_scope, &self.settings)
                    .into_iter()
                    .filter(|a| a.supports_skills())
                    .collect();
                let defaults: HashSet<String> = detected_agents
                    .iter()
                    .find(|a| !installed_ids.contains(&a.id))
                    .or_else(|| detected_agents.first())
                    .map(|a| a.id.clone())
                    .into_iter()
                    .collect();

                // 构造最精确的拉取地址（优先复用预览已解析出的 branch/subpath）
                let fetch_url = if let (Some(sub), Some(br)) = (&item.subpath, &item.branch) {
                    if !item.repo.contains("://") && item.repo.contains('/') {
                        format!("https://github.com/{}/tree/{br}/{sub}", item.repo)
                    } else {
                        item.git_url.clone()
                    }
                } else {
                    item.git_url.clone()
                };

                self.modal_fetch_seq = self.modal_fetch_seq.wrapping_add(1);
                let seq = self.modal_fetch_seq;
                self.active_modal = Some(ActiveModal::StoreSkillInstall(Box::new(
                    StoreSkillInstallModalState {
                        item,
                        target_scope,
                        target_agent_ids: defaults,
                        fetching: true,
                        fetch_seq: seq,
                        staged_bundle: None,
                        selected_candidate_indices: HashSet::new(),
                        error: None,
                    },
                )));

                let settings = self.settings.clone();
                Task::perform(
                    async move {
                        skills_manager_core::skills::fetch_git_source_with_settings(
                            &fetch_url, &settings,
                        )
                        .await
                        .map(Arc::new)
                        .map_err(|e| e.to_string())
                    },
                    move |res| Message::StoreSkillBundleReady(seq, res),
                )
            }
            Message::OpenStoreSkillUpdateModal(item) => {
                let installed = self.matching_installed_skills(&item);
                if installed.is_empty() {
                    self.status_banner = Some((
                        format!("当前作用域尚未安装 Skill '{}'", item.name),
                        false,
                    ));
                    return Task::none();
                }

                let mut known_latest_commit: Option<String> = None;
                let mut latest_message: Option<String> = None;
                let mut choices = Vec::with_capacity(installed.len());
                for sk in installed {
                    let agent_name = self
                        .snapshot
                        .agents
                        .iter()
                        .find(|a| a.id == sk.agent_id)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| sk.agent_id.clone());
                    let st = self
                        .update_report
                        .skills
                        .get(&(sk.agent_id.clone(), sk.canonical_key()));
                    let locally_modified = st.is_some_and(|x| x.locally_modified);
                    if known_latest_commit.is_none() {
                        known_latest_commit = st.and_then(|x| x.latest_commit.clone());
                    }
                    if latest_message.is_none() {
                        latest_message = st.and_then(|x| x.latest_message.clone());
                    }
                    choices.push(StoreSkillUpdateAgentChoice {
                        agent_id: sk.agent_id.clone(),
                        agent_name,
                        skill: sk,
                        locally_modified,
                        selected: !locally_modified,
                    });
                }
                if choices.iter().all(|c| !c.selected) {
                    for c in &mut choices {
                        c.selected = true;
                    }
                }

                self.active_modal = Some(ActiveModal::StoreSkillUpdate(Box::new(
                    StoreSkillUpdateModalState {
                        item,
                        choices,
                        known_latest_commit,
                        latest_message,
                        running: false,
                        error: None,
                    },
                )));
                Task::none()
            }
            Message::StoreSkillUpdateToggleAgent(idx) => {
                if let Some(ActiveModal::StoreSkillUpdate(m)) = &mut self.active_modal {
                    if let Some(c) = m.choices.get_mut(idx) {
                        c.selected = !c.selected;
                    }
                }
                Task::none()
            }
            Message::StoreSkillUpdateSelectAll => {
                if let Some(ActiveModal::StoreSkillUpdate(m)) = &mut self.active_modal {
                    for c in &mut m.choices {
                        c.selected = true;
                    }
                }
                Task::none()
            }
            Message::StoreSkillUpdateClearAll => {
                if let Some(ActiveModal::StoreSkillUpdate(m)) = &mut self.active_modal {
                    for c in &mut m.choices {
                        c.selected = false;
                    }
                }
                Task::none()
            }
            Message::ExecuteStoreSkillUpdate => {
                let Some(ActiveModal::StoreSkillUpdate(modal)) = &mut self.active_modal else {
                    return Task::none();
                };
                modal.running = true;
                modal.error = None;

                let scope = self.active_scope.clone();
                let parsed_item = skills_manager_core::skills::parse_git_spec(&modal.item.git_url)
                    .or_else(|_| skills_manager_core::skills::parse_git_spec(&modal.item.repo))
                    .ok();
                let mut targets = Vec::new();

                for choice in modal.choices.iter().filter(|c| c.selected) {
                    let Some(agent) = self
                        .snapshot
                        .agents
                        .iter()
                        .find(|a| a.id == choice.agent_id)
                        .cloned()
                    else {
                        continue;
                    };

                    // 若存量 Skill 尚未写入 sources.json，先自动绑定当前商店条目源，确保可平滑更新
                    let s_key = skill_source_key(&scope, &agent.id, &choice.skill.dir_name);
                    if !self.sources_registry.skills.contains_key(&s_key) {
                        let rec = SkillSourceRecord {
                            scope_id: scope.stable_id(),
                            agent_id: agent.id.clone(),
                            dir_name: choice.skill.dir_name.clone(),
                            git_url: parsed_item
                                .as_ref()
                                .map(|p| p.clone_url.clone())
                                .unwrap_or_else(|| modal.item.git_url.clone()),
                            github_owner_repo: parsed_item
                                .as_ref()
                                .and_then(|p| p.github_owner_repo.clone()),
                            branch: modal
                                .item
                                .branch
                                .clone()
                                .or_else(|| parsed_item.as_ref().and_then(|p| p.branch.clone())),
                            subpath: modal
                                .item
                                .subpath
                                .clone()
                                .or_else(|| parsed_item.as_ref().and_then(|p| p.subpath.clone())),
                            installed_commit: None,
                            installed_content_hash: choice.skill.content_hash.clone(),
                            store_item_id: Some(modal.item.id.clone()),
                            updated_at: chrono::Utc::now(),
                        };
                        let _ = self.engine.record_skill_source(rec);
                    }

                    targets.push(SkillUpdateTarget {
                        scope: scope.clone(),
                        agent,
                        skill: choice.skill.clone(),
                        known_latest_commit: modal.known_latest_commit.clone(),
                    });
                }

                if targets.is_empty() {
                    modal.running = false;
                    modal.error = Some("请至少勾选一个需要更新的 Agent".to_string());
                    return Task::none();
                }

                self.sources_registry = self.engine.load_sources().unwrap_or_default();
                let paths = self.engine.paths.clone();
                let settings = self.settings.clone();
                let target_count = targets.len();
                let item_name = modal.item.name.clone();
                let label = match self.settings.language {
                    Language::ZhCn => format!("正在更新「{item_name}」（{target_count} 个副本）..."),
                    Language::EnUs => format!("Updating '{item_name}' ({target_count} target(s))..."),
                };
                self.start_background_update(label);
                Task::perform(
                    async move { apply_skill_updates(&paths, &settings, &targets).await },
                    Message::BatchSkillUpdatesFinished,
                )
            }
            Message::OpenStoreSkillUninstallModal(item) => {
                let installed = self.matching_installed_skills(&item);
                if installed.is_empty() {
                    self.status_banner = Some((
                        format!("当前作用域尚未安装 Skill '{}'", item.name),
                        false,
                    ));
                    return Task::none();
                }
                let entries: Vec<(String, String, SkillEntry)> = installed
                    .into_iter()
                    .map(|sk| {
                        let aname = self
                            .snapshot
                            .agents
                            .iter()
                            .find(|a| a.id == sk.agent_id)
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| sk.agent_id.clone());
                        (sk.agent_id.clone(), aname, sk)
                    })
                    .collect();
                let selected_indices: HashSet<usize> = (0..entries.len()).collect();
                self.active_modal = Some(ActiveModal::StoreUninstall(StoreUninstallModalState {
                    target: StoreUninstallTarget::Skill {
                        item_name: item.name,
                        dir_name: item.dir_name,
                        entries,
                    },
                    selected_indices,
                }));
                Task::none()
            }
            Message::StoreSkillBundleReady(seq, res) => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    if m.fetch_seq != seq {
                        return Task::none();
                    }
                    m.fetching = false;
                    match res {
                        Ok(bundle) => {
                            // 若仓库包含多个 Skill，优先匹配目录名、subpath 末段或去组织前缀别名
                            let mut wanted: Vec<String> = vec![m.item.dir_name.to_ascii_lowercase()];
                            if let Some(sp) = &m.item.subpath {
                                if let Some(tail) = sp.trim_matches('/').rsplit('/').next() {
                                    wanted.push(tail.to_ascii_lowercase());
                                }
                            }
                            if let Some((owner, _)) = m.item.repo.split_once('/') {
                                for alias in derive_skill_dir_aliases(owner, &m.item.dir_name) {
                                    wanted.push(alias.to_ascii_lowercase());
                                }
                            }
                            let mut picked: HashSet<usize> = bundle
                                .candidates
                                .iter()
                                .enumerate()
                                .filter(|(_, c)| {
                                    let low = c.dir_name.to_ascii_lowercase();
                                    wanted.iter().any(|w| w == &low)
                                })
                                .map(|(i, _)| i)
                                .collect();
                            if picked.is_empty() {
                                picked = (0..bundle.candidates.len()).collect();
                            }
                            m.staged_bundle = Some(bundle);
                            m.selected_candidate_indices = picked;
                            m.error = None;
                        }
                        Err(e) => {
                            m.error = Some(e);
                        }
                    }
                }
                Task::none()
            }
            Message::StoreSkillInstallScopeChanged(scope) => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    m.target_scope = scope;
                    m.target_agent_ids.clear();
                }
                Task::none()
            }
            Message::StoreSkillInstallToggleAgent(aid) => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    if !m.target_agent_ids.remove(&aid) {
                        m.target_agent_ids.insert(aid);
                    }
                }
                Task::none()
            }
            Message::StoreSkillInstallSelectAllAgents => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    m.target_agent_ids = self
                        .engine
                        .discover_detected_agents(&m.target_scope, &self.settings)
                        .into_iter()
                        .filter(|a| a.supports_skills())
                        .map(|a| a.id)
                        .collect();
                }
                Task::none()
            }
            Message::StoreSkillInstallClearAgents => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    m.target_agent_ids.clear();
                }
                Task::none()
            }
            Message::StoreSkillInstallToggleCandidate(idx) => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    if !m.selected_candidate_indices.remove(&idx) {
                        m.selected_candidate_indices.insert(idx);
                    }
                }
                Task::none()
            }
            Message::StoreSkillInstallSelectAllCandidates => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    if let Some(b) = &m.staged_bundle {
                        m.selected_candidate_indices = (0..b.candidates.len()).collect();
                    }
                }
                Task::none()
            }
            Message::StoreSkillInstallClearCandidates => {
                if let Some(ActiveModal::StoreSkillInstall(m)) = &mut self.active_modal {
                    m.selected_candidate_indices.clear();
                }
                Task::none()
            }
            Message::ExecuteStoreSkillInstall => {
                let Some(ActiveModal::StoreSkillInstall(modal)) = self.active_modal.take() else {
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
                    let prov = bundle.git_spec.as_ref().map(|spec| {
                        let subpath = if cand.rel_path == "." {
                            spec.subpath.clone().or_else(|| modal.item.subpath.clone())
                        } else {
                            match &spec.subpath {
                                Some(base) => {
                                    Some(format!("{}/{}", base.trim_end_matches('/'), cand.rel_path))
                                }
                                None => Some(cand.rel_path.clone()),
                            }
                        };
                        PendingSkillProvenance {
                            git_url: spec.clone_url.clone(),
                            github_owner_repo: spec.github_owner_repo.clone(),
                            branch: spec.branch.clone().or_else(|| modal.item.branch.clone()),
                            subpath,
                            commit_sha: bundle.commit_sha.clone(),
                            store_item_id: Some(modal.item.id.clone()),
                        }
                    });
                    for aid in &modal.target_agent_ids {
                        self.pending_copy_queue.push_back(PendingCopyJob {
                            source_dir: cand.source_dir.clone(),
                            dir_name: cand.dir_name.clone(),
                            target_agent_id: aid.clone(),
                            target_scope: modal.target_scope.clone(),
                            inherit_from: None,
                            record_source: prov.clone(),
                        });
                    }
                }
                self.active_install_bundle = Some(bundle);
                self.drain_copy_queue(None)
            }
            // === MCP 商店 ===
            Message::McpStoreQueryChanged(q) => {
                self.mcp_store_query = q;
                Task::none()
            }
            Message::McpStoreSearch(force) => self.dispatch_mcp_store_query(None, false, force),
            Message::McpStoreLoadMore => {
                let cursor = self.mcp_store_next_cursor.clone();
                self.dispatch_mcp_store_query(cursor, true, false)
            }
            Message::McpStoreFilterSource(filter) => {
                self.mcp_store_source_filter = filter;
                self.dispatch_mcp_store_query(None, false, false)
            }
            Message::McpStoreLoaded { append, response } => {
                self.mcp_store_loading = false;
                self.mcp_store_next_cursor = response.next_cursor;
                self.mcp_store_warnings = response.warnings;
                if append {
                    let existing: HashSet<String> = self
                        .mcp_store_items
                        .iter()
                        .map(|i| i.id.to_ascii_lowercase())
                        .collect();
                    for item in response.items {
                        if !existing.contains(&item.id.to_ascii_lowercase()) {
                            self.mcp_store_items.push(item);
                        }
                    }
                    sort_mcp_store_items(&mut self.mcp_store_items);
                } else {
                    self.mcp_store_items = response.items;
                }
                Task::none()
            }
            Message::SelectStoreMcp(id) => {
                self.selected_store_mcp_id = Some(id);
                self.selected_store_skill_id = None;
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                Task::none()
            }
            Message::OpenStoreMcpInstallModal(item) => {
                let target_scope = self.active_scope.clone();
                let installed_ids: HashSet<String> = self
                    .matching_installed_mcps(&item)
                    .into_iter()
                    .map(|m| m.agent_id)
                    .collect();
                let detected_agents: Vec<_> = self
                    .engine
                    .discover_detected_agents(&target_scope, &self.settings)
                    .into_iter()
                    .filter(|a| a.supports_mcp())
                    .collect();
                let defaults: HashSet<String> = detected_agents
                    .iter()
                    .find(|a| !installed_ids.contains(&a.id))
                    .or_else(|| detected_agents.first())
                    .map(|a| a.id.clone())
                    .into_iter()
                    .collect();

                let mut env_values = BTreeMap::new();
                let mut header_values = BTreeMap::new();
                let mut arg_values = BTreeMap::new();
                let runtime_available = item
                    .install_options
                    .first()
                    .and_then(|o| o.required_binary.as_deref())
                    .map(detect_binary_available);

                if let Some(opt) = item.install_options.first() {
                    for f in &opt.env_vars {
                        if let Some(def) = &f.default_value {
                            env_values.insert(f.name.clone(), def.clone());
                        }
                    }
                    for f in &opt.headers {
                        if let Some(def) = &f.default_value {
                            header_values.insert(f.name.clone(), def.clone());
                        }
                    }
                    for f in &opt.arguments {
                        if let Some(def) = &f.default_value {
                            arg_values.insert(f.name.clone(), def.clone());
                        }
                    }
                }

                let server_name = item.suggested_name.clone();
                self.active_modal = Some(ActiveModal::StoreMcpInstall(Box::new(
                    StoreMcpInstallModalState {
                        item,
                        server_name,
                        selected_option_idx: 0,
                        env_values,
                        header_values,
                        arg_values,
                        mask_secrets: self.settings.mask_secrets,
                        target_scope,
                        target_agent_ids: defaults,
                        runtime_available,
                        error: None,
                    },
                )));
                Task::none()
            }
            Message::OpenStoreMcpUpdate(item) => {
                let installed = self.matching_installed_mcps(&item);
                if installed.is_empty() {
                    self.status_banner = Some((
                        format!("当前作用域尚未安装 MCP '{}'", item.title),
                        false,
                    ));
                    return Task::none();
                }

                // 若当前已检出可执行的更新状态，直接弹出更新确认弹窗并带出全部已装 Agent
                if let Some((idx, st)) = installed.iter().enumerate().find_map(|(i, m)| {
                    self.update_report
                        .mcps
                        .get(&(m.agent_id.clone(), m.canonical_key()))
                        .filter(|s| s.has_actionable_update())
                        .cloned()
                        .map(|s| (i, s))
                }) {
                    let mut peers = installed;
                    let primary = peers.remove(idx);
                    self.open_update_mcp_modal_with_peers(primary, st, peers);
                    return Task::none();
                }

                // 否则立即对该 MCP 发起一次轻量的实时远端版本检查（npm / PyPI / Official Registry）
                let mut peers = installed;
                let primary = peers.remove(0);
                let paths = self.engine.paths.clone();
                let settings = self.settings.clone();
                let scope = self.active_scope.clone();
                let item_title = item.title.clone();
                self.status_banner = Some((format!("正在检查 MCP '{item_title}' 最新版本..."), false));
                Task::perform(
                    async move {
                        let status =
                            check_single_mcp_update(&paths, &settings, &scope, &primary, Some(&item))
                                .await;
                        (item, primary, peers, status)
                    },
                    |(item, primary, peers, status)| Message::StoreMcpUpdateChecked {
                        item: Box::new(item),
                        primary,
                        peers,
                        status: Box::new(status),
                    },
                )
            }
            Message::StoreMcpUpdateChecked {
                item,
                primary,
                peers,
                status,
            } => {
                let status = *status;
                self.update_report
                    .mcps
                    .insert((primary.agent_id.clone(), primary.canonical_key()), status.clone());
                if status.has_actionable_update() {
                    self.status_banner = None;
                    self.open_update_mcp_modal_with_peers(primary, status, peers);
                } else {
                    match &status.kind {
                        McpUpdateKind::UpToDate => {
                            let ver_hint = status
                                .latest_version
                                .as_deref()
                                .or(status.current_version.as_deref())
                                .map(|v| format!(" (v{})", v.trim_start_matches('v')))
                                .unwrap_or_default();
                            self.status_banner = Some((
                                format!("MCP '{}' 已是最新版本{ver_hint}", item.title),
                                false,
                            ));
                        }
                        McpUpdateKind::CheckFailed(err) => {
                            self.status_banner = Some((
                                format!("检查 MCP '{}' 更新失败: {err}", item.title),
                                true,
                            ));
                        }
                        McpUpdateKind::Untracked => {
                            self.status_banner = Some((
                                format!(
                                    "MCP '{}' 当前配置未关联可自动更新的包源，可在对应 Agent 的 MCP 面板中编辑",
                                    item.title
                                ),
                                false,
                            ));
                        }
                        McpUpdateKind::UpdateAvailable { .. } => {}
                    }
                }
                Task::none()
            }
            Message::OpenStoreMcpUninstallModal(item) => {
                let installed = self.matching_installed_mcps(&item);
                if installed.is_empty() {
                    self.status_banner = Some((
                        format!("当前作用域尚未安装 MCP '{}'", item.title),
                        false,
                    ));
                    return Task::none();
                }
                let entries: Vec<(String, String, McpServerEntry)> = installed
                    .into_iter()
                    .map(|m| {
                        let aname = self
                            .snapshot
                            .agents
                            .iter()
                            .find(|a| a.id == m.agent_id)
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| m.agent_id.clone());
                        (m.agent_id.clone(), aname, m)
                    })
                    .collect();
                let selected_indices: HashSet<usize> = (0..entries.len()).collect();
                self.active_modal = Some(ActiveModal::StoreUninstall(StoreUninstallModalState {
                    target: StoreUninstallTarget::Mcp {
                        item_title: item.title,
                        entries,
                    },
                    selected_indices,
                }));
                Task::none()
            }
            Message::StoreUninstallToggle(idx) => {
                if let Some(ActiveModal::StoreUninstall(m)) = &mut self.active_modal {
                    if !m.selected_indices.remove(&idx) {
                        m.selected_indices.insert(idx);
                    }
                }
                Task::none()
            }
            Message::StoreUninstallSelectAll => {
                if let Some(ActiveModal::StoreUninstall(m)) = &mut self.active_modal {
                    let len = match &m.target {
                        StoreUninstallTarget::Skill { entries, .. } => entries.len(),
                        StoreUninstallTarget::Mcp { entries, .. } => entries.len(),
                    };
                    m.selected_indices = (0..len).collect();
                }
                Task::none()
            }
            Message::StoreUninstallClearAll => {
                if let Some(ActiveModal::StoreUninstall(m)) = &mut self.active_modal {
                    m.selected_indices.clear();
                }
                Task::none()
            }
            Message::ExecuteStoreUninstall { permanent } => {
                let Some(ActiveModal::StoreUninstall(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                let mut removed = 0usize;
                let mut first_err: Option<String> = None;

                match modal.target {
                    StoreUninstallTarget::Skill {
                        item_name, entries, ..
                    } => {
                        for (idx, (_, _, sk)) in entries.into_iter().enumerate() {
                            if !modal.selected_indices.contains(&idx) {
                                continue;
                            }
                            match self.engine.delete_skill(&sk, permanent) {
                                Ok(()) => {
                                    removed += 1;
                                    self.batch_selected_keys
                                        .remove(&(sk.agent_id.clone(), sk.path.clone()));
                                    if self
                                        .selected_skill_key
                                        .as_ref()
                                        .is_some_and(|(aid, p)| aid == &sk.agent_id && p == &sk.path)
                                    {
                                        self.selected_skill_key = None;
                                    }
                                }
                                Err(e) => {
                                    if first_err.is_none() {
                                        first_err = Some(e.to_string());
                                    }
                                }
                            }
                        }
                        self.sources_registry = self.engine.load_sources().unwrap_or_default();
                        if let Some(err) = first_err {
                            self.status_banner = Some((
                                format!("已卸载 {removed} 项，部分失败: {err}"),
                                true,
                            ));
                        } else if removed > 0 {
                            let verb = if permanent {
                                "已彻底卸载"
                            } else {
                                "已卸载（移入回收站 / 移除链接）"
                            };
                            self.status_banner = Some((
                                format!("{verb}: {item_name}（{removed} 个 Agent）"),
                                false,
                            ));
                        }
                    }
                    StoreUninstallTarget::Mcp {
                        item_title,
                        entries,
                    } => {
                        for (idx, (aid, _, srv)) in entries.into_iter().enumerate() {
                            if !modal.selected_indices.contains(&idx) {
                                continue;
                            }
                            let Some(agent) = self
                                .snapshot
                                .agents
                                .iter()
                                .find(|a| a.id == aid)
                                .cloned()
                            else {
                                continue;
                            };
                            match self.engine.delete_mcp_server(
                                &self.settings,
                                &agent,
                                &self.active_scope,
                                &srv.name,
                            ) {
                                Ok(()) => {
                                    removed += 1;
                                    if self
                                        .selected_mcp_key
                                        .as_ref()
                                        .is_some_and(|(a, n)| a == &aid && n == &srv.name)
                                    {
                                        self.selected_mcp_key = None;
                                    }
                                }
                                Err(e) => {
                                    if first_err.is_none() {
                                        first_err = Some(e.to_string());
                                    }
                                }
                            }
                        }
                        self.sources_registry = self.engine.load_sources().unwrap_or_default();
                        if let Some(err) = first_err {
                            self.status_banner = Some((
                                format!("已卸载 {removed} 项，部分失败: {err}"),
                                true,
                            ));
                        } else if removed > 0 {
                            self.status_banner = Some((
                                format!(
                                    "已卸载 MCP: {item_title}（{removed} 个 Agent）"
                                ),
                                false,
                            ));
                        }
                    }
                }
                self.trigger_rescan()
            }
            Message::StoreMcpNameChanged(v) => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.server_name = v;
                    m.error = None;
                }
                Task::none()
            }
            Message::StoreMcpOptionSelected(idx) => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.selected_option_idx = idx;
                    m.runtime_available = m
                        .item
                        .install_options
                        .get(idx)
                        .and_then(|o| o.required_binary.as_deref())
                        .map(detect_binary_available);
                    m.error = None;
                }
                Task::none()
            }
            Message::StoreMcpEnvChanged(k, v) => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.env_values.insert(k, v);
                }
                Task::none()
            }
            Message::StoreMcpHeaderChanged(k, v) => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.header_values.insert(k, v);
                }
                Task::none()
            }
            Message::StoreMcpArgChanged(k, v) => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.arg_values.insert(k, v);
                }
                Task::none()
            }
            Message::StoreMcpToggleMask => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.mask_secrets = !m.mask_secrets;
                }
                Task::none()
            }
            Message::StoreMcpScopeChanged(scope) => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.target_scope = scope;
                    m.target_agent_ids.clear();
                }
                Task::none()
            }
            Message::StoreMcpToggleAgent(aid) => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    if !m.target_agent_ids.remove(&aid) {
                        m.target_agent_ids.insert(aid);
                    }
                }
                Task::none()
            }
            Message::StoreMcpSelectAllAgents => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.target_agent_ids = self
                        .engine
                        .discover_detected_agents(&m.target_scope, &self.settings)
                        .into_iter()
                        .filter(|a| a.supports_mcp())
                        .map(|a| a.id)
                        .collect();
                }
                Task::none()
            }
            Message::StoreMcpClearAgents => {
                if let Some(ActiveModal::StoreMcpInstall(m)) = &mut self.active_modal {
                    m.target_agent_ids.clear();
                }
                Task::none()
            }
            Message::ExecuteStoreMcpInstall => {
                let Some(ActiveModal::StoreMcpInstall(modal)) = &mut self.active_modal else {
                    return Task::none();
                };
                let server_name = modal.server_name.trim().to_string();
                if server_name.is_empty() {
                    modal.error = Some("MCP 服务名称不能为空".to_string());
                    return Task::none();
                }
                let Some(opt) = modal
                    .item
                    .install_options
                    .get(modal.selected_option_idx)
                    .or_else(|| modal.item.install_options.first())
                    .cloned()
                else {
                    modal.error = Some("该商店条目缺少可用的运行配置".to_string());
                    return Task::none();
                };

                let transport = materialize_mcp_transport(
                    &opt,
                    &modal.env_values,
                    &modal.header_values,
                    &modal.arg_values,
                );
                let target_scope = modal.target_scope.clone();
                let target_ids = modal.target_agent_ids.clone();
                let store_item = modal.item.clone();

                let target_agents = self.engine.discover_agents(&target_scope, &self.settings);
                let mut installed = 0usize;
                let mut first_err: Option<String> = None;
                let mut first_installed: Option<(String, String)> = None;

                for aid in &target_ids {
                    if let Some(agent) = target_agents.iter().find(|a| &a.id == aid) {
                        let entry = McpServerEntry {
                            name: server_name.clone(),
                            agent_id: agent.id.clone(),
                            scope: target_scope.clone(),
                            transport: transport.clone(),
                            enabled: true,
                            disabled_via_stash: false,
                            managed: matches!(target_scope, Scope::Global)
                                && self.snapshot.managed.enabled,
                            extra_fields: BTreeMap::new(),
                            config_path: agent.mcp_config_path.clone().unwrap_or_default(),
                        };
                        match self.engine.upsert_mcp_server(
                            &self.settings,
                            agent,
                            &target_scope,
                            entry,
                        ) {
                            Ok(()) => {
                                installed += 1;
                                if first_installed.is_none() {
                                    first_installed = Some((agent.id.clone(), server_name.clone()));
                                }
                                // 写入外部零侵入来源追踪记录
                                let src_kind = if let Some(reg_name) =
                                    &store_item.official_registry_name
                                {
                                    match opt.runtime {
                                        McpRuntimeKind::RemoteHttp | McpRuntimeKind::RemoteSse => {
                                            Some(McpSourceKind::RemoteRegistry {
                                                registry_name: reg_name.clone(),
                                            })
                                        }
                                        _ => Some(McpSourceKind::OfficialRegistry {
                                            registry_name: reg_name.clone(),
                                            package_runtime: Some(opt.runtime),
                                            package_identifier: opt.package_identifier.clone(),
                                        }),
                                    }
                                } else {
                                    match (opt.runtime, &opt.package_identifier) {
                                        (McpRuntimeKind::Npm, Some(p)) => {
                                            Some(McpSourceKind::NpmPackage {
                                                package_name: p.clone(),
                                            })
                                        }
                                        (McpRuntimeKind::Pypi, Some(p)) => {
                                            Some(McpSourceKind::PypiPackage {
                                                package_name: p.clone(),
                                            })
                                        }
                                        (McpRuntimeKind::Oci, Some(img)) => {
                                            Some(McpSourceKind::DockerImage {
                                                image: img.clone(),
                                            })
                                        }
                                        _ => None,
                                    }
                                };
                                if let Some(source) = src_kind {
                                    let installed_url = match &transport {
                                        McpTransport::Http { url, .. }
                                        | McpTransport::Sse { url, .. } => Some(url.clone()),
                                        _ => None,
                                    };
                                    let installed_version = opt.package_version.clone().or_else(|| {
                                        (!store_item.version.is_empty()
                                            && store_item.version != "latest"
                                            && store_item.version != "custom")
                                            .then(|| store_item.version.clone())
                                    });
                                    let _ = self.engine.record_mcp_source(McpSourceRecord {
                                        scope_id: target_scope.stable_id(),
                                        agent_id: agent.id.clone(),
                                        server_name: server_name.clone(),
                                        source,
                                        installed_version,
                                        installed_url,
                                        updated_at: chrono::Utc::now(),
                                    });
                                }
                            }
                            Err(e) => {
                                if first_err.is_none() {
                                    first_err = Some(e.to_string());
                                }
                            }
                        }
                    }
                }

                self.active_modal = None;
                let msg = if let Some(err) = &first_err {
                    format!("MCP '{}' 已安装至 {} 个 Agent · 部分失败: {err}", server_name, installed)
                } else {
                    format!(
                        "MCP '{}' 已自动转译并安装至 {} 个 Agent（可在对应 Agent 页直接点击「探测 Tools」验证）",
                        server_name, installed
                    )
                };
                self.status_banner = Some((msg, first_err.is_some()));
                self.trigger_rescan()
            }
            // === 独立设置中心、自定义源、数据目录、侧栏折叠与窗口托盘 ===
            Message::WindowOpened(id) => {
                self.main_window_id = Some(id);
                Task::none()
            }
            Message::WindowCloseRequested(id) => {
                self.main_window_id = Some(id);
                match self.settings.close_behavior {
                    CloseBehavior::Exit => iced::exit(),
                    CloseBehavior::MinimizeToTray => match self.tray.ensure_active() {
                        Ok(()) => window::change_mode(id, window::Mode::Hidden),
                        Err(err) => {
                            self.status_banner = Some((err, true));
                            window::minimize(id, true)
                        }
                    },
                }
            }
            Message::WindowResized(id, w, h) => {
                self.main_window_id = Some(id);
                if w > 0.0 && h > 0.0 {
                    self.window_width = w;
                    self.window_height = h;
                }
                Task::none()
            }
            Message::TrayEvent(action) => match action {
                TrayAction::ShowWindow => {
                    if let Some(id) = self.main_window_id {
                        Task::batch([
                            window::change_mode(id, window::Mode::Windowed),
                            window::minimize(id, false),
                            window::gain_focus(id),
                        ])
                    } else {
                        window::get_oldest().then(|opt| match opt {
                            Some(id) => Task::batch([
                                window::change_mode(id, window::Mode::Windowed),
                                window::minimize(id, false),
                                window::gain_focus(id),
                            ]),
                            None => Task::none(),
                        })
                    }
                }
                TrayAction::CheckUpdates => {
                    if self.checking_updates {
                        Task::none()
                    } else {
                        self.dispatch_update_check(false)
                    }
                }
                TrayAction::Quit => iced::exit(),
            },
            Message::ToggleSidebarCollapsed => {
                self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
                self.sidebar_resizing = false;
                self.sidebar_resize_hovered = false;
                self.persist_settings();
                Task::none()
            }
            Message::SidebarResizeStart => {
                if !self.settings.sidebar_collapsed {
                    let now = Instant::now();
                    if self
                        .last_sash_click
                        .is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(320))
                    {
                        self.last_sash_click = None;
                        self.sidebar_resizing = false;
                        self.settings.sidebar_width = None;
                        self.persist_settings();
                    } else {
                        self.last_sash_click = Some(now);
                        self.sidebar_resizing = true;
                    }
                }
                Task::none()
            }
            Message::SidebarResizeMove(x) => {
                if self.sidebar_resizing && !self.settings.sidebar_collapsed {
                    let clamped = x.clamp(196.0, self.max_sidebar_width()).round() as u16;
                    self.settings.sidebar_width = Some(clamped);
                }
                Task::none()
            }
            Message::SidebarResizeEnd => {
                if self.sidebar_resizing {
                    self.sidebar_resizing = false;
                    self.persist_settings();
                }
                Task::none()
            }
            Message::SidebarResizeHover(hovered) => {
                self.sidebar_resize_hovered = hovered;
                Task::none()
            }
            Message::SidebarResizeReset => {
                self.sidebar_resizing = false;
                self.settings.sidebar_width = None;
                self.persist_settings();
                Task::none()
            }
            Message::SelectSettingsTab(tab) => {
                self.settings_tab = tab;
                self.confirm_clear_backups = false;
                if tab == SettingsTab::DataBackups {
                    self.backups = self.engine.list_manual_backups().unwrap_or_default();
                    self.storage_stats = self.engine.storage_stats();
                    self.settings_data_dir_input = self.engine.paths.root.display().to_string();
                    self.settings_data_dir_error = None;
                }
                Task::none()
            }
            Message::OpenSettingsSources(kind) => {
                self.nav = MainNav::Settings;
                self.settings_tab = SettingsTab::Sources;
                self.settings_source_kind = kind;
                self.settings_new_source_kind = match kind {
                    StoreKind::Skills => CustomSourceKind::GithubRepo,
                    StoreKind::Mcp => CustomSourceKind::JsonFeed,
                };
                self.settings_source_error = None;
                self.confirm_clear_backups = false;
                self.active_modal = None;
                self.pending_copy_queue.clear();
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                self.selected_store_skill_id = None;
                self.selected_store_mcp_id = None;
                self.preview_items.clear();
                Task::none()
            }
            Message::SetLanguage(lang) => {
                self.settings.language = lang;
                self.tray.update_language(lang);
                self.persist_settings();
                Task::none()
            }
            Message::SetTheme(theme) => {
                self.settings.theme = theme;
                self.persist_settings();
                Task::none()
            }
            Message::CheckAppUpdateNow => self.dispatch_app_update_check(),
            Message::AppUpdateChecked(res) => {
                self.checking_app_update = false;
                self.settings.app_last_update_check = Some(res.checked_at);
                self.persist_settings();
                if self.nav == MainNav::Settings && self.settings_tab == SettingsTab::About {
                    if let Some(err) = &res.error {
                        self.status_banner = Some((err.clone(), true));
                    } else if res.has_update {
                        let ver = res.latest_version.as_deref().unwrap_or("");
                        let msg = match self.settings.language {
                            Language::ZhCn => format!("发现 Skills Manager 新版本 v{ver}"),
                            Language::EnUs => format!("New Skills Manager version v{ver} available"),
                        };
                        self.status_banner = Some((msg, false));
                    } else {
                        let msg = match self.settings.language {
                            Language::ZhCn => {
                                format!("当前已是最新版本 v{}", env!("CARGO_PKG_VERSION"))
                            }
                            Language::EnUs => {
                                format!("Already up to date (v{})", env!("CARGO_PKG_VERSION"))
                            }
                        };
                        self.status_banner = Some((msg, false));
                    }
                }
                self.app_update_result = Some(res);
                Task::none()
            }
            Message::SettingsToggleAppAutoCheck => {
                self.settings.app_auto_check_updates = !self.settings.app_auto_check_updates;
                self.persist_settings();
                Task::none()
            }
            Message::SettingsSetAppUpdateChannel(channel) => {
                self.settings.app_update_channel = channel;
                self.persist_settings();
                Task::none()
            }
            Message::SettingsToggleAutoStart => {
                let target = !self.settings.auto_start;
                match sync_auto_start(target) {
                    Ok(()) => {
                        self.settings.auto_start = target;
                        self.persist_settings();
                        let msg = match (self.settings.language, target) {
                            (Language::ZhCn, true) => "已开启开机自动启动",
                            (Language::ZhCn, false) => "已关闭开机自动启动",
                            (Language::EnUs, true) => "Launch at startup enabled",
                            (Language::EnUs, false) => "Launch at startup disabled",
                        };
                        self.status_banner = Some((msg.to_string(), false));
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                    }
                }
                Task::none()
            }
            Message::SettingsSetCloseBehavior(behavior) => {
                self.settings.close_behavior = behavior;
                if let Err(e) = self
                    .tray
                    .set_enabled(behavior == CloseBehavior::MinimizeToTray)
                {
                    self.status_banner = Some((e, true));
                }
                self.persist_settings();
                Task::none()
            }
            Message::SettingsDataDirChanged(val) => {
                self.settings_data_dir_input = val;
                self.settings_data_dir_error = None;
                Task::none()
            }
            Message::SettingsPickDataDir => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("选择自定义数据目录")
                        .pick_folder()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::SettingsDataDirPicked,
            ),
            Message::SettingsDataDirPicked(Some(dir)) => {
                self.settings_data_dir_input = dir.display().to_string();
                self.settings_data_dir_error = None;
                Task::none()
            }
            Message::SettingsDataDirPicked(None) => Task::none(),
            Message::SettingsApplyDataDir => {
                let raw = self.settings_data_dir_input.trim();
                if raw.is_empty() {
                    let err = match self.settings.language {
                        Language::ZhCn => "数据目录路径不能为空",
                        Language::EnUs => "Data directory path cannot be empty",
                    };
                    self.settings_data_dir_error = Some(err.to_string());
                    return Task::none();
                }
                let target_dir = expand_user_path(raw);
                match self.engine.switch_data_dir(Some(&target_dir)) {
                    Ok(outcome) => {
                        self.settings_data_dir_error = None;
                        self.settings_data_dir_input =
                            self.engine.paths.root.display().to_string();
                        if outcome == DataDirSwitchOutcome::LoadedExisting {
                            self.settings = self.engine.load_settings().unwrap_or_default();
                            self.settings_github_token =
                                self.settings.github_token.clone().unwrap_or_default();
                            self.settings_http_proxy =
                                self.settings.http_proxy.clone().unwrap_or_default();
                            self.tray.update_language(self.settings.language);
                            let _ = self.tray.set_enabled(
                                self.settings.close_behavior == CloseBehavior::MinimizeToTray,
                            );
                        }
                        self.backups = self.engine.list_manual_backups().unwrap_or_default();
                        self.storage_stats = self.engine.storage_stats();
                        self.sources_registry = self.engine.load_sources().unwrap_or_default();
                        let msg = match (self.settings.language, outcome) {
                            (Language::ZhCn, DataDirSwitchOutcome::Unchanged) => {
                                "数据目录未发生变化".to_string()
                            }
                            (Language::ZhCn, DataDirSwitchOutcome::MigratedToNew) => format!(
                                "已切换数据目录并无损迁移现有数据：{}",
                                self.engine.paths.root.display()
                            ),
                            (Language::ZhCn, DataDirSwitchOutcome::LoadedExisting) => format!(
                                "已切换并加载目标目录已有配置与备份：{}",
                                self.engine.paths.root.display()
                            ),
                            (Language::EnUs, DataDirSwitchOutcome::Unchanged) => {
                                "Data directory is unchanged".to_string()
                            }
                            (Language::EnUs, DataDirSwitchOutcome::MigratedToNew) => format!(
                                "Data directory updated and migrated: {}",
                                self.engine.paths.root.display()
                            ),
                            (Language::EnUs, DataDirSwitchOutcome::LoadedExisting) => format!(
                                "Switched and loaded existing data directory: {}",
                                self.engine.paths.root.display()
                            ),
                        };
                        self.status_banner = Some((msg, false));
                        self.watch_generation = self.watch_generation.wrapping_add(1);
                        self.trigger_quiet_rescan()
                    }
                    Err(e) => {
                        self.settings_data_dir_error = Some(e.to_string());
                        Task::none()
                    }
                }
            }
            Message::SettingsResetDataDir => match self.engine.switch_data_dir(None) {
                Ok(outcome) => {
                    self.settings_data_dir_error = None;
                    self.settings_data_dir_input = self.engine.paths.root.display().to_string();
                    if outcome == DataDirSwitchOutcome::LoadedExisting {
                        self.settings = self.engine.load_settings().unwrap_or_default();
                        self.settings_github_token =
                            self.settings.github_token.clone().unwrap_or_default();
                        self.settings_http_proxy =
                            self.settings.http_proxy.clone().unwrap_or_default();
                        self.tray.update_language(self.settings.language);
                        let _ = self.tray.set_enabled(
                            self.settings.close_behavior == CloseBehavior::MinimizeToTray,
                        );
                    }
                    self.backups = self.engine.list_manual_backups().unwrap_or_default();
                    self.storage_stats = self.engine.storage_stats();
                    self.sources_registry = self.engine.load_sources().unwrap_or_default();
                    let msg = match self.settings.language {
                        Language::ZhCn => {
                            format!("已恢复默认数据目录：{}", self.engine.paths.root.display())
                        }
                        Language::EnUs => format!(
                            "Reset to default data directory: {}",
                            self.engine.paths.root.display()
                        ),
                    };
                    self.status_banner = Some((msg, false));
                    self.watch_generation = self.watch_generation.wrapping_add(1);
                    self.trigger_quiet_rescan()
                }
                Err(e) => {
                    self.settings_data_dir_error = Some(e.to_string());
                    Task::none()
                }
            },
            Message::SettingsTokenChanged(v) => {
                self.settings_github_token = v;
                self.settings_error = None;
                self.github_probe_result = None;
                Task::none()
            }
            Message::SettingsToggleShowToken => {
                self.settings_show_token = !self.settings_show_token;
                Task::none()
            }
            Message::SettingsProxyChanged(v) => {
                self.settings_http_proxy = v;
                self.settings_error = None;
                self.github_probe_result = None;
                Task::none()
            }
            Message::SaveNetworkSettings => {
                let proxy = self.settings_http_proxy.trim().to_string();
                if !proxy.is_empty()
                    && !proxy.starts_with("http://")
                    && !proxy.starts_with("https://")
                    && !proxy.starts_with("socks")
                {
                    let err = match self.settings.language {
                        Language::ZhCn => "代理地址须以 http://、https:// 或 socks5:// 开头",
                        Language::EnUs => "Proxy URL must start with http://, https:// or socks5://",
                    };
                    self.settings_error = Some(err.to_string());
                    return Task::none();
                }
                let token = self.settings_github_token.trim().to_string();
                self.settings.github_token = (!token.is_empty()).then_some(token.clone());
                self.settings.http_proxy = (!proxy.is_empty()).then_some(proxy.clone());
                self.settings_github_token = token;
                self.settings_http_proxy = proxy;
                self.settings_error = None;
                self.persist_settings();
                let msg = match self.settings.language {
                    Language::ZhCn => "网络配置已保存",
                    Language::EnUs => "Network settings saved",
                };
                self.status_banner = Some((msg.to_string(), false));
                Task::none()
            }
            Message::ResetNetworkSettings => {
                self.settings_github_token = self.settings.github_token.clone().unwrap_or_default();
                self.settings_http_proxy = self.settings.http_proxy.clone().unwrap_or_default();
                self.settings_error = None;
                self.github_probe_result = None;
                Task::none()
            }
            Message::TestGithubConnection => {
                let proxy = self.settings_http_proxy.trim().to_string();
                if !proxy.is_empty()
                    && !proxy.starts_with("http://")
                    && !proxy.starts_with("https://")
                    && !proxy.starts_with("socks")
                {
                    let err = match self.settings.language {
                        Language::ZhCn => "代理地址须以 http://、https:// 或 socks5:// 开头",
                        Language::EnUs => "Proxy URL must start with http://, https:// or socks5://",
                    };
                    self.settings_error = Some(err.to_string());
                    return Task::none();
                }
                let token = self.settings_github_token.trim().to_string();
                let mut draft = self.settings.clone();
                draft.github_token = (!token.is_empty()).then_some(token);
                draft.http_proxy = (!proxy.is_empty()).then_some(proxy);
                self.settings_error = None;
                self.probing_github = true;
                Task::perform(
                    async move { probe_github_connection(&draft).await },
                    Message::GithubConnectionProbed,
                )
            }
            Message::GithubConnectionProbed(res) => {
                self.probing_github = false;
                self.github_probe_result = Some(res);
                Task::none()
            }
            Message::SettingsToggleAutoCheck => {
                self.settings.auto_check_updates = !self.settings.auto_check_updates;
                self.persist_settings();
                Task::none()
            }
            Message::SettingsSetCooldown(h) => {
                self.settings.update_check_cooldown_hours = h;
                self.persist_settings();
                Task::none()
            }
            Message::SettingsSelectSourceKind(kind) => {
                self.settings_source_kind = kind;
                self.settings_new_source_kind = match kind {
                    StoreKind::Skills => CustomSourceKind::GithubRepo,
                    StoreKind::Mcp => CustomSourceKind::JsonFeed,
                };
                self.settings_source_error = None;
                Task::none()
            }
            Message::SettingsCycleNewSourceKind => {
                if self.settings_source_kind == StoreKind::Skills {
                    self.settings_new_source_kind = match self.settings_new_source_kind {
                        CustomSourceKind::GithubRepo => CustomSourceKind::JsonFeed,
                        CustomSourceKind::JsonFeed => CustomSourceKind::GithubRepo,
                    };
                }
                Task::none()
            }
            Message::SettingsNewSourceNameChanged(v) => {
                self.settings_new_source_name = v;
                self.settings_source_error = None;
                Task::none()
            }
            Message::SettingsNewSourceLocationChanged(v) => {
                self.settings_new_source_location = v;
                self.settings_source_error = None;
                Task::none()
            }
            Message::SettingsAddCustomSource => {
                let name = self.settings_new_source_name.trim().to_string();
                let location = self.settings_new_source_location.trim().to_string();
                if name.is_empty() || location.is_empty() {
                    let err = match self.settings.language {
                        Language::ZhCn => "名称与地址均不能为空",
                        Language::EnUs => "Source name and location cannot be empty",
                    };
                    self.settings_source_error = Some(err.to_string());
                    return Task::none();
                }
                let id = format!("src-{}", chrono::Utc::now().timestamp_millis());
                let kind = self.settings_source_kind;
                let source_kind = match kind {
                    StoreKind::Skills => self.settings_new_source_kind,
                    StoreKind::Mcp => CustomSourceKind::JsonFeed,
                };
                let spec = CustomStoreSource {
                    id,
                    name,
                    kind: source_kind,
                    location,
                    enabled: true,
                };
                match kind {
                    StoreKind::Skills => self.settings.custom_skill_sources.push(spec),
                    StoreKind::Mcp => self.settings.custom_mcp_sources.push(spec),
                }
                self.settings_new_source_name.clear();
                self.settings_new_source_location.clear();
                self.settings_source_error = None;
                self.persist_settings();
                match kind {
                    StoreKind::Skills => self.dispatch_skill_store_query(true),
                    StoreKind::Mcp => self.dispatch_mcp_store_query(None, false, true),
                }
            }
            Message::ToggleCustomStoreSource(kind, id) => {
                let list = match kind {
                    StoreKind::Skills => &mut self.settings.custom_skill_sources,
                    StoreKind::Mcp => &mut self.settings.custom_mcp_sources,
                };
                if let Some(src) = list.iter_mut().find(|s| s.id == id) {
                    src.enabled = !src.enabled;
                }
                self.persist_settings();
                match kind {
                    StoreKind::Skills => self.dispatch_skill_store_query(false),
                    StoreKind::Mcp => self.dispatch_mcp_store_query(None, false, false),
                }
            }
            Message::DeleteCustomStoreSource(kind, id) => {
                match kind {
                    StoreKind::Skills => {
                        self.settings.custom_skill_sources.retain(|s| s.id != id);
                        if self.skill_store_source_filter.as_deref()
                            == Some(&format!("custom:{id}"))
                        {
                            self.skill_store_source_filter = None;
                        }
                    }
                    StoreKind::Mcp => {
                        self.settings.custom_mcp_sources.retain(|s| s.id != id);
                        if self.mcp_store_source_filter.as_deref()
                            == Some(&format!("custom:{id}"))
                        {
                            self.mcp_store_source_filter = None;
                        }
                    }
                }
                self.persist_settings();
                match kind {
                    StoreKind::Skills => self.dispatch_skill_store_query(false),
                    StoreKind::Mcp => self.dispatch_mcp_store_query(None, false, false),
                }
            }
            // === 更新检测、来源绑定与安全升级 ===
            Message::CheckUpdatesNow => self.dispatch_update_check(false),
            Message::UpdatesChecked(report) => {
                self.checking_updates = false;
                let sk_avail = report
                    .skills
                    .values()
                    .filter(|s| s.has_actionable_update())
                    .count();
                let mcp_avail = report
                    .mcps
                    .values()
                    .filter(|m| m.has_actionable_update())
                    .count();
                let total = sk_avail + mcp_avail;
                let warn_msg = report.warnings.first().cloned();
                self.update_report = report;
                if let Some(w) = warn_msg {
                    self.status_banner = Some((w, true));
                } else if total > 0 {
                    self.status_banner = Some((
                        format!("发现 {total} 项可用更新（Skills {sk_avail} · MCP {mcp_avail}）"),
                        false,
                    ));
                } else {
                    self.status_banner = Some(("全部已追踪 Skills 与 MCP 均为最新".to_string(), false));
                }
                Task::none()
            }
            Message::OpenBindSkillSourceModal(skill) => {
                self.active_modal = Some(ActiveModal::BindSource(BindSourceModalState {
                    target: BindSourceTarget::Skill {
                        agent_id: skill.agent_id,
                        dir_name: skill.dir_name,
                        display_name: skill.display_name,
                        content_hash: skill.content_hash,
                    },
                    input: String::new(),
                    error: None,
                }));
                Task::none()
            }
            Message::OpenBindMcpSourceModal(entry) => {
                self.active_modal = Some(ActiveModal::BindSource(BindSourceModalState {
                    target: BindSourceTarget::Mcp { entry },
                    input: String::new(),
                    error: None,
                }));
                Task::none()
            }
            Message::BindSourceInputChanged(v) => {
                if let Some(ActiveModal::BindSource(m)) = &mut self.active_modal {
                    m.input = v;
                    m.error = None;
                }
                Task::none()
            }
            Message::SaveBindSource => {
                let Some(ActiveModal::BindSource(m)) = &mut self.active_modal else {
                    return Task::none();
                };
                let raw = m.input.trim().to_string();
                if raw.is_empty() {
                    m.error = Some("更新源地址不能为空".to_string());
                    return Task::none();
                }
                let res = match &m.target {
                    BindSourceTarget::Skill {
                        agent_id,
                        dir_name,
                        content_hash,
                        ..
                    } => bind_skill_git_source(
                        &self.engine.paths,
                        &self.active_scope,
                        agent_id,
                        dir_name,
                        &raw,
                        None,
                        None,
                        None,
                        None,
                        content_hash,
                    )
                    .map(|_| ()),
                    BindSourceTarget::Mcp { entry } => bind_mcp_registry_source(
                        &self.engine.paths,
                        &self.active_scope,
                        &entry.agent_id,
                        &entry.name,
                        &raw,
                        entry,
                    )
                    .map(|_| ()),
                };
                match res {
                    Ok(()) => {
                        self.active_modal = None;
                        self.sources_registry = self.engine.load_sources().unwrap_or_default();
                        self.status_banner = Some(("已绑定更新源，正在重新检查更新...".to_string(), false));
                        self.dispatch_update_check(false)
                    }
                    Err(e) => {
                        m.error = Some(e.to_string());
                        Task::none()
                    }
                }
            }
            Message::AcceptSuggestedSkillMatch { skill, item } => {
                match bind_skill_git_source(
                    &self.engine.paths,
                    &self.active_scope,
                    &skill.agent_id,
                    &skill.dir_name,
                    &item.git_url,
                    item.subpath.clone(),
                    item.branch.clone(),
                    Some(item.id.clone()),
                    None,
                    &skill.content_hash,
                ) {
                    Ok(_) => {
                        self.sources_registry = self.engine.load_sources().unwrap_or_default();
                        self.status_banner = Some((
                            format!("已将 '{}' 关联至 {}，正在检查更新...", skill.display_name, item.repo),
                            false,
                        ));
                        self.dispatch_update_check(false)
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::OpenUpdateSkillModal { skill, status } => {
                let primary_agent_name = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == skill.agent_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| skill.agent_id.clone());

                let peers = find_linked_skill_peers(
                    &self.sources_registry,
                    &self.active_scope,
                    &self.snapshot.skills,
                    &skill,
                );
                let linked_peers = peers
                    .into_iter()
                    .map(|peer| {
                        let peer_name = self
                            .snapshot
                            .agents
                            .iter()
                            .find(|a| a.id == peer.agent_id)
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| peer.agent_id.clone());
                        let peer_modified = self
                            .update_report
                            .skills
                            .get(&(peer.agent_id.clone(), peer.canonical_key()))
                            .is_some_and(|st| st.locally_modified);
                        LinkedSkillPeerChoice {
                            agent_id: peer.agent_id.clone(),
                            agent_name: peer_name,
                            skill: peer.clone(),
                            locally_modified: peer_modified,
                            // 未修改的同源副本默认勾选联动更新；本地改过的默认取消勾选以保护用户改动
                            selected: !peer_modified,
                        }
                    })
                    .collect();

                self.active_modal = Some(ActiveModal::UpdateSkill(Box::new(
                    UpdateSkillModalState {
                        primary_agent_name,
                        primary_skill: skill,
                        status,
                        linked_peers,
                        running: false,
                        error: None,
                    },
                )));
                Task::none()
            }
            Message::UpdateSkillTogglePeer(idx) => {
                if let Some(ActiveModal::UpdateSkill(m)) = &mut self.active_modal {
                    if let Some(p) = m.linked_peers.get_mut(idx) {
                        p.selected = !p.selected;
                    }
                }
                Task::none()
            }
            Message::ExecuteUpdateSkillModal => {
                let Some(ActiveModal::UpdateSkill(modal)) = &mut self.active_modal else {
                    return Task::none();
                };
                modal.running = true;
                let mut targets = Vec::new();
                let scope = self.active_scope.clone();

                if let Some(agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == modal.primary_skill.agent_id)
                    .cloned()
                {
                    targets.push(SkillUpdateTarget {
                        scope: scope.clone(),
                        agent,
                        skill: modal.primary_skill.clone(),
                        known_latest_commit: modal.status.latest_commit.clone(),
                    });
                }
                for peer in modal.linked_peers.iter().filter(|p| p.selected) {
                    if let Some(agent) = self
                        .snapshot
                        .agents
                        .iter()
                        .find(|a| a.id == peer.agent_id)
                        .cloned()
                    {
                        targets.push(SkillUpdateTarget {
                            scope: scope.clone(),
                            agent,
                            skill: peer.skill.clone(),
                            known_latest_commit: modal.status.latest_commit.clone(),
                        });
                    }
                }

                let paths = self.engine.paths.clone();
                let settings = self.settings.clone();
                let count = targets.len();
                let skill_title = modal.primary_skill.display_name.clone();
                let label = match self.settings.language {
                    Language::ZhCn => format!("正在更新「{skill_title}」（{count} 项）..."),
                    Language::EnUs => format!("Updating '{skill_title}' ({count} target(s))..."),
                };
                self.start_background_update(label);
                Task::perform(
                    async move { apply_skill_updates(&paths, &settings, &targets).await },
                    Message::BatchSkillUpdatesFinished,
                )
            }
            Message::BatchSkillUpdatesFinished(outcome) => {
                self.finish_background_update();
                self.last_internal_write = Some(Instant::now());
                self.mark_skills_synced_in_report(&outcome.synced_keys);
                let mut parts = Vec::new();
                if outcome.updated > 0 {
                    parts.push(format!("已更新 {} 项 Skill", outcome.updated));
                }
                if outcome.unchanged > 0 {
                    parts.push(format!("内容已最新 {}", outcome.unchanged));
                }
                if !outcome.errors.is_empty() {
                    parts.push(format!("失败 {}: {}", outcome.errors.len(), outcome.errors[0]));
                }
                if !parts.is_empty() {
                    self.status_banner = Some((parts.join(" · "), !outcome.errors.is_empty()));
                }
                self.sources_registry = self.engine.load_sources().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                self.trigger_quiet_rescan()
            }
            Message::OpenUpdateMcpModal { entry, status } => {
                self.open_update_mcp_modal_with_peers(entry, status, Vec::new());
                Task::none()
            }
            Message::UpdateMcpTogglePeer(idx) => {
                if let Some(ActiveModal::UpdateMcp(m)) = &mut self.active_modal {
                    if let Some(p) = m.linked_peers.get_mut(idx) {
                        p.selected = !p.selected;
                    }
                }
                Task::none()
            }
            Message::ExecuteUpdateMcpModal(mode) => {
                let Some(ActiveModal::UpdateMcp(modal)) = &mut self.active_modal else {
                    return Task::none();
                };
                modal.running = true;
                let mut jobs = Vec::new();
                if let Some(agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.id == modal.primary_entry.agent_id)
                    .cloned()
                {
                    jobs.push((agent, modal.primary_entry.clone(), modal.status.clone()));
                }
                if mode == McpUpgradeMode::PinLatestVersion {
                    for peer in modal.linked_peers.iter().filter(|p| p.selected) {
                        if let Some(agent) = self
                            .snapshot
                            .agents
                            .iter()
                            .find(|a| a.id == peer.agent_id)
                            .cloned()
                        {
                            jobs.push((agent, peer.entry.clone(), modal.status.clone()));
                        }
                    }
                }

                let paths = self.engine.paths.clone();
                let settings = self.settings.clone();
                let scope = self.active_scope.clone();
                let all_agents = self.snapshot.agents.clone();
                let mcp_name = modal.primary_entry.name.clone();
                let job_count = jobs.len();
                let label = match self.settings.language {
                    Language::ZhCn => format!("正在更新 MCP「{mcp_name}」（{job_count} 项）..."),
                    Language::EnUs => format!("Updating MCP '{mcp_name}' ({job_count} target(s))..."),
                };
                self.start_background_update(label);
                Task::perform(
                    async move {
                        let mut ok_count = 0usize;
                        let mut last_msg = String::new();
                        let mut synced_keys = Vec::new();
                        for (agent, entry, st) in jobs {
                            match apply_mcp_update(&paths, &settings, &agent, &scope, &entry, &st, mode).await {
                                Ok(msg) => {
                                    if matches!(scope, Scope::Global)
                                        && matches!(mode, McpUpgradeMode::PinLatestVersion)
                                    {
                                        let _ = sync_managed_mcp_to_enabled_agents(
                                            &paths,
                                            settings.effective_auto_backup_limit(),
                                            &all_agents,
                                            &entry.name,
                                        );
                                    }
                                    ok_count += 1;
                                    last_msg = msg;
                                    synced_keys.push((
                                        agent.id.clone(),
                                        entry.canonical_key(),
                                        st.latest_version.clone(),
                                    ));
                                }
                                Err(e) => return (Err(e.to_string()), synced_keys),
                            }
                        }
                        let msg = if ok_count > 1 {
                            format!("已同步升级 {} 个 Agent 的 MCP 配置（已保留密钥）", ok_count)
                        } else {
                            last_msg
                        };
                        (Ok(msg), synced_keys)
                    },
                    |(result, synced_keys)| Message::BatchMcpUpdatesFinished {
                        result,
                        synced_keys,
                    },
                )
            }
            Message::BatchMcpUpdatesFinished {
                result,
                synced_keys,
            } => {
                self.finish_background_update();
                self.last_internal_write = Some(Instant::now());
                self.mark_mcps_synced_in_report(&synced_keys);
                self.sources_registry = self.engine.load_sources().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                match result {
                    Ok(msg) => {
                        self.status_banner = Some((msg, false));
                        self.trigger_quiet_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e, true));
                        if synced_keys.is_empty() {
                            Task::none()
                        } else {
                            self.trigger_quiet_rescan()
                        }
                    }
                }
            }
            Message::UpdateAllAvailable { agent_filter } => {
                // 打开交互式「待更新项确认清单」弹窗，逐项展示全部待更新 Skills/MCP（含浮动版策略切换与本地修改确认）
                let mut items: Vec<BatchUpdateReviewItem> = Vec::new();

                for skill in &self.snapshot.skills {
                    if skill.origin.is_read_only() {
                        continue;
                    }
                    if let Some(af) = &agent_filter {
                        if &skill.agent_id != af {
                            continue;
                        }
                    }
                    if let Some(st) = self
                        .update_report
                        .skills
                        .get(&(skill.agent_id.clone(), skill.canonical_key()))
                    {
                        if st.has_actionable_update() {
                            let agent_name = self
                                .snapshot
                                .agents
                                .iter()
                                .find(|a| a.id == skill.agent_id)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| skill.agent_id.clone());
                            let old_sha = st
                                .current_commit
                                .as_deref()
                                .map(|c| &c[..c.len().min(7)])
                                .unwrap_or("—");
                            let new_sha = st
                                .latest_commit
                                .as_deref()
                                .map(|c| &c[..c.len().min(7)])
                                .unwrap_or("latest");
                            let detail_line = format!(
                                "{} · {old_sha} → {new_sha}",
                                st.source_label.as_deref().unwrap_or("Git")
                            );
                            items.push(BatchUpdateReviewItem {
                                agent_id: skill.agent_id.clone(),
                                agent_name,
                                title: skill.display_name.clone(),
                                detail_line,
                                selected: !st.locally_modified,
                                kind: BatchUpdateItemKind::Skill {
                                    skill: skill.clone(),
                                    status: Box::new(st.clone()),
                                },
                            });
                        }
                    }
                }

                for srv in &self.snapshot.mcp_servers {
                    if let Some(af) = &agent_filter {
                        if &srv.agent_id != af {
                            continue;
                        }
                    }
                    if let Some(st) = self
                        .update_report
                        .mcps
                        .get(&(srv.agent_id.clone(), srv.canonical_key()))
                    {
                        if let McpUpdateKind::UpdateAvailable { action } = st.kind {
                            let agent_name = self
                                .snapshot
                                .agents
                                .iter()
                                .find(|a| a.id == srv.agent_id)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| srv.agent_id.clone());
                            let cur = st.current_version.as_deref().unwrap_or("未锁版/latest");
                            let lat = st.latest_version.as_deref().unwrap_or("latest");
                            let detail_line = format!(
                                "{} · {cur} → {lat}",
                                st.source_label.as_deref().unwrap_or("MCP")
                            );
                            let default_mode = if st.latest_version.is_some() {
                                McpUpgradeMode::PinLatestVersion
                            } else {
                                McpUpgradeMode::RefreshFloatingCache
                            };
                            items.push(BatchUpdateReviewItem {
                                agent_id: srv.agent_id.clone(),
                                agent_name,
                                title: srv.name.clone(),
                                detail_line,
                                selected: action != McpUpdateAction::LocalGitHintOnly,
                                kind: BatchUpdateItemKind::Mcp {
                                    entry: srv.clone(),
                                    status: Box::new(st.clone()),
                                    action,
                                    upgrade_mode: default_mode,
                                },
                            });
                        }
                    }
                }

                if items.is_empty() {
                    self.status_banner = Some(("当前没有待更新的项目".to_string(), false));
                    return Task::none();
                }

                let scope_label = match &agent_filter {
                    Some(aid) => self
                        .snapshot
                        .agents
                        .iter()
                        .find(|a| &a.id == aid)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| aid.clone()),
                    None => self.active_scope.display_label(),
                };

                self.active_modal = Some(ActiveModal::BatchUpdateReview(
                    BatchUpdateReviewModalState {
                        scope_label,
                        items,
                        running: false,
                    },
                ));
                Task::none()
            }
            Message::BatchReviewToggleItem(idx) => {
                if let Some(ActiveModal::BatchUpdateReview(m)) = &mut self.active_modal {
                    if let Some(it) = m.items.get_mut(idx) {
                        if !matches!(
                            it.kind,
                            BatchUpdateItemKind::Mcp {
                                action: McpUpdateAction::LocalGitHintOnly,
                                ..
                            }
                        ) {
                            it.selected = !it.selected;
                        }
                    }
                }
                Task::none()
            }
            Message::BatchReviewSelectAll => {
                if let Some(ActiveModal::BatchUpdateReview(m)) = &mut self.active_modal {
                    for it in &mut m.items {
                        if !matches!(
                            it.kind,
                            BatchUpdateItemKind::Mcp {
                                action: McpUpdateAction::LocalGitHintOnly,
                                ..
                            }
                        ) {
                            it.selected = true;
                        }
                    }
                }
                Task::none()
            }
            Message::BatchReviewClearAll => {
                if let Some(ActiveModal::BatchUpdateReview(m)) = &mut self.active_modal {
                    for it in &mut m.items {
                        it.selected = false;
                    }
                }
                Task::none()
            }
            Message::BatchReviewSetMcpMode(idx, mode) => {
                if let Some(ActiveModal::BatchUpdateReview(m)) = &mut self.active_modal {
                    if let Some(it) = m.items.get_mut(idx) {
                        if let BatchUpdateItemKind::Mcp { upgrade_mode, .. } = &mut it.kind {
                            *upgrade_mode = mode;
                            it.selected = true;
                        }
                    }
                }
                Task::none()
            }
            Message::ExecuteBatchUpdateReview => {
                let Some(ActiveModal::BatchUpdateReview(modal)) = &mut self.active_modal else {
                    return Task::none();
                };
                modal.running = true;
                let scope = self.active_scope.clone();
                let mut skill_targets = Vec::new();
                let mut mcp_jobs = Vec::new();

                for item in modal.items.iter().filter(|it| it.selected) {
                    let Some(agent) = self
                        .snapshot
                        .agents
                        .iter()
                        .find(|a| a.id == item.agent_id)
                        .cloned()
                    else {
                        continue;
                    };
                    match &item.kind {
                        BatchUpdateItemKind::Skill { skill, status } => {
                            skill_targets.push(SkillUpdateTarget {
                                scope: scope.clone(),
                                agent,
                                skill: skill.clone(),
                                known_latest_commit: status.latest_commit.clone(),
                            });
                        }
                        BatchUpdateItemKind::Mcp {
                            entry,
                            status,
                            upgrade_mode,
                            ..
                        } => {
                            mcp_jobs.push((
                                agent,
                                entry.clone(),
                                status.as_ref().clone(),
                                *upgrade_mode,
                            ));
                        }
                    }
                }

                if skill_targets.is_empty() && mcp_jobs.is_empty() {
                    modal.running = false;
                    return Task::none();
                }

                let total_selected = skill_targets.len() + mcp_jobs.len();
                let label = match self.settings.language {
                    Language::ZhCn => format!(
                        "正在批量更新 {total_selected} 项（Skills {} · MCP {}）...",
                        skill_targets.len(),
                        mcp_jobs.len()
                    ),
                    Language::EnUs => format!(
                        "Batch updating {total_selected} item(s) (Skills {} · MCP {})...",
                        skill_targets.len(),
                        mcp_jobs.len()
                    ),
                };
                self.start_background_update(label);
                let paths = self.engine.paths.clone();
                let settings = self.settings.clone();
                let all_agents = self.snapshot.agents.clone();
                Task::perform(
                    async move {
                        // Skills 下载与 MCP 浮动缓存刷新并发执行，进一步缩短批量更新耗时
                        let paths_sk = paths.clone();
                        let settings_sk = settings.clone();
                        let skill_fut = async move {
                            apply_skill_updates(&paths_sk, &settings_sk, &skill_targets).await
                        };

                        let mcp_fut = async move {
                            let mut pin_jobs = Vec::new();
                            let mut cache_jobs = Vec::new();
                            for job in mcp_jobs {
                                if job.3 == McpUpgradeMode::RefreshFloatingCache {
                                    cache_jobs.push(job);
                                } else {
                                    pin_jobs.push(job);
                                }
                            }

                            let mut mcp_updated = 0usize;
                            let mut mcp_synced_keys = Vec::new();
                            let mut mcp_errors = Vec::new();

                            // 配置文件改写按序安全落盘（避免同配置文件竞态）
                            for (agent, entry, st, mode) in pin_jobs {
                                match apply_mcp_update(
                                    &paths, &settings, &agent, &scope, &entry, &st, mode,
                                )
                                .await
                                {
                                    Ok(_) => {
                                        if matches!(scope, Scope::Global) {
                                            let _ = sync_managed_mcp_to_enabled_agents(
                                                &paths,
                                                settings.effective_auto_backup_limit(),
                                                &all_agents,
                                                &entry.name,
                                            );
                                        }
                                        mcp_updated += 1;
                                        mcp_synced_keys.push((
                                            agent.id.clone(),
                                            entry.canonical_key(),
                                            st.latest_version.clone(),
                                        ));
                                    }
                                    Err(e) => mcp_errors.push(format!("{}: {e}", entry.name)),
                                }
                            }

                            // 浮动缓存刷新（npm / uv / docker）并发执行
                            let mut cache_set = tokio::task::JoinSet::new();
                            for (agent, entry, st, mode) in cache_jobs {
                                let paths_c = paths.clone();
                                let settings_c = settings.clone();
                                let scope_c = scope.clone();
                                cache_set.spawn(async move {
                                    let res = apply_mcp_update(
                                        &paths_c, &settings_c, &agent, &scope_c, &entry, &st, mode,
                                    )
                                    .await;
                                    (agent.id, entry.canonical_key(), entry.name, st.latest_version, res)
                                });
                            }
                            while let Some(joined) = cache_set.join_next().await {
                                if let Ok((aid, ckey, name, lat_ver, res)) = joined {
                                    match res {
                                        Ok(_) => {
                                            mcp_updated += 1;
                                            mcp_synced_keys.push((aid, ckey, lat_ver));
                                        }
                                        Err(e) => mcp_errors.push(format!("{name}: {e}")),
                                    }
                                }
                            }
                            (mcp_updated, mcp_synced_keys, mcp_errors)
                        };

                        let (skill_outcome, (mcp_updated, mcp_synced_keys, mcp_errors)) =
                            tokio::join!(skill_fut, mcp_fut);
                        (skill_outcome, mcp_updated, mcp_synced_keys, mcp_errors)
                    },
                    |(skill_outcome, mcp_updated, mcp_synced_keys, mcp_errors)| {
                        Message::BatchAllUpdatesFinished {
                            skill_outcome,
                            mcp_updated,
                            mcp_synced_keys,
                            mcp_errors,
                        }
                    },
                )
            }
            Message::BatchAllUpdatesFinished {
                skill_outcome,
                mcp_updated,
                mcp_synced_keys,
                mcp_errors,
            } => {
                self.finish_background_update();
                self.last_internal_write = Some(Instant::now());
                self.mark_skills_synced_in_report(&skill_outcome.synced_keys);
                self.mark_mcps_synced_in_report(&mcp_synced_keys);
                let mut parts = Vec::new();
                if skill_outcome.updated > 0 {
                    parts.push(format!("Skills 已更新 {}", skill_outcome.updated));
                }
                if skill_outcome.unchanged > 0 {
                    parts.push(format!("Skill 内容无变化 {}", skill_outcome.unchanged));
                }
                if mcp_updated > 0 {
                    parts.push(format!("MCP 已更新 {mcp_updated}（已保留密钥）"));
                }
                let err_cnt = skill_outcome.errors.len() + mcp_errors.len();
                if err_cnt > 0 {
                    let first = skill_outcome
                        .errors
                        .first()
                        .or_else(|| mcp_errors.first())
                        .cloned()
                        .unwrap_or_default();
                    parts.push(format!("失败 {err_cnt}: {first}"));
                }
                if !parts.is_empty() {
                    self.status_banner = Some((parts.join(" · "), err_cnt > 0));
                }
                self.sources_registry = self.engine.load_sources().unwrap_or_default();
                self.storage_stats = self.engine.storage_stats();
                self.trigger_quiet_rescan()
            }
            Message::OpenExternalUrl(url) => {
                let _ = open::that(url);
                Task::none()
            }
            // === 中心仓托管模式（Global 作用域去重托管、冲突解决与实体化关闭） ===
            Message::OpenManagedSettings => {
                self.nav = MainNav::Settings;
                self.settings_tab = SettingsTab::DataBackups;
                self.selected_skill_key = None;
                self.selected_mcp_key = None;
                Task::none()
            }
            Message::OpenManagedEnableModal => {
                if self.managed_op_in_progress {
                    return Task::none();
                }
                self.managed_op_in_progress = true;
                let engine = self.engine.clone();
                let settings = self.settings.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || engine.plan_managed_migration(&settings))
                            .await
                            .map_err(|e| format!("预检托管计划失败: {e}"))?
                            .map_err(|e| e.to_string())
                    },
                    Message::ManagedPlanReady,
                )
            }
            Message::ManagedPlanReady(res) => {
                self.managed_op_in_progress = false;
                match res {
                    Ok(plan) => {
                        let resolutions = plan.default_resolutions();
                        self.active_modal = Some(ActiveModal::ManagedEnable(Box::new(
                            ManagedEnableModalState {
                                plan,
                                resolutions,
                                error: None,
                            },
                        )));
                    }
                    Err(e) => {
                        self.status_banner = Some((e, true));
                    }
                }
                Task::none()
            }
            Message::ManagedSetSkillChoice(key, choice) => {
                if let Some(ActiveModal::ManagedEnable(m)) = &mut self.active_modal {
                    m.resolutions.skills.insert(key, choice);
                }
                Task::none()
            }
            Message::ManagedSetMcpChoice(key, choice) => {
                if let Some(ActiveModal::ManagedEnable(m)) = &mut self.active_modal {
                    m.resolutions.mcps.insert(key, choice);
                }
                Task::none()
            }
            Message::ConfirmEnableManagedMode => {
                if self.managed_op_in_progress {
                    return Task::none();
                }
                let Some(ActiveModal::ManagedEnable(modal)) = &self.active_modal else {
                    return Task::none();
                };
                self.managed_op_in_progress = true;
                let engine = self.engine.clone();
                let settings = self.settings.clone();
                let plan = modal.plan.clone();
                let resolutions = modal.resolutions.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            engine.apply_managed_migration(&settings, &plan, &resolutions)
                        })
                        .await
                        .map_err(|e| format!("托管迁移任务中断: {e}"))?
                        .map_err(|e| e.to_string())
                    },
                    Message::ManagedEnableFinished,
                )
            }
            Message::ManagedEnableFinished(res) => {
                self.managed_op_in_progress = false;
                match res {
                    Ok(rep) => {
                        self.active_modal = None;
                        self.backups = self.engine.list_manual_backups().unwrap_or_default();
                        self.storage_stats = self.engine.storage_stats();
                        self.watch_generation = self.watch_generation.wrapping_add(1);
                        self.last_internal_write = Some(Instant::now());
                        let mut summary = match self.settings.language {
                            Language::ZhCn => format!(
                                "中心托管已完成：Skills {} 实体（软链 {} / Junction {}）· MCP {} 实体（同步 {}）",
                                rep.skills_canonical,
                                rep.skill_symlinks,
                                rep.skill_junctions,
                                rep.mcps_canonical,
                                rep.mcp_synced_enabled
                            ),
                            Language::EnUs => format!(
                                "Managed Hub active: {} Skills (Symlink {} / Junction {}) · {} MCPs ({} synced)",
                                rep.skills_canonical,
                                rep.skill_symlinks,
                                rep.skill_junctions,
                                rep.mcps_canonical,
                                rep.mcp_synced_enabled
                            ),
                        };
                        if rep.repaired_links > 0 {
                            summary.push_str(&format!(" · 修复断链 {}", rep.repaired_links));
                        }
                        if !rep.warnings.is_empty() {
                            summary.push_str(&format!(" · 警告 {}", rep.warnings.len()));
                        }
                        self.status_banner = Some((summary, !rep.warnings.is_empty()));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        if let Some(ActiveModal::ManagedEnable(m)) = &mut self.active_modal {
                            m.error = Some(e);
                        } else {
                            self.status_banner = Some((e, true));
                        }
                        Task::none()
                    }
                }
            }
            Message::OpenManagedDisableModal => {
                if !self.managed_op_in_progress {
                    self.active_modal = Some(ActiveModal::ManagedDisable);
                }
                Task::none()
            }
            Message::ConfirmDisableManagedMode => {
                if self.managed_op_in_progress {
                    return Task::none();
                }
                self.managed_op_in_progress = true;
                let engine = self.engine.clone();
                let settings = self.settings.clone();
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || engine.disable_managed_mode(&settings))
                            .await
                            .map_err(|e| format!("关闭托管任务中断: {e}"))?
                            .map_err(|e| e.to_string())
                    },
                    Message::ManagedDisableFinished,
                )
            }
            Message::ManagedDisableFinished(res) => {
                self.managed_op_in_progress = false;
                self.active_modal = None;
                match res {
                    Ok(rep) => {
                        self.backups = self.engine.list_manual_backups().unwrap_or_default();
                        self.storage_stats = self.engine.storage_stats();
                        self.watch_generation = self.watch_generation.wrapping_add(1);
                        self.last_internal_write = Some(Instant::now());
                        let msg = match self.settings.language {
                            Language::ZhCn => format!(
                                "已关闭托管并实体化还原：{} 项激活 Skill · {} 项禁用 Skill · {} 项禁用 MCP（已自动备份）",
                                rep.skills_materialized,
                                rep.skills_disabled_restored,
                                rep.mcps_disabled_restored
                            ),
                            Language::EnUs => format!(
                                "Managed Hub disabled & materialized: {} active skills · {} disabled skills · {} disabled MCPs",
                                rep.skills_materialized,
                                rep.skills_disabled_restored,
                                rep.mcps_disabled_restored
                            ),
                        };
                        self.status_banner = Some((msg, !rep.warnings.is_empty()));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e, true));
                        Task::none()
                    }
                }
            }
            Message::ConfirmPurgeManagedSkill {
                dir_name,
                permanent,
            } => {
                self.active_modal = None;
                match self.engine.delete_managed_skill_from_hub(&dir_name, permanent) {
                    Ok(()) => {
                        self.selected_skill_key = None;
                        self.status_banner = Some((
                            format!("已从中心托管仓删除 Skill '{}'（已同步移除所有 Agent 软链）", dir_name),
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
            Message::OpenDeleteMcpModal(entry) => {
                self.active_modal = Some(ActiveModal::DeleteMcp(DeleteMcpModalState { entry }));
                Task::none()
            }
            Message::ConfirmUnlinkManagedMcp {
                agent_id,
                server_name,
            } => {
                self.active_modal = None;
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
                        self.status_banner = Some((
                            format!("已取消 {} 对托管 MCP '{}' 的关联（中心仓保留）", agent.name, server_name),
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
            Message::ConfirmPurgeManagedMcp {
                server_name,
                permanent,
            } => {
                self.active_modal = None;
                match self
                    .engine
                    .delete_managed_mcp_from_hub(&self.settings, &server_name, permanent)
                {
                    Ok(()) => {
                        self.selected_mcp_key = None;
                        self.status_banner = Some((
                            format!("已从中心托管仓彻底删除 MCP '{}'（已同步移除所有 Agent）", server_name),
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
            // === 矩阵跨全端统一管理（批量启停、批量探活、统一删除与快捷新增 MCP） ===
            Message::OpenMatrixAddMcpModal => {
                if let Some(first_agent) = self
                    .snapshot
                    .agents
                    .iter()
                    .find(|a| a.detected && a.supports_mcp())
                {
                    let is_managed = matches!(self.active_scope, Scope::Global)
                        && self.snapshot.managed.enabled;
                    self.active_modal =
                        Some(ActiveModal::McpEditor(Box::new(McpEditorModalState {
                            agent_id: first_agent.id.clone(),
                            editing_existing: false,
                            original_name: None,
                            existing_extra: BTreeMap::new(),
                            existing_enabled: true,
                            existing_stashed: false,
                            is_managed,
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
                        })));
                }
                Task::none()
            }
            Message::MatrixToggleSelectSkill(key) => {
                if !self.matrix_selected_skills.remove(&key) {
                    self.matrix_selected_skills.insert(key);
                }
                Task::none()
            }
            Message::MatrixSelectAllVisibleSkills => {
                let query = self.search_query.trim().to_ascii_lowercase();
                for sk in self
                    .snapshot
                    .skills
                    .iter()
                    .chain(self.snapshot.hub_only_skills.iter())
                {
                    if sk.origin.is_read_only() {
                        continue;
                    }
                    if !query.is_empty()
                        && !sk.display_name.to_ascii_lowercase().contains(&query)
                        && !sk.dir_name.to_ascii_lowercase().contains(&query)
                        && !sk.description.to_ascii_lowercase().contains(&query)
                    {
                        continue;
                    }
                    self.matrix_selected_skills.insert(sk.canonical_key());
                }
                Task::none()
            }
            Message::MatrixClearSkillSelection => {
                self.matrix_selected_skills.clear();
                Task::none()
            }
            Message::MatrixToggleSelectMcp(key) => {
                if !self.matrix_selected_mcps.remove(&key) {
                    self.matrix_selected_mcps.insert(key);
                }
                Task::none()
            }
            Message::MatrixSelectAllVisibleMcps => {
                let query = self.search_query.trim().to_ascii_lowercase();
                for m in self
                    .snapshot
                    .mcp_servers
                    .iter()
                    .chain(self.snapshot.hub_only_mcps.iter())
                {
                    if !query.is_empty()
                        && !m.name.to_ascii_lowercase().contains(&query)
                        && !m.transport.summary().to_ascii_lowercase().contains(&query)
                    {
                        continue;
                    }
                    self.matrix_selected_mcps.insert(m.canonical_key());
                }
                Task::none()
            }
            Message::MatrixClearMcpSelection => {
                self.matrix_selected_mcps.clear();
                Task::none()
            }
            Message::MatrixToggleSkillAllAgents {
                dir_name,
                target_enabled,
            } => {
                match self.engine.set_skill_enabled_all_agents(
                    &self.settings,
                    &self.active_scope,
                    &dir_name,
                    target_enabled,
                ) {
                    Ok(cnt) => {
                        let verb = if target_enabled {
                            "已全端启用 Skill"
                        } else {
                            "已全端禁用 Skill"
                        };
                        self.status_banner =
                            Some((format!("{verb} '{dir_name}'（影响 {cnt} 个 Agent）"), false));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::MatrixBatchToggleSkillsAllAgents { target_enabled } => {
                let keys: Vec<String> = self.matrix_selected_skills.iter().cloned().collect();
                let mut dir_names = Vec::new();
                for k in &keys {
                    if let Some(sk) = self
                        .snapshot
                        .skills
                        .iter()
                        .chain(self.snapshot.hub_only_skills.iter())
                        .find(|s| &s.canonical_key() == k && !s.origin.is_read_only())
                    {
                        dir_names.push(sk.dir_name.clone());
                    }
                }
                let mut total_ops = 0usize;
                let mut errors = Vec::new();
                for dir_name in &dir_names {
                    match self.engine.set_skill_enabled_all_agents(
                        &self.settings,
                        &self.active_scope,
                        dir_name,
                        target_enabled,
                    ) {
                        Ok(n) => total_ops += n,
                        Err(e) => errors.push(format!("{dir_name}: {e}")),
                    }
                }
                self.matrix_selected_skills.clear();
                let verb = if target_enabled {
                    "已批量全端启用"
                } else {
                    "已批量全端禁用"
                };
                let mut msg = format!("{verb} {} 项 Skills（变更 {total_ops} 处）", dir_names.len());
                if !errors.is_empty() {
                    msg.push_str(&format!(" · 失败 {}: {}", errors.len(), errors[0]));
                }
                self.status_banner = Some((msg, !errors.is_empty()));
                self.trigger_rescan()
            }
            Message::MatrixToggleMcpAllAgents {
                server_name,
                target_enabled,
            } => {
                match self.engine.set_mcp_enabled_all_agents(
                    &self.settings,
                    &self.active_scope,
                    &server_name,
                    target_enabled,
                ) {
                    Ok(cnt) => {
                        let verb = if target_enabled {
                            "已全端启用 MCP"
                        } else {
                            "已全端禁用 MCP"
                        };
                        self.status_banner =
                            Some((format!("{verb} '{server_name}'（影响 {cnt} 个 Agent）"), false));
                        self.trigger_rescan()
                    }
                    Err(e) => {
                        self.status_banner = Some((e.to_string(), true));
                        Task::none()
                    }
                }
            }
            Message::MatrixBatchToggleMcpsAllAgents { target_enabled } => {
                let keys: Vec<String> = self.matrix_selected_mcps.iter().cloned().collect();
                let mut names = Vec::new();
                for k in &keys {
                    if let Some(m) = self
                        .snapshot
                        .mcp_servers
                        .iter()
                        .chain(self.snapshot.hub_only_mcps.iter())
                        .find(|x| &x.canonical_key() == k)
                    {
                        names.push(m.name.clone());
                    }
                }
                let mut total_ops = 0usize;
                let mut errors = Vec::new();
                for name in &names {
                    match self.engine.set_mcp_enabled_all_agents(
                        &self.settings,
                        &self.active_scope,
                        name,
                        target_enabled,
                    ) {
                        Ok(n) => total_ops += n,
                        Err(e) => errors.push(format!("{name}: {e}")),
                    }
                }
                self.matrix_selected_mcps.clear();
                let verb = if target_enabled {
                    "已批量全端启用"
                } else {
                    "已批量全端禁用"
                };
                let mut msg = format!("{verb} {} 项 MCP（变更 {total_ops} 处）", names.len());
                if !errors.is_empty() {
                    msg.push_str(&format!(" · 失败 {}: {}", errors.len(), errors[0]));
                }
                self.status_banner = Some((msg, !errors.is_empty()));
                self.trigger_rescan()
            }
            Message::OpenMatrixDeleteSkillsModal(items) => {
                if !items.is_empty() {
                    self.active_modal = Some(ActiveModal::MatrixDeleteSkills(
                        MatrixDeleteSkillsModalState { items },
                    ));
                }
                Task::none()
            }
            Message::OpenMatrixBatchDeleteSkillsModal => {
                let mut items = Vec::new();
                let mut seen = HashSet::new();
                for key in &self.matrix_selected_skills {
                    if !seen.insert(key.clone()) {
                        continue;
                    }
                    let matched: Vec<&SkillEntry> = self
                        .snapshot
                        .skills
                        .iter()
                        .chain(self.snapshot.hub_only_skills.iter())
                        .filter(|sk| &sk.canonical_key() == key && !sk.origin.is_read_only())
                        .collect();
                    if let Some(first) = matched.first() {
                        let is_managed = matched.iter().any(|s| s.origin.is_managed());
                        let agent_cnt = matched
                            .iter()
                            .filter(|s| s.agent_id != skills_manager_core::HUB_VARIANT_AGENT_ID)
                            .map(|s| s.agent_id.as_str())
                            .collect::<HashSet<_>>()
                            .len();
                        items.push((
                            first.dir_name.clone(),
                            first.display_name.clone(),
                            is_managed,
                            agent_cnt,
                        ));
                    }
                }
                items.sort_by_key(|a| a.0.to_ascii_lowercase());
                if !items.is_empty() {
                    self.active_modal = Some(ActiveModal::MatrixDeleteSkills(
                        MatrixDeleteSkillsModalState { items },
                    ));
                }
                Task::none()
            }
            Message::ConfirmMatrixDeleteSkills { permanent } => {
                if self.batch_delete_in_progress {
                    return Task::none();
                }
                let Some(ActiveModal::MatrixDeleteSkills(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                self.batch_delete_in_progress = true;
                let engine = self.engine.clone();
                let settings = self.settings.clone();
                let scope = self.active_scope.clone();
                let items = modal.items;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut deleted = 0usize;
                            let mut errors = Vec::new();
                            for (dir_name, display_name, _, _) in items {
                                match engine.delete_skill_across_all_agents(
                                    &settings, &scope, &dir_name, permanent,
                                ) {
                                    Ok(_) => deleted += 1,
                                    Err(e) => errors.push(format!("{display_name}: {e}")),
                                }
                            }
                            (deleted, errors)
                        })
                        .await
                        .unwrap_or_else(|e| (0, vec![format!("统一删除任务中断: {e}")]))
                    },
                    move |(deleted, errors)| Message::MatrixDeleteSkillsFinished {
                        deleted,
                        errors,
                        permanent,
                    },
                )
            }
            Message::MatrixDeleteSkillsFinished {
                deleted,
                errors,
                permanent,
            } => {
                self.batch_delete_in_progress = false;
                self.matrix_selected_skills.clear();
                self.selected_skill_key = None;
                let verb = if permanent {
                    "已彻底跨全端删除"
                } else {
                    "已跨全端移除并移入回收站"
                };
                let mut msg = format!("{verb} {deleted} 项 Skills");
                if !errors.is_empty() {
                    msg.push_str(&format!(" · 失败 {}: {}", errors.len(), errors[0]));
                }
                self.status_banner = Some((msg, !errors.is_empty()));
                self.trigger_rescan()
            }
            Message::OpenMatrixDeleteMcpsModal(items) => {
                if !items.is_empty() {
                    self.active_modal = Some(ActiveModal::MatrixDeleteMcps(
                        MatrixDeleteMcpsModalState { items },
                    ));
                }
                Task::none()
            }
            Message::OpenMatrixBatchDeleteMcpsModal => {
                let mut items = Vec::new();
                let mut seen = HashSet::new();
                for key in &self.matrix_selected_mcps {
                    if !seen.insert(key.clone()) {
                        continue;
                    }
                    let matched: Vec<&McpServerEntry> = self
                        .snapshot
                        .mcp_servers
                        .iter()
                        .chain(self.snapshot.hub_only_mcps.iter())
                        .filter(|m| &m.canonical_key() == key)
                        .collect();
                    if let Some(first) = matched.first() {
                        let is_managed = matched.iter().any(|m| m.managed);
                        let agent_cnt = matched
                            .iter()
                            .filter(|m| m.agent_id != skills_manager_core::HUB_VARIANT_AGENT_ID)
                            .map(|m| m.agent_id.as_str())
                            .collect::<HashSet<_>>()
                            .len();
                        items.push((
                            first.name.clone(),
                            first.transport.summary(),
                            is_managed,
                            agent_cnt,
                        ));
                    }
                }
                items.sort_by_key(|a| a.0.to_ascii_lowercase());
                if !items.is_empty() {
                    self.active_modal = Some(ActiveModal::MatrixDeleteMcps(
                        MatrixDeleteMcpsModalState { items },
                    ));
                }
                Task::none()
            }
            Message::ConfirmMatrixDeleteMcps { permanent } => {
                if self.batch_delete_in_progress {
                    return Task::none();
                }
                let Some(ActiveModal::MatrixDeleteMcps(modal)) = self.active_modal.take() else {
                    return Task::none();
                };
                self.batch_delete_in_progress = true;
                let engine = self.engine.clone();
                let settings = self.settings.clone();
                let scope = self.active_scope.clone();
                let items = modal.items;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let mut deleted = 0usize;
                            let mut errors = Vec::new();
                            for (name, _, _, _) in items {
                                match engine.delete_mcp_across_all_agents(
                                    &settings, &scope, &name, permanent,
                                ) {
                                    Ok(_) => deleted += 1,
                                    Err(e) => errors.push(format!("{name}: {e}")),
                                }
                            }
                            (deleted, errors)
                        })
                        .await
                        .unwrap_or_else(|e| (0, vec![format!("统一删除 MCP 任务中断: {e}")]))
                    },
                    move |(deleted, errors)| Message::MatrixDeleteMcpsFinished {
                        deleted,
                        errors,
                        permanent,
                    },
                )
            }
            Message::MatrixDeleteMcpsFinished {
                deleted,
                errors,
                permanent,
            } => {
                self.batch_delete_in_progress = false;
                self.matrix_selected_mcps.clear();
                self.selected_mcp_key = None;
                let verb = if permanent {
                    "已彻底跨全端删除"
                } else {
                    "已跨全端移除"
                };
                let mut msg = format!("{verb} {deleted} 项 MCP");
                if !errors.is_empty() {
                    msg.push_str(&format!(" · 失败 {}: {}", errors.len(), errors[0]));
                }
                self.status_banner = Some((msg, !errors.is_empty()));
                self.trigger_rescan()
            }
            Message::ProbeSelectedMatrixMcps => {
                let entries: Vec<McpServerEntry> = self
                    .snapshot
                    .mcp_servers
                    .iter()
                    .chain(self.snapshot.hub_only_mcps.iter())
                    .filter(|m| self.matrix_selected_mcps.contains(&m.canonical_key()))
                    .cloned()
                    .collect();
                self.start_batch_mcp_probe(entries)
            }
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let tokens = UiTokens::resolve(self.settings.theme);
        let s = Strings::for_lang(self.settings.language);

        let sidebar = self.view_sidebar(tokens, s);
        let animated_sidebar_w = self.current_sidebar_width();

        let mut layout = row![sidebar].width(Length::Fill).height(Length::Fill);

        if !self.settings.sidebar_collapsed && animated_sidebar_w >= 155.0 {
            let handle_active = self.sidebar_resizing || self.sidebar_resize_hovered;
            let line_color = if handle_active {
                tokens.accent
            } else {
                tokens.border_subtle
            };
            let line_width = if handle_active { 2.0 } else { 1.0 };
            let sash_line = container(Space::with_width(Length::Fixed(line_width)))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(line_color)),
                    ..Default::default()
                });
            let sash = mouse_area(
                container(sash_line)
                    .width(Length::Fixed(6.0))
                    .height(Length::Fill)
                    .center_x(Length::Fixed(6.0)),
            )
            .interaction(mouse::Interaction::ResizingHorizontally)
            .on_press(Message::SidebarResizeStart)
            .on_enter(Message::SidebarResizeHover(true))
            .on_exit(Message::SidebarResizeHover(false))
            .on_right_press(Message::SidebarResizeReset);
            layout = layout.push(sash);
        }

        layout = layout.push(self.view_main_area(tokens, s));

        let animated_drawer_w = self.current_drawer_width();
        if animated_drawer_w > 0.5 && self.has_any_drawer_selection() {
            let drawer_opt = self
                .view_detail_drawer(tokens, s)
                .or_else(|| mcp::view_mcp_detail_drawer(self, tokens, s))
                .or_else(|| store::view_skill_store_drawer(self, tokens, s))
                .or_else(|| store::view_mcp_store_drawer(self, tokens, s));
            if let Some(drawer) = drawer_opt {
                layout = layout.push(
                    container(drawer)
                        .width(Length::Fixed(animated_drawer_w))
                        .height(Length::Fill)
                        .clip(true),
                );
            }
        }

        let base = container(layout)
            .width(Length::Fill)
            .height(Length::Fill);

        if let Some(modal) = &self.active_modal {
            let modal_view = match modal {
                ActiveModal::CustomAgent(form) => modals::view_custom_agent_modal(tokens, s, form),
                ActiveModal::CopySkill(m) => modals::view_copy_modal(self, tokens, s, m),
                ActiveModal::Conflict(conflict) => modals::view_conflict_modal(tokens, s, conflict),
                ActiveModal::DeleteSkill(m) => modals::view_delete_modal(tokens, s, m),
                ActiveModal::DeleteMcp(m) => modals::view_delete_mcp_modal(tokens, s, m),
                ActiveModal::BatchDeleteSkills(m) => modals::view_batch_delete_modal(
                    tokens,
                    s,
                    m,
                    self.batch_delete_in_progress,
                ),
                ActiveModal::MatrixDeleteSkills(m) => modals::view_matrix_delete_skills_modal(
                    tokens,
                    s,
                    m,
                    self.batch_delete_in_progress,
                ),
                ActiveModal::MatrixDeleteMcps(m) => modals::view_matrix_delete_mcps_modal(
                    tokens,
                    s,
                    m,
                    self.batch_delete_in_progress,
                ),
                ActiveModal::InstallSkill(m) => modals::view_install_modal(self, tokens, s, m),
                ActiveModal::McpEditor(m) => mcp::view_mcp_editor_modal(tokens, s, m),
                ActiveModal::CopyMcp(m) => mcp::view_copy_mcp_modal(self, tokens, s, m),
                ActiveModal::StoreSkillInstall(m) => {
                    store::view_store_skill_install_modal(self, tokens, s, m)
                }
                ActiveModal::StoreSkillUpdate(m) => {
                    store::view_store_skill_update_modal(self, tokens, s, m)
                }
                ActiveModal::StoreMcpInstall(m) => {
                    store::view_store_mcp_install_modal(self, tokens, s, m)
                }
                ActiveModal::StoreUninstall(m) => {
                    store::view_store_uninstall_modal(self, tokens, s, m)
                }
                ActiveModal::BatchUpdateReview(m) => {
                    updates::view_batch_update_review_modal(self, tokens, s, m)
                }
                ActiveModal::BindSource(m) => updates::view_bind_source_modal(self, tokens, s, m),
                ActiveModal::UpdateSkill(m) => updates::view_update_skill_modal(self, tokens, s, m),
                ActiveModal::UpdateMcp(m) => updates::view_update_mcp_modal(self, tokens, s, m),
                ActiveModal::ManagedEnable(m) => {
                    modals::view_managed_enable_modal(self, tokens, s, m)
                }
                ActiveModal::ManagedDisable => modals::view_managed_disable_modal(self, tokens, s),
            };
            let p = self.modal_anim.value(self.anim_now).clamp(0.0, 1.0);
            let scrim = if tokens.is_dark {
                Color::from_rgba(0.0, 0.0, 0.0, 0.54 * p)
            } else {
                Color::from_rgba(0.06, 0.09, 0.14, 0.36 * p)
            };
            let overlay = opaque(
                container(modal_view)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(scrim)),
                        ..Default::default()
                    }),
            );
            stack![base, overlay]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            base.into()
        }
    }

    fn view_sidebar<'a>(&'a self, tokens: UiTokens, s: Strings) -> Element<'a, Message> {
        let detected_count = self.snapshot.agents.iter().filter(|a| a.detected).count();
        let has_app_update = self
            .app_update_result
            .as_ref()
            .is_some_and(|r| r.has_update);

        let visible_agents: Vec<_> = self
            .snapshot
            .agents
            .iter()
            .filter(|a| a.detected)
            .collect();

        // === 折叠态：极简高辨识度图标栏（全部导航、作用域、已装 Agent、自定义 Agent 与设置均显示图标 + 右侧提示） ===
        let animated_sidebar_w = self.current_sidebar_width();
        if animated_sidebar_w < 155.0 {
            let icon_tip = |btn: Element<'a, Message>, tip_text: String| -> Element<'a, Message> {
                tooltip(
                    btn,
                    container(ui_text(tip_text).size(11).color(tokens.text_primary))
                        .padding([5, 9])
                        .style(surface_card_style(tokens, false)),
                    tooltip::Position::Right,
                )
                .into()
            };

            let logo_btn = icon_tip(
                button(app_logo_image(28.0))
                    .padding(4)
                    .style(nav_button_style(tokens, false))
                    .on_press(Message::ToggleSidebarCollapsed)
                    .into(),
                format!("Skills Manager · {}", s.sidebar_expand),
            );

            let expand_btn = icon_tip(
                button(
                    container(ui_icon(UiIcon::SidebarExpand, 15.0, tokens.text_secondary))
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .center_x(Length::Fixed(20.0))
                        .center_y(Length::Fixed(20.0)),
                )
                .padding([6, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::ToggleSidebarCollapsed)
                .into(),
                s.sidebar_expand.to_string(),
            );

            let refresh_el = icon_tip(
                button(
                    container(ui_icon(UiIcon::Refresh, 14.0, tokens.text_secondary))
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .center_x(Length::Fixed(20.0))
                        .center_y(Length::Fixed(20.0)),
                )
                .padding([6, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::Refresh)
                .into(),
                s.refresh_local.to_string(),
            );

            let mut scope_rail = column![
                icon_tip(
                    button(
                        container(ui_icon(
                            UiIcon::Globe,
                            15.0,
                            if self.active_scope == Scope::Global {
                                tokens.text_primary
                            } else {
                                tokens.text_muted
                            },
                        ))
                        .width(Length::Fixed(22.0))
                        .height(Length::Fixed(22.0))
                        .center_x(Length::Fixed(22.0))
                        .center_y(Length::Fixed(22.0)),
                    )
                    .padding([6, 8])
                    .style(nav_button_style(tokens, self.active_scope == Scope::Global))
                    .on_press(Message::SelectScope(Scope::Global))
                    .into(),
                    s.scope_global.to_string(),
                ),
            ]
            .spacing(4)
            .align_x(Alignment::Center);

            for proj in &self.settings.pinned_projects {
                let scope = Scope::Project(proj.clone());
                let active = self.active_scope == scope;
                let label = scope.display_label();
                scope_rail = scope_rail.push(icon_tip(
                    button(
                        container(ui_icon(
                            UiIcon::Folder,
                            15.0,
                            if active {
                                tokens.text_primary
                            } else {
                                tokens.text_muted
                            },
                        ))
                        .width(Length::Fixed(22.0))
                        .height(Length::Fixed(22.0))
                        .center_x(Length::Fixed(22.0))
                        .center_y(Length::Fixed(22.0)),
                    )
                    .padding([6, 8])
                    .style(nav_button_style(tokens, active))
                    .on_press(Message::SelectScope(scope))
                    .into(),
                    label,
                ));
            }

            scope_rail = scope_rail.push(icon_tip(
                button(
                    container(ui_icon(UiIcon::Plus, 13.0, tokens.text_secondary))
                        .width(Length::Fixed(22.0))
                        .height(Length::Fixed(22.0))
                        .center_x(Length::Fixed(22.0))
                        .center_y(Length::Fixed(22.0)),
                )
                .padding([5, 8])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::PickProjectFolder)
                .into(),
                s.add_project.to_string(),
            ));

            let nav_icon_btn = |icon: UiIcon, active: bool, msg: Message, label: &str| {
                icon_tip(
                    button(
                        container(ui_icon(
                            icon,
                            16.0,
                            if active {
                                tokens.text_primary
                            } else {
                                tokens.text_muted
                            },
                        ))
                        .width(Length::Fixed(22.0))
                        .height(Length::Fixed(22.0))
                        .center_x(Length::Fixed(22.0))
                        .center_y(Length::Fixed(22.0)),
                    )
                    .padding([7, 8])
                    .style(nav_button_style(tokens, active))
                    .on_press(msg)
                    .into(),
                    label.to_string(),
                )
            };

            let mut agents_rail = column![].spacing(5).align_x(Alignment::Center);
            for agent in visible_agents {
                let active = matches!(&self.nav, MainNav::Agent(id) if id == &agent.id);
                let agent_updates = self.count_actionable_updates(Some(&agent.id));

                let mut tip_label = agent.name.clone();
                if agent_updates > 0 {
                    tip_label.push_str(&format!("  ↑{agent_updates}"));
                }

                let mut icon_inner = column![agent_brand_badge(&agent.id, tokens, 20.0, false)]
                    .spacing(2)
                    .align_x(Alignment::Center);
                if agent_updates > 0 {
                    icon_inner = icon_inner.push(
                        container(Space::with_width(Length::Fixed(10.0)))
                            .height(Length::Fixed(2.5))
                            .style(pill_badge_style(tokens.accent, tokens.accent)),
                    );
                }

                agents_rail = agents_rail.push(icon_tip(
                    button(
                        container(icon_inner)
                            .width(Length::Fixed(24.0))
                            .center_x(Length::Fixed(24.0)),
                    )
                    .padding([6, 7])
                    .style(nav_button_style(tokens, active))
                    .on_press(Message::SelectNav(MainNav::Agent(agent.id.clone())))
                    .into(),
                    tip_label,
                ));
            }

            let footer_rail = column![
                divider(tokens),
                icon_tip(
                    button(
                        container(ui_icon(UiIcon::Plus, 15.0, tokens.text_secondary))
                            .width(Length::Fixed(22.0))
                            .height(Length::Fixed(22.0))
                            .center_x(Length::Fixed(22.0))
                            .center_y(Length::Fixed(22.0)),
                    )
                    .padding([6, 8])
                    .style(subtle_button_style(tokens, false))
                    .on_press(Message::OpenCustomAgentModal)
                    .into(),
                    s.add_custom_agent.to_string(),
                ),
                icon_tip(
                    button(
                        container(ui_icon(
                            UiIcon::Settings,
                            15.0,
                            if self.nav == MainNav::Settings {
                                tokens.text_primary
                            } else {
                                tokens.text_secondary
                            },
                        ))
                        .width(Length::Fixed(22.0))
                        .height(Length::Fixed(22.0))
                        .center_x(Length::Fixed(22.0))
                        .center_y(Length::Fixed(22.0)),
                    )
                    .padding([6, 8])
                    .style(subtle_button_style(tokens, self.nav == MainNav::Settings))
                    .on_press(Message::SelectNav(MainNav::Settings))
                    .into(),
                    s.nav_settings.to_string(),
                ),
            ]
            .spacing(6)
            .align_x(Alignment::Center);

            let collapsed_body = column![
                logo_btn,
                expand_btn,
                refresh_el,
                divider(tokens),
                scope_rail,
                divider(tokens),
                nav_icon_btn(
                    UiIcon::Grid,
                    self.nav == MainNav::Matrix,
                    Message::SelectNav(MainNav::Matrix),
                    s.nav_matrix,
                ),
                nav_icon_btn(
                    UiIcon::Store,
                    self.nav == MainNav::SkillStore,
                    Message::SelectNav(MainNav::SkillStore),
                    s.nav_skill_store,
                ),
                nav_icon_btn(
                    UiIcon::Package,
                    self.nav == MainNav::McpStore,
                    Message::SelectNav(MainNav::McpStore),
                    s.nav_mcp_store,
                ),
                divider(tokens),
                scrollable(
                    container(agents_rail)
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                )
                .style(thin_scrollable_style(tokens))
                .height(Length::Fill),
                footer_rail,
            ]
            .spacing(7)
            .padding([12, 8])
            .align_x(Alignment::Center)
            .height(Length::Fill);

            return container(collapsed_body)
                .width(Length::Fixed(animated_sidebar_w))
                .height(Length::Fill)
                .clip(true)
                .style(sidebar_style(tokens))
                .into();
        }

        // === 展开态：简洁顶栏（刷新本机扫描 + 收起侧栏，避免与主区「检查更新」重复） ===
        let header = row![
            app_logo_image(28.0),
            text("Skills Manager")
                .size(14)
                .font(FONT_UI_BOLD)
                .color(tokens.text_primary)
                .wrapping(text::Wrapping::None),
            Space::with_width(Length::Fill),
            tooltip(
                button(ui_icon(UiIcon::Refresh, 13.0, tokens.text_secondary))
                    .style(subtle_button_style(tokens, false))
                    .padding([5, 6])
                    .on_press(Message::Refresh),
                container(
                    text(s.refresh_local)
                        .size(11)
                        .color(tokens.text_primary)
                )
                .padding([4, 8])
                .style(surface_card_style(tokens, false)),
                tooltip::Position::Bottom,
            ),
            tooltip(
                button(ui_icon(UiIcon::SidebarCollapse, 13.0, tokens.text_secondary))
                    .style(subtle_button_style(tokens, false))
                    .padding([5, 6])
                    .on_press(Message::ToggleSidebarCollapsed),
                container(text(s.sidebar_collapse).size(11).color(tokens.text_primary))
                    .padding([4, 8])
                    .style(surface_card_style(tokens, false)),
                tooltip::Position::Bottom,
            ),
        ]
        .spacing(5)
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

        let skill_store_btn = button(
            row![
                container(ui_icon(
                    UiIcon::Store,
                    15.0,
                    if self.nav == MainNav::SkillStore {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    }
                ))
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0))
                .center_x(Length::Fixed(18.0))
                .center_y(Length::Fixed(18.0)),
                text(s.nav_skill_store)
                    .size(13)
                    .font(if self.nav == MainNav::SkillStore {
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
        .style(nav_button_style(tokens, self.nav == MainNav::SkillStore))
        .on_press(Message::SelectNav(MainNav::SkillStore));

        let mcp_store_btn = button(
            row![
                container(ui_icon(
                    UiIcon::Package,
                    15.0,
                    if self.nav == MainNav::McpStore {
                        tokens.text_primary
                    } else {
                        tokens.text_muted
                    }
                ))
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0))
                .center_x(Length::Fixed(18.0))
                .center_y(Length::Fixed(18.0)),
                text(s.nav_mcp_store)
                    .size(13)
                    .font(if self.nav == MainNav::McpStore {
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
        .style(nav_button_style(tokens, self.nav == MainNav::McpStore))
        .on_press(Message::SelectNav(MainNav::McpStore));

        let mut agents_list = column![].spacing(3);
        let max_agent_chars = ((self.sidebar_width() - 88.0) / 7.5).clamp(11.0, 42.0) as usize;
        if visible_agents.is_empty() && !self.loading {
            agents_list = agents_list.push(text(s.empty_agents).size(12).color(tokens.text_muted));
        } else {
            for agent in visible_agents {
                let active = matches!(&self.nav, MainNav::Agent(id) if id == &agent.id);

                let agent_updates = self.count_actionable_updates(Some(&agent.id));
                let name_budget = if agent_updates > 0 {
                    max_agent_chars.saturating_sub(4).max(10)
                } else {
                    max_agent_chars
                };
                let display_agent_name = truncate_single_line(&agent.name, name_budget);

                let mut label_row = row![
                    agent_brand_badge(&agent.id, tokens, 18.0, false),
                    ui_text(display_agent_name)
                        .size(13)
                        .font(if active { FONT_UI_BOLD } else { FONT_UI })
                        .color(if active {
                            tokens.text_primary
                        } else {
                            tokens.text_secondary
                        })
                        .wrapping(text::Wrapping::None),
                    Space::with_width(Length::Fill),
                ]
                .spacing(7)
                .align_y(Alignment::Center);

                if agent_updates > 0 {
                    label_row = label_row.push(
                        container(
                            mono_text(format!("↑{agent_updates}"))
                                .size(10)
                                .color(tokens.accent)
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([2, 6])
                        .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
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

        let mut settings_btn_row = row![
            ui_icon(
                UiIcon::Settings,
                13.0,
                if self.nav == MainNav::Settings {
                    tokens.text_primary
                } else {
                    tokens.text_secondary
                },
            ),
            text(s.nav_settings)
                .size(12)
                .font(if self.nav == MainNav::Settings {
                    FONT_UI_BOLD
                } else {
                    FONT_UI
                })
                .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        if has_app_update {
            settings_btn_row = settings_btn_row.push(
                container(Space::with_width(Length::Fixed(6.0)))
                    .width(Length::Fixed(6.0))
                    .height(Length::Fixed(6.0))
                    .style(pill_badge_style(tokens.accent, tokens.accent)),
            );
        }

        let footer = column![
            divider(tokens),
            row![
                button(
                    row![
                        ui_icon(UiIcon::Plus, 13.0, tokens.text_secondary),
                        text(s.add_custom_agent.trim_start_matches("+ "))
                            .size(12)
                            .wrapping(text::Wrapping::None),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(subtle_button_style(tokens, false))
                .on_press(Message::OpenCustomAgentModal),
                button(settings_btn_row)
                    .padding([7, 10])
                    .style(subtle_button_style(tokens, self.nav == MainNav::Settings))
                    .on_press(Message::SelectNav(MainNav::Settings)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        let body = column![
            header,
            divider(tokens),
            scope_col,
            divider(tokens),
            section_eyebrow(s.section_workspace, tokens),
            matrix_btn,
            divider(tokens),
            section_eyebrow(s.section_discover, tokens),
            skill_store_btn,
            mcp_store_btn,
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

        let expanded_inner_w = self
            .settings
            .sidebar_width
            .map(|w| w as f32)
            .unwrap_or_else(|| self.default_expanded_sidebar_width())
            .clamp(196.0, self.max_sidebar_width());

        container(
            container(body)
                .width(Length::Fixed(expanded_inner_w))
                .height(Length::Fill),
        )
        .width(Length::Fixed(animated_sidebar_w))
        .height(Length::Fill)
        .clip(true)
        .style(sidebar_style(tokens))
        .into()
    }

    fn view_main_area<'a>(&'a self, tokens: UiTokens, s: Strings) -> Element<'a, Message> {
        let activity_phase =
            cyclic_phase(self.anim_epoch, self.anim_now, Duration::from_millis(1400));

        if self.loading && !self.initial_scan_done {
            return container(
                column![
                    app_logo_image(56.0),
                    text(s.loading).size(14).color(tokens.text_muted),
                    container(activity_bar(tokens, activity_phase, tokens.accent))
                        .width(Length::Fixed(220.0)),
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

        // 固定双槽结构：notices_slot 始终位于索引 0，主视图始终位于索引 1，
        // 避免提示条出现/消失时改变子组件索引而导致滚动条状态被 iced 重置回顶。
        let mut notices = column![].spacing(8).width(Length::Fill);
        let mut has_notices = false;

        let mut bg_notes: Vec<String> = Vec::new();
        if self.updating_in_progress {
            let desc = self
                .active_update_label
                .clone()
                .unwrap_or_else(|| s.bg_updating_label.to_string());
            bg_notes.push(format!("{} · {desc}", s.bg_updating_label));
        }
        if self.checking_updates {
            bg_notes.push(s.bg_checking_updates.to_string());
        }
        if self.backup_op_in_progress {
            bg_notes.push(s.bg_backup_running.to_string());
        }
        if self.managed_op_in_progress {
            bg_notes.push(match self.settings.language {
                Language::ZhCn => "正在执行托管仓迁移 / 同步...".to_string(),
                Language::EnUs => "Running Managed Hub operation...".to_string(),
            });
        }
        if self.batch_probe_active {
            bg_notes.push(match self.settings.language {
                Language::ZhCn => format!(
                    "正在批量探测 MCP 服务 ({}/{})...",
                    self.batch_probe_done, self.batch_probe_total
                ),
                Language::EnUs => format!(
                    "Probing MCP servers ({}/{})...",
                    self.batch_probe_done, self.batch_probe_total
                ),
            });
        }
        if self.batch_delete_in_progress {
            bg_notes.push(match self.settings.language {
                Language::ZhCn => "正在后台执行批量删除...".to_string(),
                Language::EnUs => "Deleting selected items in background...".to_string(),
            });
        }
        if !bg_notes.is_empty() {
            has_notices = true;
            notices = notices.push(
                container(
                    column![
                        row![
                            pulsing_dot(tokens.accent, activity_phase),
                            ui_icon(UiIcon::Upgrade, 13.0, tokens.accent),
                            ui_text(bg_notes.join("   |   "))
                                .size(12)
                                .color(tokens.accent),
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center),
                        activity_bar(tokens, activity_phase, tokens.accent),
                    ]
                    .spacing(6),
                )
                .padding([7, 12])
                .width(Length::Fill)
                .style(badge_style(tokens.accent_soft, tokens.accent)),
            );
        }

        if let Some((banner, is_err)) = &self.status_banner {
            has_notices = true;
            let (fg, bg) = if *is_err {
                (tokens.danger, tokens.danger_soft)
            } else {
                (tokens.success, tokens.success_soft)
            };
            let mut banner_col = column![row![
                ui_text(banner).size(12).color(fg),
                Space::with_width(Length::Fill),
                button(ui_icon(UiIcon::X, 11.0, fg))
                    .padding([4, 6])
                    .style(ghost_action_button_style(tokens))
                    .on_press(Message::DismissBanner),
            ]
            .align_y(Alignment::Center)]
            .spacing(5);
            if !*is_err {
                if let Some(set_at) = self.status_banner_set_at {
                    let elapsed = self
                        .anim_now
                        .saturating_duration_since(set_at)
                        .as_secs_f32();
                    let remaining = (1.0 - elapsed / 4.5).clamp(0.0, 1.0);
                    banner_col = banner_col.push(countdown_hairline(tokens, remaining, fg));
                }
            }
            notices = notices.push(
                container(banner_col)
                    .padding([7, 12])
                    .width(Length::Fill)
                    .style(badge_style(bg, fg)),
            );
        }

        let notices_slot = container(notices)
            .width(Length::Fill)
            .padding(if has_notices {
                iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 12.0,
                    left: 0.0,
                }
            } else {
                iced::Padding::ZERO
            });

        let page_content: Element<'a, Message> = match &self.nav {
            MainNav::Matrix => matrix::view_matrix(self, tokens, s),
            MainNav::SkillStore => store::view_skill_store(self, tokens, s),
            MainNav::McpStore => store::view_mcp_store(self, tokens, s),
            MainNav::Settings => settings::view_settings_page(self, tokens, s),
            MainNav::Agent(agent_id) => {
                let mut agent_col = column![].spacing(12).height(Length::Fill);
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

                    let agent_updates = self.count_actionable_updates(Some(&agent.id));
                    let mut header_actions = row![].spacing(8).align_y(Alignment::Center);

                    let mut check_btn = button(
                        row![
                            ui_icon(UiIcon::Upgrade, 13.0, tokens.text_secondary),
                            text(if self.checking_updates {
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
                    if !self.checking_updates {
                        check_btn = check_btn.on_press(Message::CheckUpdatesNow);
                    }
                    header_actions = header_actions.push(check_btn);

                    if agent_updates > 0 {
                        let mut up_all = button(
                            row![
                                ui_icon(UiIcon::Upgrade, 13.0, tokens.primary_fg),
                                text(if self.updating_in_progress {
                                    s.btn_updating.to_string()
                                } else {
                                    format!("{} ({agent_updates})", s.btn_update_all)
                                })
                                .size(12)
                                .font(FONT_UI_BOLD)
                                .wrapping(text::Wrapping::None),
                            ]
                            .spacing(5)
                            .align_y(Alignment::Center),
                        )
                        .padding([8, 13])
                        .style(primary_button_style(tokens));
                        if !self.updating_in_progress {
                            up_all = up_all.on_press(Message::UpdateAllAvailable {
                                agent_filter: Some(agent.id.clone()),
                            });
                        }
                        header_actions = header_actions.push(up_all);
                    }

                    if agent.supports_skills() {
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
                    if let Some(dir) = &agent.primary_skills_dir {
                        header_actions = header_actions.push(
                            button(
                                row![
                                    ui_icon(UiIcon::External, 13.0, tokens.text_secondary),
                                    text(s.detail_open_dir)
                                        .size(12)
                                        .wrapping(text::Wrapping::None),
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
                            button(
                                text(s.delete_custom_agent)
                                    .size(12)
                                    .wrapping(text::Wrapping::None),
                            )
                            .padding([8, 12])
                            .style(danger_button_style(tokens))
                            .on_press(Message::DeleteCustomAgent(agent.id.clone())),
                        );
                    }

                    let hero_identity = row![
                        agent_brand_badge(&agent.id, tokens, 36.0, false),
                        column![
                            badges_row,
                            mono_text(format!("{path_hint}   ·   {mcp_hint}"))
                                .size(10)
                                .color(tokens.text_muted),
                        ]
                        .spacing(5)
                        .width(Length::Fill),
                    ]
                    .spacing(14)
                    .align_y(Alignment::Center)
                    .width(Length::Fill);

                    let hero_inner: Element<'a, Message> = if self.main_content_width() < 920.0 {
                        column![hero_identity, header_actions].spacing(10).into()
                    } else {
                        row![hero_identity, header_actions]
                            .spacing(12)
                            .align_y(Alignment::Center)
                            .into()
                    };

                    let hero_card = container(hero_inner)
                        .padding([16, 20])
                        .width(Length::Fill)
                        .style(hero_panel_style(tokens));

                    agent_col = agent_col.push(hero_card);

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

                    agent_col = agent_col.push(tabs_row);

                    match self.agent_tab {
                        AgentTab::Skills => {
                            let visible_skills = self.visible_skills_for_agent(&agent.id);
                            let visible_total = visible_skills.len();
                            let selected_visible = visible_skills
                                .iter()
                                .filter(|sk| {
                                    self.batch_selected_keys
                                        .contains(&(sk.agent_id.clone(), sk.path.clone()))
                                })
                                .count();
                            let selected_for_agent = self
                                .batch_selected_keys
                                .iter()
                                .filter(|(aid, _)| aid == &agent.id)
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
                            if selected_for_agent > 0 {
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

                            if selected_for_agent > 0 {
                                let deletable_count = self
                                    .snapshot
                                    .skills
                                    .iter()
                                    .filter(|sk| {
                                        sk.agent_id == agent.id
                                            && self
                                                .batch_selected_keys
                                                .contains(&(sk.agent_id.clone(), sk.path.clone()))
                                            && !sk.origin.is_read_only()
                                    })
                                    .count();
                                filter_row = filter_row.push(
                                    button(
                                        row![
                                            ui_icon(UiIcon::Copy, 12.0, tokens.primary_fg),
                                            text(format!(
                                                "{} ({})",
                                                s.btn_batch_copy, selected_for_agent
                                            ))
                                            .size(12)
                                            .font(FONT_UI_BOLD)
                                            .wrapping(text::Wrapping::None),
                                        ]
                                        .spacing(5)
                                        .align_y(Alignment::Center),
                                    )
                                    .padding([6, 13])
                                    .style(primary_button_style(tokens))
                                    .on_press(Message::OpenBatchCopyModal),
                                );
                                if deletable_count > 0 {
                                    let mut del_btn = button(
                                        row![
                                            ui_icon(UiIcon::Trash, 12.0, tokens.danger),
                                            text(format!(
                                                "{} ({deletable_count})",
                                                s.btn_batch_delete
                                            ))
                                            .size(12)
                                            .font(FONT_UI_BOLD)
                                            .wrapping(text::Wrapping::None),
                                        ]
                                        .spacing(5)
                                        .align_y(Alignment::Center),
                                    )
                                    .padding([6, 13])
                                    .style(danger_button_style(tokens));
                                    if !self.batch_delete_in_progress {
                                        del_btn = del_btn.on_press(Message::OpenBatchDeleteModal);
                                    }
                                    filter_row = filter_row.push(del_btn);
                                }
                            }

                            agent_col = agent_col.push(filter_row);
                            agent_col =
                                agent_col.push(self.view_agent_skills_list(tokens, s, &agent.id));
                        }
                        AgentTab::Mcp => {
                            agent_col =
                                agent_col.push(mcp::view_agent_mcp_panel(self, tokens, s, agent));
                        }
                    }
                }
                agent_col.into()
            }
        };

        let root = column![notices_slot, page_content]
            .padding(18)
            .height(Length::Fill);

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
            let batch_checked = self
                .batch_selected_keys
                .contains(&(skill.agent_id.clone(), skill.path.clone()));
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

            let mut badge_row = row![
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

            match &skill.origin {
                SkillOrigin::Managed { link_kind, .. } => {
                    let lbl = match (skill.enabled, link_kind) {
                        (true, Some(LinkKind::Symlink)) => s.badge_managed_symlink,
                        (true, Some(LinkKind::Junction)) => s.badge_managed_junction,
                        _ => s.badge_managed,
                    };
                    badge_row = badge_row.push(
                        container(
                            text(lbl)
                                .size(10)
                                .color(tokens.accent)
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.accent_soft, tokens.accent)),
                    );
                }
                SkillOrigin::Symlink { .. } => {
                    badge_row = badge_row.push(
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
                _ => {}
            }
            if has_diff && !skill.origin.is_read_only() {
                badge_row = badge_row.push(
                    container(
                        text(s.badge_diff)
                            .size(10)
                            .color(tokens.warning)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([2, 7])
                    .style(pill_badge_style(tokens.warning_soft, tokens.warning)),
                );
            }

            let skill_update = self
                .update_report
                .skills
                .get(&(skill.agent_id.clone(), skill.canonical_key()));
            if let Some(st) = skill_update {
                if st.has_actionable_update() {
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
                } else if matches!(st.kind, SkillUpdateKind::SuggestedStoreMatch { .. }) {
                    badge_row = badge_row.push(
                        container(
                            text(s.badge_suggested_source)
                                .size(10)
                                .color(tokens.text_secondary)
                                .wrapping(text::Wrapping::None),
                        )
                        .padding([2, 7])
                        .style(pill_badge_style(tokens.bg_recessed, tokens.border_strong)),
                    );
                }
                if st.locally_modified {
                    badge_row = badge_row.push(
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
            }

            let mut meta_parts = vec![skill.dir_name.clone(), format!("{} files", skill.file_count)];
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
                    ui_text(&skill.display_name)
                        .size(14)
                        .font(FONT_UI_BOLD)
                        .color(tokens.text_primary),
                    badge_row,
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

            // 右侧克制中性快捷按钮栏（更新/绑定、禁用/启用、复制到其他 Agent、删除）
            let mut action_row = row![].spacing(6).align_y(Alignment::Center);

            if let Some(st) = skill_update {
                if st.has_actionable_update() {
                    action_row = action_row.push(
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
                        .on_press(Message::OpenUpdateSkillModal {
                            skill: skill.clone(),
                            status: st.clone(),
                        }),
                    );
                } else if let SkillUpdateKind::SuggestedStoreMatch { item } = &st.kind {
                    action_row = action_row.push(
                        button(
                            row![
                                ui_icon(UiIcon::Link, 11.0, tokens.text_secondary),
                                text(s.btn_accept_match).size(11),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .padding([6, 10])
                        .style(subtle_button_style(tokens, false))
                        .on_press(Message::AcceptSuggestedSkillMatch {
                            skill: skill.clone(),
                            item: item.as_ref().clone(),
                        }),
                    );
                }
            }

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
                    .on_press(Message::ToggleSkillBatchSelect(
                        skill.agent_id.clone(),
                        skill.path.clone(),
                    )),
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
            .chain(self.snapshot.hub_only_skills.iter())
            .find(|sk| &sk.agent_id == agent_id && &sk.path == path)?;

        let origin_str = match &skill.origin {
            SkillOrigin::Native => "Native Directory".to_string(),
            SkillOrigin::PluginReadOnly { plugin_name } => format!("Plugin (RO): {plugin_name}"),
            SkillOrigin::Symlink { target } => format!("Symlink -> {}", target.display()),
            SkillOrigin::Managed { target, link_kind } => {
                let kind_lbl = link_kind.map(|k| k.label()).unwrap_or("Disabled");
                format!("Managed Hub ({kind_lbl}) -> {}", target.display())
            }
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

        let skill_update = self
            .update_report
            .skills
            .get(&(skill.agent_id.clone(), skill.canonical_key()));
        let mut update_col = column![
            row![
                section_eyebrow(s.detail_update_section, tokens),
                Space::with_width(Length::Fill),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(6);

        if !skill.origin.is_read_only() {
            update_col = column![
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
                    .on_press(Message::OpenBindSkillSourceModal(skill.clone())),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(6);

            if let Some(st) = skill_update {
                if let Some(lbl) = &st.source_label {
                    update_col = update_col.push(
                        mono_text(lbl).size(10).color(tokens.text_secondary),
                    );
                }
                match &st.kind {
                    SkillUpdateKind::UpdateAvailable | SkillUpdateKind::LocalGitAhead => {
                        let sha_hint = format!(
                            "{} → {}",
                            st.current_commit
                                .as_deref()
                                .map(|c| &c[..c.len().min(7)])
                                .unwrap_or("—"),
                            st.latest_commit
                                .as_deref()
                                .map(|c| &c[..c.len().min(7)])
                                .unwrap_or("latest")
                        );
                        update_col = update_col.push(
                            row![
                                container(mono_text(sha_hint).size(10).color(tokens.accent))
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
                                .on_press(Message::OpenUpdateSkillModal {
                                    skill: skill.clone(),
                                    status: st.clone(),
                                }),
                            ]
                            .align_y(Alignment::Center),
                        );
                    }
                    SkillUpdateKind::SuggestedStoreMatch { item } => {
                        update_col = update_col.push(
                            row![
                                ui_text(format!("疑似匹配 {}", item.repo))
                                    .size(11)
                                    .color(tokens.text_secondary),
                                Space::with_width(Length::Fill),
                                button(text(s.btn_accept_match).size(11))
                                    .padding([4, 10])
                                    .style(subtle_button_style(tokens, false))
                                    .on_press(Message::AcceptSuggestedSkillMatch {
                                        skill: skill.clone(),
                                        item: item.as_ref().clone(),
                                    }),
                            ]
                            .align_y(Alignment::Center),
                        );
                    }
                    SkillUpdateKind::UpToDate => {
                        update_col = update_col.push(
                            text(format!("✓ {}", s.badge_up_to_date))
                                .size(11)
                                .color(tokens.success),
                        );
                    }
                    SkillUpdateKind::CheckFailed(err) => {
                        update_col = update_col.push(ui_text(err).size(11).color(tokens.warning));
                    }
                    SkillUpdateKind::Untracked => {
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
        }

        let update_box = container(update_col)
            .padding(12)
            .width(Length::Fill)
            .style(surface_card_style(tokens, false));

        let mut body = column![header, divider(tokens), meta_box]
            .spacing(12)
            .padding(16)
            .height(Length::Fill);
        if !skill.origin.is_read_only() {
            body = body.push(update_box);
        }
        body = body
            .push(section_eyebrow(s.detail_preview, tokens))
            .push(
                scrollable(container(md_view).padding([4, 6]))
                    .style(thin_scrollable_style(tokens))
                    .height(Length::Fill),
            );

        Some(
            container(body)
                .width(Length::Fixed(self.drawer_width()))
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

/// 将 MCP stdio 参数数组格式化为单行输入框文本（含空格或引号的参数自动加双引号保护，保留 Windows 路径反斜杠）
fn format_args_for_input(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            let needs_quote = arg.is_empty()
                || arg
                    .chars()
                    .any(|c| c.is_whitespace() || c == '"' || c == '\'');
            if !needs_quote {
                return arg.clone();
            }
            let mut out = String::with_capacity(arg.len() + 2);
            out.push('"');
            let mut backslashes = 0usize;
            for ch in arg.chars() {
                if ch == '\\' {
                    backslashes += 1;
                } else if ch == '"' {
                    for _ in 0..(backslashes * 2 + 1) {
                        out.push('\\');
                    }
                    out.push('"');
                    backslashes = 0;
                } else {
                    for _ in 0..backslashes {
                        out.push('\\');
                    }
                    backslashes = 0;
                    out.push(ch);
                }
            }
            for _ in 0..(backslashes * 2) {
                out.push('\\');
            }
            out.push('"');
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 解析 MCP stdio 单行参数输入框文本（支持双引号、单引号与转义引号，兼容 Windows 反斜杠路径）
fn parse_args_from_input(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut in_double = false;
    let mut in_single = false;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                current.push(ch);
            }
            continue;
        }
        if in_double {
            if ch == '\\' {
                let mut bs = 1usize;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    bs += 1;
                }
                if chars.peek() == Some(&'"') {
                    for _ in 0..(bs / 2) {
                        current.push('\\');
                    }
                    if bs % 2 == 1 {
                        chars.next();
                        current.push('"');
                    } else {
                        chars.next();
                        in_double = false;
                    }
                } else {
                    for _ in 0..bs {
                        current.push('\\');
                    }
                }
            } else if ch == '"' {
                in_double = false;
            } else {
                current.push(ch);
            }
            continue;
        }

        if ch.is_whitespace() {
            if in_token {
                out.push(std::mem::take(&mut current));
                in_token = false;
            }
        } else if ch == '"' {
            in_token = true;
            in_double = true;
        } else if ch == '\'' {
            in_token = true;
            in_single = true;
        } else {
            in_token = true;
            current.push(ch);
        }
    }
    if in_token {
        out.push(current);
    }
    out
}

#[cfg(test)]
mod app_tests {
    use super::{format_args_for_input, parse_args_from_input};

    #[test]
    fn mcp_args_roundtrip_preserves_spaces_quotes_and_windows_paths() {
        let original = vec![
            "-y".to_string(),
            "@modelcontextprotocol/server-filesystem".to_string(),
            r"C:\Program Files\My Workspace\docs".to_string(),
            "--label=hello world".to_string(),
            r#"say "hi""#.to_string(),
            r"C:\trailing\slash\".to_string(),
        ];
        let formatted = format_args_for_input(&original);
        let parsed = parse_args_from_input(&formatted);
        assert_eq!(parsed, original);
    }

    #[test]
    fn mcp_args_parser_supports_single_and_double_quotes() {
        let parsed = parse_args_from_input(r#"--dir 'C:\Users\Alice Smith\proj' --flag="a b" plain"#);
        assert_eq!(
            parsed,
            vec![
                "--dir",
                r"C:\Users\Alice Smith\proj",
                "--flag=a b",
                "plain",
            ]
        );
    }
}
