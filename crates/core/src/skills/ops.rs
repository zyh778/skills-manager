use crate::error::{CoreError, Result};
use crate::model::{AgentProfile, Scope, SkillEntry};
use crate::safety::{copy_dir_recursive, move_dir_resilient, safe_delete_path, BackupManager};
use crate::skills::scanner::{compute_skill_dir_stats, disabled_meta_path, DisabledSkillMeta};
use crate::store::{atomic_write_bytes, AppPaths};
use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};

/// 跨 Agent 复制出现同名且内容不一致时的冲突解决策略
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    OverwriteWithBackup,
    Rename,
    Skip,
}

/// 单次跨 Agent 复制的执行结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyOutcome {
    Installed {
        target_agent_id: String,
        target_path: PathBuf,
    },
    SkippedIdentical {
        target_agent_id: String,
    },
    Conflict {
        target_agent_id: String,
        target_agent_name: String,
        target_path: PathBuf,
        source_hash: String,
        target_hash: String,
        existing_enabled: bool,
    },
    Renamed {
        target_agent_id: String,
        new_dir_name: String,
        target_path: PathBuf,
    },
    Skipped {
        target_agent_id: String,
    },
}

/// 校验目录名安全，防止路径穿越
pub fn validate_skill_dir_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
    {
        return Err(CoreError::InvalidInput(format!(
            "无效的 Skill 目录名: '{name}'"
        )));
    }
    Ok(trimmed.to_string())
}

/// 通过外部隔离仓实现 Skill 快速启用/禁用（零侵入、免管理员权限）
pub fn toggle_skill(app_paths: &AppPaths, skill: &SkillEntry, target_enabled: bool) -> Result<PathBuf> {
    if skill.origin.is_read_only() {
        return Err(CoreError::ReadOnly(format!(
            "插件内嵌 Skill '{}' 为只读，无法直接开关，请先复制导出到目标 Agent",
            skill.display_name
        )));
    }
    if skill.enabled == target_enabled {
        return Ok(skill.path.clone());
    }

    // 托管模式（Global）下的受管 Skill：启停变为增删软链/Junction
    if matches!(skill.scope, Scope::Global)
        && skill.origin.is_managed()
        && crate::managed::is_managed_enabled(app_paths)
    {
        return crate::managed::toggle_managed_skill(app_paths, skill, target_enabled);
    }

    app_paths.ensure_dirs()?;

    if !target_enabled {
        // 启用 -> 禁用：原子移入外部隔离仓并记录原始父目录
        let disabled_parent = app_paths.disabled_skills_dir(&skill.scope, &skill.agent_id);
        fs::create_dir_all(&disabled_parent).map_err(|e| CoreError::io(&disabled_parent, e))?;
        let dst = disabled_parent.join(&skill.dir_name);
        if dst.exists() {
            return Err(CoreError::AlreadyExists(format!(
                "隔离仓中已存在同名禁用项: {}",
                dst.display()
            )));
        }
        move_dir_resilient(&skill.path, &dst)?;
        let meta = DisabledSkillMeta {
            original_parent_dir: skill.active_parent_dir.clone(),
            disabled_at: Utc::now(),
        };
        let meta_json = serde_json::to_string_pretty(&meta)?;
        atomic_write_bytes(&disabled_meta_path(&dst), meta_json.as_bytes())?;
        Ok(dst)
    } else {
        // 禁用 -> 启用：读出原父目录并移回激活位置
        let meta_file = disabled_meta_path(&skill.path);
        let target_parent = fs::read_to_string(&meta_file)
            .ok()
            .and_then(|s| serde_json::from_str::<DisabledSkillMeta>(&s).ok())
            .map(|m| m.original_parent_dir)
            .unwrap_or_else(|| skill.active_parent_dir.clone());

        fs::create_dir_all(&target_parent).map_err(|e| CoreError::io(&target_parent, e))?;
        let dst = target_parent.join(&skill.dir_name);
        if dst.exists() {
            return Err(CoreError::AlreadyExists(format!(
                "激活目录中已存在同名 Skill: {}",
                dst.display()
            )));
        }
        move_dir_resilient(&skill.path, &dst)?;
        if meta_file.exists() {
            let _ = fs::remove_file(&meta_file);
        }
        Ok(dst)
    }
}

