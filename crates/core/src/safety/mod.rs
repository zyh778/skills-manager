use crate::error::{CoreError, Result};
use crate::model::{BackupEntry, BackupKind, WorkspaceSnapshot};
use crate::store::{atomic_write_bytes, AppPaths};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// 手动备份包中的单个 MCP 配置文件记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualBackupFileItem {
    pub agent_id: String,
    pub original_path: PathBuf,
    pub archive_path: String,
}

/// 手动备份包中的单个 Skill 目录记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualBackupSkillItem {
    pub agent_id: String,
    pub dir_name: String,
    pub original_path: PathBuf,
    pub archive_path: String,
}

/// 手动备份 ZIP 归档元数据清单（`backup-meta.json`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualBackupManifest {
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub scope_id: String,
    pub note: String,
    #[serde(default)]
    pub mcp_files: Vec<ManualBackupFileItem>,
    #[serde(default)]
    pub skill_dirs: Vec<ManualBackupSkillItem>,
    #[serde(default)]
    pub has_settings: bool,
    #[serde(default)]
    pub has_sources: bool,
}

/// 手动创建或导出备份后的汇总结果
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualBackupSummary {
    pub archive_path: PathBuf,
    pub entry_id: Option<String>,
    pub mcp_count: usize,
    pub skill_count: usize,
    pub bytes: u64,
}

