pub mod installer;
pub mod ops;
pub mod scanner;

pub use installer::{
    discover_skill_candidates_in_dir, fetch_git_source, fetch_git_source_with_settings,
    inspect_local_source, parse_git_spec, ParsedGitSpec, SkillCandidate, StagedSkillBundle,
};
pub use ops::{
    copy_skill_dir_to_agent, copy_skill_to_agent, create_skill_template, delete_skill,
    toggle_skill, validate_skill_dir_name, ConflictResolution, CopyOutcome,
};
pub use scanner::{
    compute_skill_dir_stats, compute_skill_scan_entry_stats, compute_skill_scan_hash,
    disabled_meta_path, parse_skill_markdown, scan_agent_skills, scan_agent_skills_with_cache,
    scan_agent_skills_with_managed, DisabledSkillMeta,
};