/// 删除 Skill（默认进系统回收站；软链仅删链接本身；禁用项同步清理 meta 文件）
pub fn delete_skill(skill: &SkillEntry, permanent: bool) -> Result<()> {
    if skill.origin.is_read_only() {
        return Err(CoreError::ReadOnly(format!(
            "插件内嵌 Skill '{}' 为只读，无法直接删除",
            skill.display_name
        )));
    }
    if skill.origin.is_managed() && !crate::safety::is_symlink(&skill.path) {
        return Err(CoreError::InvalidInput(format!(
            "托管 Skill '{}' 的路径指向中心仓实体，请通过托管解绑或清仓接口删除",
            skill.display_name
        )));
    }
    safe_delete_path(&skill.path, permanent)?;
    if !skill.enabled {
        let meta_file = disabled_meta_path(&skill.path);
        if meta_file.exists() {
            let _ = fs::remove_file(meta_file);
        }
    }
    Ok(())
}

fn find_existing_target(
    app_paths: &AppPaths,
    target_agent: &AgentProfile,
    target_scope: &Scope,
    dir_name: &str,
) -> Option<(PathBuf, bool)> {
    for dir in &target_agent.skills_dirs {
        let candidate = dir.join(dir_name);
        if candidate.is_dir() {
            return Some((candidate, true));
        }
    }
    let disabled = app_paths
        .disabled_skills_dir(target_scope, &target_agent.id)
        .join(dir_name);
    if disabled.is_dir() {
        return Some((disabled, false));
    }
    None
}