/// 从手动备份包恢复后的汇总结果
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ManualRestoreSummary {
    pub mcp_restored: usize,
    pub skills_restored: usize,
    pub sources_restored: bool,
    pub warnings: Vec<String>,
}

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
        // 仅按上限滚动清理自动快照；用户显式创建的手动备份包不受自动滚动覆盖影响
        let mut auto_kept = 0usize;
        let mut kept = Vec::with_capacity(entries.len());
        for entry in entries.drain(..) {
            if entry.kind == BackupKind::ManualBundle {
                kept.push(entry);
            } else if auto_kept < limit {
                auto_kept += 1;
                kept.push(entry);
            } else if entry.backup_path.is_dir() {
                let _ = fs::remove_dir_all(&entry.backup_path);
            } else if entry.backup_path.exists() {
                let _ = fs::remove_file(&entry.backup_path);
            }
        }
        *entries = kept;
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

    /// 备份单个配置文件（如 MCP JSON/TOML）；`max_backups == 0` 表示已关闭自动快照，直接跳过
    pub fn backup_file(
        app_paths: &AppPaths,
        max_backups: usize,
        agent_id: &str,
        description: impl Into<String>,
        original_path: &Path,
    ) -> Result<Option<BackupEntry>> {
        if max_backups == 0 || !original_path.is_file() {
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

    /// 备份整个 Skill 目录（用于覆盖同名 Skill 前的安全留底）；`max_backups == 0` 表示已关闭自动快照，直接跳过
    pub fn backup_directory(
        app_paths: &AppPaths,
        max_backups: usize,
        agent_id: &str,
        description: impl Into<String>,
        original_dir: &Path,
    ) -> Result<Option<BackupEntry>> {
        if max_backups == 0 || !original_dir.is_dir() {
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
            BackupKind::ManualBundle => {
                let _ = Self::restore_manual_backup_zip(app_paths, max_backups, &target.backup_path)?;
            }
        }
        Ok(target)
    }

    fn sanitize_archive_seg(raw: &str) -> String {
        let cleaned: String = raw
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let trimmed = cleaned.trim_matches('.');
        if trimmed.is_empty() {
            "item".to_string()
        } else {
            trimmed.to_string()
        }
    }

    /// 将当前工作区的全部 MCP 配置文件、非只读 Skill 目录与来源记录打包为标准 ZIP 备份包
    pub fn export_manual_backup_zip(
        app_paths: &AppPaths,
        snapshot: &WorkspaceSnapshot,
        dest_zip: &Path,
        note: impl Into<String>,
    ) -> Result<ManualBackupSummary> {
        if let Some(parent) = dest_zip.parent() {
            fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
        }
        let parent = dest_zip.parent().unwrap_or_else(|| Path::new("."));
        let temp_file =
            tempfile::NamedTempFile::new_in(parent).map_err(|e| CoreError::io(parent, e))?;

        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut zip = ZipWriter::new(temp_file.reopen().map_err(|e| CoreError::io(dest_zip, e))?);

        let mut manifest = ManualBackupManifest {
            version: 1,
            created_at: Utc::now(),
            scope_id: snapshot
                .scope
                .as_ref()
                .map(|s| s.stable_id())
                .unwrap_or_else(|| "global".to_string()),
            note: note.into(),
            mcp_files: Vec::new(),
            skill_dirs: Vec::new(),
            has_settings: false,
            has_sources: false,
        };

        // 1. 打包所有已检测 Agent 的 MCP 配置文件（按规范化路径去重）
        let mut seen_mcp_paths: HashSet<PathBuf> = HashSet::new();
        for agent in &snapshot.agents {
            let Some(cfg_path) = &agent.mcp_config_path else {
                continue;
            };
            if !cfg_path.is_file() {
                continue;
            }
            let canon = fs::canonicalize(cfg_path).unwrap_or_else(|_| cfg_path.clone());
            if !seen_mcp_paths.insert(canon) {
                continue;
            }
            let fname = cfg_path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "mcp.json".to_string());
            let idx = manifest.mcp_files.len();
            let archive_path = format!(
                "mcp/{idx:03}_{}__{}",
                Self::sanitize_archive_seg(&agent.id),
                Self::sanitize_archive_seg(&fname)
            );
            let bytes = fs::read(cfg_path).map_err(|e| CoreError::io(cfg_path, e))?;
            zip.start_file(&archive_path, options)?;
            zip.write_all(&bytes)
                .map_err(|e| CoreError::io(dest_zip, e))?;
            manifest.mcp_files.push(ManualBackupFileItem {
                agent_id: agent.id.clone(),
                original_path: cfg_path.clone(),
                archive_path,
            });
        }

        // 2. 打包所有非只读 Skill 目录（按原始路径去重，跳过 .git / node_modules 等重型缓存目录）
        let mut seen_skill_paths: HashSet<PathBuf> = HashSet::new();
        for skill in &snapshot.skills {
            if skill.origin.is_read_only() || !skill.path.is_dir() {
                continue;
            }
            if !seen_skill_paths.insert(skill.path.clone()) {
                continue;
            }
            let idx = manifest.skill_dirs.len();
            let archive_prefix = format!(
                "skills/{idx:04}_{}__{}",
                Self::sanitize_archive_seg(&skill.agent_id),
                Self::sanitize_archive_seg(&skill.dir_name)
            );
            let mut wrote_any = false;
            for entry in WalkDir::new(&skill.path)
                .follow_links(true)
                .into_iter()
                .filter_entry(|e| {
                    if e.depth() == 0 {
                        return true;
                    }
                    let name = e.file_name().to_string_lossy();
                    !should_skip_copy(&name)
                        && !matches!(
                            name.as_ref(),
                            "node_modules" | "target" | "__pycache__" | ".venv" | "venv"
                        )
                })
                .flatten()
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let Ok(rel) = entry.path().strip_prefix(&skill.path) else {
                    continue;
                };
                if rel.as_os_str().is_empty() {
                    continue;
                }
                let rel_posix = rel.to_string_lossy().replace('\\', "/");
                let entry_name = format!("{archive_prefix}/{rel_posix}");
                if let Ok(bytes) = fs::read(entry.path()) {
                    zip.start_file(&entry_name, options)?;
                    zip.write_all(&bytes)
                        .map_err(|e| CoreError::io(dest_zip, e))?;
                    wrote_any = true;
                }
            }
            if wrote_any {
                manifest.skill_dirs.push(ManualBackupSkillItem {
                    agent_id: skill.agent_id.clone(),
                    dir_name: skill.dir_name.clone(),
                    original_path: skill.path.clone(),
                    archive_path: archive_prefix,
                });
            }
        }

        // 3. 附带 settings.json 与 sources.json
        if app_paths.settings_file().is_file() {
            if let Ok(bytes) = fs::read(app_paths.settings_file()) {
                zip.start_file("app/settings.json", options)?;
                zip.write_all(&bytes)
                    .map_err(|e| CoreError::io(dest_zip, e))?;
                manifest.has_settings = true;
            }
        }
        if app_paths.sources_file().is_file() {
            if let Ok(bytes) = fs::read(app_paths.sources_file()) {
                zip.start_file("app/sources.json", options)?;
                zip.write_all(&bytes)
                    .map_err(|e| CoreError::io(dest_zip, e))?;
                manifest.has_sources = true;
            }
        }

        let meta_json = serde_json::to_vec_pretty(&manifest)?;
        zip.start_file("backup-meta.json", options)?;
        zip.write_all(&meta_json)
            .map_err(|e| CoreError::io(dest_zip, e))?;
        zip.finish()?;

        temp_file
            .persist(dest_zip)
            .map_err(|e| CoreError::io(dest_zip, e.error))?;
        let bytes = fs::metadata(dest_zip).map(|m| m.len()).unwrap_or(0);

        Ok(ManualBackupSummary {
            archive_path: dest_zip.to_path_buf(),
            entry_id: None,
            mcp_count: manifest.mcp_files.len(),
            skill_count: manifest.skill_dirs.len(),
            bytes,
        })
    }

    /// 创建本地手动备份快照并写入滚动清单（不受自动快照上限清理）
    pub fn create_manual_backup_snapshot(
        app_paths: &AppPaths,
        snapshot: &WorkspaceSnapshot,
        note: impl Into<String>,
    ) -> Result<ManualBackupSummary> {
        app_paths.ensure_dirs()?;
        let note_str = note.into();
        let id = Self::new_backup_id("manual");
        let zip_path = app_paths
            .backups_dir()
            .join(format!("{id}__workspace-backup.zip"));
        let mut summary =
            Self::export_manual_backup_zip(app_paths, snapshot, &zip_path, note_str.clone())?;

        let entry = BackupEntry {
            id: id.clone(),
            created_at: Utc::now(),
            kind: BackupKind::ManualBundle,
            agent_id: "shared-agents".to_string(),
            description: format!(
                "{}（MCP {} · Skills {}）",
                note_str, summary.mcp_count, summary.skill_count
            ),
            original_path: app_paths.root.clone(),
            backup_path: zip_path,
        };
        let mut entries = Self::list_backups(app_paths).unwrap_or_default();
        entries.push(entry);
        entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Self::save_manifest(app_paths, &entries)?;

        summary.entry_id = Some(id);
        Ok(summary)
    }

    /// 从手动备份 ZIP 归档恢复 MCP 配置文件、Skill 目录与来源追踪记录
    pub fn restore_manual_backup_zip(
        app_paths: &AppPaths,
        max_backups: usize,
        zip_path: &Path,
    ) -> Result<ManualRestoreSummary> {
        if !zip_path.is_file() {
            return Err(CoreError::InvalidInput(format!(
                "备份文件不存在: {}",
                zip_path.display()
            )));
        }
        let file = fs::File::open(zip_path).map_err(|e| CoreError::io(zip_path, e))?;
        let mut archive = ZipArchive::new(file)?;

        let manifest: ManualBackupManifest = {
            let mut meta_entry = archive.by_name("backup-meta.json").map_err(|_| {
                CoreError::InvalidInput("无效的备份包：缺少 backup-meta.json 清单".to_string())
            })?;
            let mut raw = String::new();
            meta_entry
                .read_to_string(&mut raw)
                .map_err(|e| CoreError::io(zip_path, e))?;
            serde_json::from_str(&raw)?
        };

        let mut summary = ManualRestoreSummary::default();

        // 1. 恢复 MCP 配置文件
        for item in &manifest.mcp_files {
            match archive.by_name(&item.archive_path) {
                Ok(mut entry) => {
                    let mut bytes = Vec::new();
                    if let Err(e) = entry.read_to_end(&mut bytes) {
                        summary
                            .warnings
                            .push(format!("读取备份项 '{}' 失败: {e}", item.archive_path));
                        continue;
                    }
                    if max_backups > 0 && item.original_path.is_file() {
                        let _ = Self::backup_file(
                            app_paths,
                            max_backups,
                            &item.agent_id,
                            "手动恢复前自动保护",
                            &item.original_path,
                        );
                    }
                    if let Err(e) = atomic_write_bytes(&item.original_path, &bytes) {
                        summary.warnings.push(format!(
                            "恢复 MCP 配置 {} 失败: {e}",
                            item.original_path.display()
                        ));
                    } else {
                        summary.mcp_restored += 1;
                    }
                }
                Err(_) => {
                    summary
                        .warnings
                        .push(format!("备份包缺少 MCP 文件: {}", item.archive_path));
                }
            }
        }

        // 2. 一次性安全解压全部 skills/ 条目至临时目录，避免 O(N*M) 遍历 ZIP
        if !manifest.skill_dirs.is_empty() {
            let stage_root = tempfile::tempdir()?;
            for i in 0..archive.len() {
                let Ok(mut entry) = archive.by_index(i) else {
                    continue;
                };
                if entry.is_dir() {
                    continue;
                }
                let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
                    continue;
                };
                let posix = enclosed.to_string_lossy().replace('\\', "/");
                if !posix.starts_with("skills/") {
                    continue;
                }
                let out_path = stage_root.path().join(&enclosed);
                if let Some(parent) = out_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Ok(mut out) = fs::File::create(&out_path) {
                    let _ = std::io::copy(&mut entry, &mut out);
                }
            }

            for item in &manifest.skill_dirs {
                let staged_dir = stage_root.path().join(&item.archive_path);
                if !staged_dir.is_dir() {
                    summary
                        .warnings
                        .push(format!("备份包缺少 Skill 目录: {}", item.dir_name));
                    continue;
                }
                if max_backups > 0 && item.original_path.is_dir() {
                    let _ = Self::backup_directory(
                        app_paths,
                        max_backups,
                        &item.agent_id,
                        format!("手动恢复 Skill '{}' 前自动保护", item.dir_name),
                        &item.original_path,
                    );
                }
                if item.original_path.exists() || is_symlink(&item.original_path) {
                    if let Err(e) = safe_delete_path(&item.original_path, true) {
                        summary.warnings.push(format!(
                            "清理旧 Skill '{}' 失败: {e}",
                            item.original_path.display()
                        ));
                        continue;
                    }
                }
                match copy_dir_recursive(&staged_dir, &item.original_path) {
                    Ok(()) => summary.skills_restored += 1,
                    Err(e) => summary.warnings.push(format!(
                        "恢复 Skill '{}' 失败: {e}",
                        item.original_path.display()
                    )),
                }
            }
        }

        // 3. 恢复 sources.json 来源记录（保留当前运行环境的 settings.json 以避免跨机路径冲突）
        if manifest.has_sources {
            if let Ok(mut entry) = archive.by_name("app/sources.json") {
                let mut bytes = Vec::new();
                if entry.read_to_end(&mut bytes).is_ok()
                    && atomic_write_bytes(&app_paths.sources_file(), &bytes).is_ok()
                {
                    summary.sources_restored = true;
                }
            }
        }

        Ok(summary)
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

    /// 清空全部滚动快照记录及其磁盘备份内容
    pub fn clear_all_backups(app_paths: &AppPaths) -> Result<usize> {
        let entries = Self::list_backups(app_paths)?;
        let count = entries.len();
        for item in entries {
            if item.backup_path.is_dir() {
                let _ = fs::remove_dir_all(&item.backup_path);
            } else if item.backup_path.exists() {
                let _ = fs::remove_file(&item.backup_path);
            }
        }
        Self::save_manifest(app_paths, &[])?;
        Ok(count)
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

    #[test]
    fn skips_auto_backup_when_disabled_and_supports_manual_backup_restore() {
        let temp = tempfile::tempdir().unwrap();
        let env = crate::adapters::EnvPaths::for_test(temp.path());
        fs::create_dir_all(&env.home).unwrap();
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));

        // max_backups == 0 时跳过自动快照
        let cfg = env.home.join(".claude.json");
        fs::write(&cfg, r#"{"mcpServers":{"demo":{"command":"npx","args":["-y","demo"]}}}"#).unwrap();
        assert!(BackupManager::backup_file(&paths, 0, "claude-code", "skip", &cfg)
            .unwrap()
            .is_none());

        let skill_dir = env.home.join(".claude").join("skills").join("alpha");
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(skill_dir.join("SKILL.md"), "---\nname: Alpha\n---\nv1").unwrap();
        assert!(
            BackupManager::backup_directory(&paths, 0, "claude-code", "skip", &skill_dir)
                .unwrap()
                .is_none()
        );
        assert!(BackupManager::list_backups(&paths).unwrap().is_empty());

        // 创建手动完整备份
        let engine = crate::CoreEngine::with_paths(env.clone(), paths.clone()).unwrap();
        let settings = crate::model::AppSettings::default();
        let snapshot = engine.scan_workspace(&crate::model::Scope::Global, &settings);
        let manual =
            BackupManager::create_manual_backup_snapshot(&paths, &snapshot, "发版前手动备份")
                .unwrap();
        assert_eq!(manual.mcp_count, 1);
        assert_eq!(manual.skill_count, 1);
        assert!(manual.archive_path.is_file());

        // 破坏原文件后验证一键恢复
        fs::write(&cfg, r#"{"mcpServers":{}}"#).unwrap();
        fs::write(skill_dir.join("SKILL.md"), "corrupted").unwrap();

        let restored = BackupManager::restore_manual_backup_zip(&paths, 0, &manual.archive_path)
            .unwrap();
        assert_eq!(restored.mcp_restored, 1);
        assert_eq!(restored.skills_restored, 1);
        assert!(fs::read_to_string(&cfg).unwrap().contains("\"demo\""));
        assert!(fs::read_to_string(skill_dir.join("SKILL.md"))
            .unwrap()
            .contains("v1"));
    }
}
