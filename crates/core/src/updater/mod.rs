pub mod checker;
pub mod executor;
pub mod provenance;

pub use checker::{check_single_mcp_update, check_workspace_updates, should_run_auto_check};
pub use executor::{
    apply_mcp_update, apply_skill_updates, rewrite_mcp_transport_version, McpUpgradeMode,
    SkillUpdateBatchOutcome, SkillUpdateTarget,
};
pub use provenance::{
    bind_mcp_registry_source, bind_skill_git_source, detect_local_git_skill, find_linked_mcp_peers,
    find_linked_skill_peers, infer_mcp_source, inherit_mcp_source, inherit_skill_source,
    load_sources, mcp_source_key, record_mcp_source, record_skill_source, remove_mcp_source,
    remove_skill_source, save_sources, skill_source_key,
};