fn allocate_unique_dir_name(base_dir: &Path, dir_name: &str) -> String {
    let first = format!("{dir_name}-copy");
    if !base_dir.join(&first).exists() {
        return first;
    }
    for idx in 2..1000 {
        let candidate = format!("{dir_name}-copy-{idx}");
        if !base_dir.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{dir_name}-{}", Utc::now().timestamp())
}

/// 从任意有效 Skill 源目录安装到目标 Agent（带哈希比对、冲突检测与覆盖前备份）
pub fn copy_skill_dir_to_agent(
    app_paths: &AppPaths,
    max_backups: usize,
    source_dir: &Path,
    dir_name: &str,
    target_agent: &AgentProfile,
    target_scope: &Scope,
    resolution: Option<ConflictResolution>,
) -> Result<CopyOutcome> {
    let clean_name = validate_skill_dir_name(dir_name)?;
    if !source_dir.join("SKILL.md").is_file() {
        return Err(CoreError::InvalidInput(format!(
            "源目录缺少 SKILL.md: {}",
            source_dir.display()
        )));
    }
    if matches!(target_scope, Scope::Global) && crate::managed::is_managed_enabled(app_paths) {
        return crate::managed::install_skill_dir_managed(
            app_paths,
            max_backups,
            source_dir,
            &clean_name,
            target_agent,
            resolution,
        );
    }
    let primary_dir = target_agent.primary_skills_dir.as_ref().ok_or_else(|| {
        CoreError::InvalidInput(format!("目标 Agent '{}' 不支持 Skills 目录", target_agent.name))
    })?;

    let (source_hash, _, _) = compute_skill_dir_stats(source_dir)?;

    if let Some((existing_path, existing_enabled)) =
        find_existing_target(app_paths, target_agent, target_scope, &clean_name)
    {
        if let (Ok(a), Ok(b)) = (fs::canonicalize(source_dir), fs::canonicalize(&existing_path)) {
            if a == b {
                return Ok(CopyOutcome::SkippedIdentical {
                    target_agent_id: target_agent.id.clone(),
                });
            }
        }

        let (target_hash, _, _) =
            compute_skill_dir_stats(&existing_path).unwrap_or_else(|_| (String::new(), 0, 0));
        if !source_hash.is_empty() && source_hash == target_hash {
            return Ok(CopyOutcome::SkippedIdentical {
                target_agent_id: target_agent.id.clone(),
            });
        }

        match resolution {
            None => {
                return Ok(CopyOutcome::Conflict {
                    target_agent_id: target_agent.id.clone(),
                    target_agent_name: target_agent.name.clone(),
                    target_path: existing_path,
                    source_hash,
                    target_hash,
                    existing_enabled,
                });
            }
            Some(ConflictResolution::Skip) => {
                return Ok(CopyOutcome::Skipped {
                    target_agent_id: target_agent.id.clone(),
                });
            }
            Some(ConflictResolution::OverwriteWithBackup) => {
                BackupManager::backup_directory(
                    app_paths,
                    max_backups,
                    &target_agent.id,
                    format!("覆盖 Skill '{}' 前自动备份", clean_name),
                    &existing_path,
                )?;
                safe_delete_path(&existing_path, true)?;
                copy_dir_recursive(source_dir, &existing_path)?;
                return Ok(CopyOutcome::Installed {
                    target_agent_id: target_agent.id.clone(),
                    target_path: existing_path,
                });
            }
            Some(ConflictResolution::Rename) => {
                fs::create_dir_all(primary_dir).map_err(|e| CoreError::io(primary_dir, e))?;
                let new_name = allocate_unique_dir_name(primary_dir, &clean_name);
                let dst = primary_dir.join(&new_name);
                copy_dir_recursive(source_dir, &dst)?;
                return Ok(CopyOutcome::Renamed {
                    target_agent_id: target_agent.id.clone(),
                    new_dir_name: new_name,
                    target_path: dst,
                });
            }
        }
    }

    fs::create_dir_all(primary_dir).map_err(|e| CoreError::io(primary_dir, e))?;
    let dst = primary_dir.join(&clean_name);
    copy_dir_recursive(source_dir, &dst)?;
    Ok(CopyOutcome::Installed {
        target_agent_id: target_agent.id.clone(),
        target_path: dst,
    })
}

/// 便捷封装：从已扫描的 SkillEntry 复制到目标 Agent
pub fn copy_skill_to_agent(
    app_paths: &AppPaths,
    max_backups: usize,
    source_skill: &SkillEntry,
    target_agent: &AgentProfile,
    target_scope: &Scope,
    resolution: Option<ConflictResolution>,
) -> Result<CopyOutcome> {
    copy_skill_dir_to_agent(
        app_paths,
        max_backups,
        &source_skill.path,
        &source_skill.dir_name,
        target_agent,
        target_scope,
        resolution,
    )
}

/// 在目标 Agent 下快速创建标准空白 SKILL.md 模板
pub fn create_skill_template(
    target_agent: &AgentProfile,
    dir_name: &str,
    display_name: &str,
    description: &str,
) -> Result<PathBuf> {
    let clean_dir = validate_skill_dir_name(dir_name)?;
    let primary_dir = target_agent.primary_skills_dir.as_ref().ok_or_else(|| {
        CoreError::InvalidInput(format!("目标 Agent '{}' 不支持 Skills 目录", target_agent.name))
    })?;
    let skill_dir = primary_dir.join(&clean_dir);
    if skill_dir.exists() {
        return Err(CoreError::AlreadyExists(format!(
            "目录已存在: {}",
            skill_dir.display()
        )));
    }
    fs::create_dir_all(&skill_dir).map_err(|e| CoreError::io(&skill_dir, e))?;

    let final_name = if display_name.trim().is_empty() {
        clean_dir.as_str()
    } else {
        display_name.trim()
    };
    let final_desc = if description.trim().is_empty() {
        "Describe when the agent should invoke this skill."
    } else {
        description.trim()
    };

    let template = format!(
        "---\nname: {final_name}\ndescription: {final_desc}\n---\n\n# {final_name}\n\n## Instructions\n\nWrite clear step-by-step instructions for the AI agent here.\n"
    );
    atomic_write_bytes(&skill_dir.join("SKILL.md"), template.as_bytes())?;
    Ok(skill_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::{discover_agents, EnvPaths};
    use crate::skills::scan_agent_skills;

    #[test]
    fn toggle_skill_moves_to_external_vault_and_restores_exact_parent() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));

        let cursor_skill = env
            .home
            .join(".cursor")
            .join("skills-cursor")
            .join("my-tool");
        fs::create_dir_all(&cursor_skill).unwrap();
        fs::write(cursor_skill.join("SKILL.md"), "---\nname: My Tool\n---\nHi").unwrap();

        let agents = discover_agents(&env, &Scope::Global, &[]);
        let cursor = agents.iter().find(|a| a.id == "cursor").unwrap();
        let skills = scan_agent_skills(&paths, cursor, &Scope::Global);
        assert_eq!(skills.len(), 1);
        let original_hash = skills[0].content_hash.clone();

        let disabled_path = toggle_skill(&paths, &skills[0], false).unwrap();
        assert!(!cursor_skill.exists());
        assert!(disabled_path.join("SKILL.md").is_file());

        let skills_after_disable = scan_agent_skills(&paths, cursor, &Scope::Global);
        assert_eq!(skills_after_disable.len(), 1);
        assert!(!skills_after_disable[0].enabled);
        assert_eq!(skills_after_disable[0].content_hash, original_hash);

        let restored = toggle_skill(&paths, &skills_after_disable[0], true).unwrap();
        assert_eq!(restored, cursor_skill);
        assert!(cursor_skill.join("SKILL.md").is_file());
    }

    #[test]
    fn cross_agent_copy_detects_identical_and_resolves_conflicts_with_backup() {
        let temp = tempfile::tempdir().unwrap();
        let env = EnvPaths::for_test(temp.path());
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));

        let claude_skill = env.home.join(".claude").join("skills").join("reviewer");
        fs::create_dir_all(claude_skill.join("scripts")).unwrap();
        fs::write(claude_skill.join("SKILL.md"), "---\nname: Reviewer\n---\nv1").unwrap();
        fs::write(claude_skill.join("scripts").join("check.sh"), "echo ok").unwrap();
        fs::create_dir_all(env.home.join(".codex").join("skills")).unwrap();

        let agents = discover_agents(&env, &Scope::Global, &[]);
        let claude = agents.iter().find(|a| a.id == "claude-code").unwrap();
        let codex = agents.iter().find(|a| a.id == "codex").unwrap();

        let claude_skills = scan_agent_skills(&paths, claude, &Scope::Global);
        let out1 = copy_skill_to_agent(&paths, 10, &claude_skills[0], codex, &Scope::Global, None)
            .unwrap();
        assert!(matches!(out1, CopyOutcome::Installed { .. }));

        let out2 = copy_skill_to_agent(&paths, 10, &claude_skills[0], codex, &Scope::Global, None)
            .unwrap();
        assert!(matches!(out2, CopyOutcome::SkippedIdentical { .. }));

        fs::write(claude_skill.join("SKILL.md"), "---\nname: Reviewer\n---\nv2").unwrap();
        let claude_skills_v2 = scan_agent_skills(&paths, claude, &Scope::Global);
        let out3 =
            copy_skill_to_agent(&paths, 10, &claude_skills_v2[0], codex, &Scope::Global, None)
                .unwrap();
        assert!(matches!(out3, CopyOutcome::Conflict { .. }));

        let out4 = copy_skill_to_agent(
            &paths,
            10,
            &claude_skills_v2[0],
            codex,
            &Scope::Global,
            Some(ConflictResolution::Rename),
        )
        .unwrap();
        assert!(
            matches!(out4, CopyOutcome::Renamed { ref new_dir_name, .. } if new_dir_name == "reviewer-copy")
        );

        let out5 = copy_skill_to_agent(
            &paths,
            10,
            &claude_skills_v2[0],
            codex,
            &Scope::Global,
            Some(ConflictResolution::OverwriteWithBackup),
        )
        .unwrap();
        assert!(matches!(out5, CopyOutcome::Installed { .. }));
        assert!(fs::read_to_string(env.home.join(".codex/skills/reviewer/SKILL.md"))
            .unwrap()
            .contains("v2"));
        assert!(!BackupManager::list_backups(&paths).unwrap().is_empty());
    }
}
