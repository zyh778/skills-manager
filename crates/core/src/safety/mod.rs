use crate::error::{CoreError, Result};
use crate::model::{BackupEntry, BackupKind};
use crate::store::{atomic_write_bytes, AppPaths};
use chrono::Utc;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use walkdir::WalkDir;

/// 判断路径是否为符号链接（不跟随链接）
pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// 安全移除符号链接本身，绝不删除真实目标目录
pub fn remove_symlink_only(path: &Path) -> Result<()> {
    // Windows 目录符号链接/Junction 需要 remove_dir，文件符号链接需要 remove_file
    if let Err(file_err) = fs::remove_file(path) {
        fs::remove_dir(path).map_err(|_| CoreError::io(path, file_err))?;
    }
    Ok(())
}

/// 删除文件或目录：符号链接仅移除链接本身；实体默认移入系统回收站，可选彻底删除
pub fn safe_delete_path(path: &Path, permanent: bool) -> Result<()> {
    if !path.exists() && !is_symlink(path) {
        return Ok(());
    }
    if is_symlink(path) {
        return remove_symlink_only(path);
    }
    if !permanent {
        trash::delete(path).map_err(|e| CoreError::Trash(e.to_string()))?;
        return Ok(());
    }
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| CoreError::io(path, e))?;
    } else {
        fs::remove_file(path).map_err(|e| CoreError::io(path, e))?;
    }
    Ok(())
}

fn should_skip_copy(name: &str) -> bool {
    matches!(name, ".git" | ".DS_Store" | "Thumbs.db")
}

/// 递归复制目录（排除 .git / 系统垃圾文件，跟随软链导出独立副本）
pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    if !src.is_dir() {
        return Err(CoreError::InvalidInput(format!(
            "源路径不是有效目录: {}",
            src.display()
        )));
    }
    fs::create_dir_all(dst).map_err(|e| CoreError::io(dst, e))?;

    for entry in WalkDir::new(src)
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            !should_skip_copy(&name)
        })
    {
        let entry = entry.map_err(|e| {
            CoreError::InvalidInput(format!("遍历目录失败 ({}): {e}", src.display()))
        })?;
        let rel = entry
            .path()
            .strip_prefix(src)
            .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target).map_err(|e| CoreError::io(&target, e))?;
        } else if entry.file_type().is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
            }
            fs::copy(entry.path(), &target).map_err(|e| CoreError::io(&target, e))?;
        }
    }
    Ok(())
}

/// 原子移动目录；跨卷/跨文件系统时自动回退为递归复制 + 清理源目录
pub fn move_dir_resilient(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
    }
    if is_symlink(src) {
        // 对符号链接采用复制真实内容再移除链接，防止移动后相对链接断裂
        copy_dir_recursive(src, dst)?;
        remove_symlink_only(src)?;
        return Ok(());
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            copy_dir_recursive(src, dst)?;
            fs::remove_dir_all(src).map_err(|e| CoreError::io(src, e))?;
            Ok(())
        }
    }
}

/// 滚动快照备份管理器
pub struct BackupManager;

impl BackupManager {
    pub fn list_backups(app_paths: &AppPaths) -> Result<Vec<BackupEntry>> {
        let manifest = app_paths.backups_manifest_file();
        if !manifest.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&manifest).map_err(|e| CoreError::io(&manifest, e))?;
        let mut entries: Vec<BackupEntry> = serde_json::from_str(&raw)?;
        entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(entries)
    }

    fn save_manifest(app_paths: &AppPaths, entries: &[BackupEntry]) -> Result<()> {
        app_paths.ensure_dirs()?;
        let json = serde_json::to_string_pretty(entries)?;
        atomic_write_bytes(&app_paths.backups_manifest_file(), json.as_bytes())
    }

    fn prune_old(app_paths: &AppPaths, entries: &mut Vec<BackupEntry>, max_backups: usize) {
        let limit = max_backups.max(1);
        entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        while entries.len() > limit {
            if let Some(removed) = entries.pop() {
                if removed.backup_path.is_dir() {
                    let _ = fs::remove_dir_all(&removed.backup_path);
                } else if removed.backup_path.exists() {
                    let _ = fs::remove_file(&removed.backup_path);
                }
            }
        }
        let _ = Self::save_manifest(app_paths, entries);
    }

    fn new_backup_id(prefix: &str) -> String {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let now = Utc::now();
        format!(
            "{}-{}-{:03}-{:04x}",
            prefix,
            now.format("%Y%m%d-%H%M%S"),
            now.timestamp_subsec_millis(),
            seq & 0xffff
        )
    }

    /// 备份单个配置文件（如 MCP JSON/TOML）
    pub fn backup_file(
        app_paths: &AppPaths,
        max_backups: usize,
        agent_id: &str,
        description: impl Into<String>,
        original_path: &Path,
    ) -> Result<Option<BackupEntry>> {
        if !original_path.is_file() {
            return Ok(None);
        }
        app_paths.ensure_dirs()?;
        let id = Self::new_backup_id("mcp");
        let file_name = original_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "config.bak".to_string());
        let backup_path = app_paths.backups_dir().join(format!("{id}__{file_name}"));
        fs::copy(original_path, &backup_path).map_err(|e| CoreError::io(&backup_path, e))?;

        let entry = BackupEntry {
            id,
            created_at: Utc::now(),
            kind: BackupKind::McpConfig,
            agent_id: agent_id.to_string(),
            description: description.into(),
            original_path: original_path.to_path_buf(),
            backup_path,
        };
        let mut entries = Self::list_backups(app_paths).unwrap_or_default();
        entries.push(entry.clone());
        Self::prune_old(app_paths, &mut entries, max_backups);
        Ok(Some(entry))
    }

    /// 备份整个 Skill 目录（用于覆盖同名 Skill 前的安全留底）
    pub fn backup_directory(
        app_paths: &AppPaths,
        max_backups: usize,
        agent_id: &str,
        description: impl Into<String>,
        original_dir: &Path,
    ) -> Result<Option<BackupEntry>> {
        if !original_dir.is_dir() {
            return Ok(None);
        }
        app_paths.ensure_dirs()?;
        let id = Self::new_backup_id("skill");
        let dir_name = original_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "skill".to_string());
        let backup_path = app_paths.backups_dir().join(format!("{id}__{dir_name}"));
        copy_dir_recursive(original_dir, &backup_path)?;

        let entry = BackupEntry {
            id,
            created_at: Utc::now(),
            kind: BackupKind::SkillDirectory,
            agent_id: agent_id.to_string(),
            description: description.into(),
            original_path: original_dir.to_path_buf(),
            backup_path,
        };
        let mut entries = Self::list_backups(app_paths).unwrap_or_default();
        entries.push(entry.clone());
        Self::prune_old(app_paths, &mut entries, max_backups);
        Ok(Some(entry))
    }

    /// 从指定备份快照回滚恢复
    pub fn restore_backup(
        app_paths: &AppPaths,
        max_backups: usize,
        backup_id: &str,
    ) -> Result<BackupEntry> {
        let entries = Self::list_backups(app_paths)?;
        let target = entries
            .into_iter()
            .find(|e| e.id == backup_id)
            .ok_or_else(|| CoreError::InvalidInput(format!("未找到备份快照: {backup_id}")))?;

        if !target.backup_path.exists() {
            return Err(CoreError::InvalidInput(format!(
                "快照文件已不存在: {}",
                target.backup_path.display()
            )));
        }

        match target.kind {
            BackupKind::McpConfig => {
                if target.original_path.is_file() {
                    let _ = Self::backup_file(
                        app_paths,
                        max_backups,
                        &target.agent_id,
                        format!("回滚前自动保护 ({})", target.id),
                        &target.original_path,
                    );
                }
                let bytes = fs::read(&target.backup_path)
                    .map_err(|e| CoreError::io(&target.backup_path, e))?;
                atomic_write_bytes(&target.original_path, &bytes)?;
            }
            BackupKind::SkillDirectory => {
                if target.original_path.exists() {
                    let _ = Self::backup_directory(
                        app_paths,
                        max_backups,
                        &target.agent_id,
                        format!("回滚前自动保护 ({})", target.id),
                        &target.original_path,
                    );
                    safe_delete_path(&target.original_path, true)?;
                }
                copy_dir_recursive(&target.backup_path, &target.original_path)?;
            }
        }
        Ok(target)
    }

    /// 删除单条快照记录及其备份内容
    pub fn delete_backup(app_paths: &AppPaths, backup_id: &str) -> Result<()> {
        let mut entries = Self::list_backups(app_paths)?;
        if let Some(pos) = entries.iter().position(|e| e.id == backup_id) {
            let removed = entries.remove(pos);
            if removed.backup_path.is_dir() {
                let _ = fs::remove_dir_all(&removed.backup_path);
            } else if removed.backup_path.exists() {
                let _ = fs::remove_file(&removed.backup_path);
            }
            Self::save_manifest(app_paths, &entries)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_and_restore_file_and_directory_with_pruning() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));

        let cfg = temp.path().join("mcp.json");
        fs::write(&cfg, r#"{"mcpServers":{"v1":{}}}"#).unwrap();
        let b1 = BackupManager::backup_file(&paths, 3, "claude-code", "first", &cfg)
            .unwrap()
            .unwrap();
        fs::write(&cfg, r#"{"mcpServers":{"v2":{}}}"#).unwrap();

        BackupManager::restore_backup(&paths, 3, &b1.id).unwrap();
        assert_eq!(fs::read_to_string(&cfg).unwrap(), r#"{"mcpServers":{"v1":{}}}"#);

        // 验证 Skill 目录备份与回滚
        let skill_dir = temp.path().join("demo-skill");
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(skill_dir.join("SKILL.md"), "version 1").unwrap();
        let b2 = BackupManager::backup_directory(&paths, 3, "codex", "skill v1", &skill_dir)
            .unwrap()
            .unwrap();
        fs::write(skill_dir.join("SKILL.md"), "version 2").unwrap();

        BackupManager::restore_backup(&paths, 3, &b2.id).unwrap();
        assert_eq!(fs::read_to_string(skill_dir.join("SKILL.md")).unwrap(), "version 1");

        // 验证滚动清理上限
        let list = BackupManager::list_backups(&paths).unwrap();
        assert!(list.len() <= 3);
    }
}
