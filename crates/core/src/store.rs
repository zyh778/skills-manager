use crate::error::{CoreError, Result};
use crate::model::{AppSettings, BackupEntry, Scope};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const DATA_DIR_ENV_VAR: &str = "SKILLS_MANAGER_DATA_DIR";

/// 启动引导配置（持久化在 OS 配置目录，仅记录用户自定义的数据目录路径）
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct BootstrapConfig {
    #[serde(default)]
    data_dir: Option<PathBuf>,
}

/// 切换数据目录后的迁移结果
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataDirSwitchOutcome {
    /// 目标路径与当前路径相同
    Unchanged,
    /// 将原数据目录的配置、隔离仓与快照平滑迁移至新目录
    MigratedToNew,
    /// 目标目录已有现存配置，直接切换并加载目标目录数据
    LoadedExisting,
}

/// 展开路径前导的 `~` 为用户主目录
pub fn expand_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    } else if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn bootstrap_config_file() -> Option<PathBuf> {
    dirs::config_dir()
        .or_else(dirs::home_dir)
        .map(|base| base.join("skills-manager").join("bootstrap.json"))
}

fn read_bootstrap_from_file(path: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(path).ok()?;
    let cfg: BootstrapConfig = serde_json::from_str(&raw).ok()?;
    cfg.data_dir.filter(|p| !p.as_os_str().is_empty())
}

fn write_bootstrap_to_file(path: &Path, custom_dir: Option<&Path>) -> Result<()> {
    match custom_dir {
        Some(dir) => {
            let cfg = BootstrapConfig {
                data_dir: Some(dir.to_path_buf()),
            };
            let json = serde_json::to_string_pretty(&cfg)?;
            atomic_write_bytes(path, json.as_bytes())
        }
        None => {
            if path.exists() {
                fs::remove_file(path).map_err(|e| CoreError::io(path, e))?;
            }
            Ok(())
        }
    }
}

/// 读取用户已配置的自定义数据目录（若使用默认路径则返回 None）
pub fn load_custom_data_dir() -> Option<PathBuf> {
    bootstrap_config_file().and_then(|p| read_bootstrap_from_file(&p))
}

/// 持久化自定义数据目录路径（传入 None 表示恢复默认 `~/.skills-manager`）
pub fn save_custom_data_dir(custom_dir: Option<&Path>) -> Result<()> {
    let file = bootstrap_config_file()
        .ok_or_else(|| CoreError::InvalidInput("无法定位系统配置目录以保存数据目录设置".into()))?;
    write_bootstrap_to_file(&file, custom_dir)
}

/// 本工具自身的管理数据目录布局（默认位于 ~/.skills-manager/，支持用户自定义）
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
}

impl AppPaths {
    /// 返回默认数据目录路径（~/.skills-manager）
    pub fn default_root() -> Result<PathBuf> {
        let home = dirs::home_dir()
            .ok_or_else(|| CoreError::InvalidInput("无法解析用户主目录".to_string()))?;
        Ok(home.join(".skills-manager"))
    }

    pub fn default_home() -> Result<Self> {
        Ok(Self::with_root(Self::default_root()?))
    }

    /// 按优先级解析当前生效的数据目录：
    /// 1. 环境变量 `SKILLS_MANAGER_DATA_DIR`
    /// 2. 启动引导文件 `bootstrap.json` 中的用户自定义目录
    /// 3. 默认 `~/.skills-manager`
    pub fn resolve_active() -> Result<Self> {
        if let Ok(env_dir) = std::env::var(DATA_DIR_ENV_VAR) {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                return Ok(Self::with_root(expand_user_path(trimmed)));
            }
        }
        if let Some(custom) = load_custom_data_dir() {
            return Ok(Self::with_root(custom));
        }
        Self::default_home()
    }

    /// 当前数据目录是否不同于默认目录
    pub fn is_custom(&self) -> bool {
        let Ok(default_root) = Self::default_root() else {
            return false;
        };
        let cur = fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        let def = fs::canonicalize(&default_root).unwrap_or(default_root);
        cur != def
    }

    pub fn with_root(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn disabled_skills_root(&self) -> PathBuf {
        self.root.join("vault").join("disabled-skills")
    }

    pub fn disabled_skills_dir(&self, scope: &Scope, agent_id: &str) -> PathBuf {
        self.disabled_skills_root()
            .join(scope.stable_id())
            .join(agent_id)
    }

    pub fn disabled_mcp_dir(&self) -> PathBuf {
        self.root.join("vault").join("disabled-mcp")
    }

    pub fn disabled_mcp_file(&self, scope: &Scope, agent_id: &str) -> PathBuf {
        self.disabled_mcp_dir()
            .join(format!("{}__{}.json", scope.stable_id(), agent_id))
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn backups_manifest_file(&self) -> PathBuf {
        self.backups_dir().join("manifest.json")
    }

    pub fn sources_file(&self) -> PathBuf {
        self.root.join("sources.json")
    }

    pub fn managed_state_file(&self) -> PathBuf {
        self.root.join("managed.json")
    }

    pub fn managed_skills_dir(&self) -> PathBuf {
        self.root.join("skills")
    }

    pub fn managed_mcp_dir(&self) -> PathBuf {
        self.root.join("mcp")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            self.root.clone(),
            self.disabled_skills_root(),
            self.disabled_mcp_dir(),
            self.backups_dir(),
            self.cache_dir(),
        ] {
            fs::create_dir_all(&dir).map_err(|e| CoreError::io(&dir, e))?;
        }
        Ok(())
    }

    pub fn ensure_managed_dirs(&self) -> Result<()> {
        self.ensure_dirs()?;
        for dir in [self.managed_skills_dir(), self.managed_mcp_dir()] {
            fs::create_dir_all(&dir).map_err(|e| CoreError::io(&dir, e))?;
        }
        Ok(())
    }
}

/// 原子写入文本文件（同目录临时文件 + 替换；Windows 下对 Defender/索引器短暂占用自动重试）
pub fn atomic_write_bytes(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| CoreError::io(parent, e))?;
    use std::io::Write;
    temp.write_all(data).map_err(|e| CoreError::io(path, e))?;
    temp.flush().map_err(|e| CoreError::io(path, e))?;

    #[cfg(windows)]
    {
        let mut cur = temp;
        let delays_ms = [10u64, 25, 50, 100, 150];
        for (idx, delay) in delays_ms.iter().enumerate() {
            match cur.persist(path) {
                Ok(_) => return Ok(()),
                Err(pe) => {
                    let transient = pe.error.kind() == std::io::ErrorKind::PermissionDenied
                        || matches!(pe.error.raw_os_error(), Some(5) | Some(32));
                    if !transient || idx + 1 == delays_ms.len() {
                        // 最后一次尝试：直接覆盖写入作为兜底（防止重命名句柄瞬时锁死）
                        if transient && fs::write(path, data).is_ok() {
                            return Ok(());
                        }
                        return Err(CoreError::io(path, pe.error));
                    }
                    cur = pe.file;
                    std::thread::sleep(std::time::Duration::from_millis(*delay));
                }
            }
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        temp.persist(path)
            .map_err(|e| CoreError::io(path, e.error))?;
        Ok(())
    }
}

pub fn load_settings(paths: &AppPaths) -> Result<AppSettings> {
    let file = paths.settings_file();
    if !file.exists() {
        return Ok(AppSettings::default());
    }
    let content = fs::read_to_string(&file).map_err(|e| CoreError::io(&file, e))?;
    let settings: AppSettings = serde_json::from_str(&content)?;
    Ok(settings)
}

pub fn save_settings(paths: &AppPaths, settings: &AppSettings) -> Result<()> {
    paths.ensure_dirs()?;
    let json = serde_json::to_string_pretty(settings)?;
    atomic_write_bytes(&paths.settings_file(), json.as_bytes())
}

/// 本地数据目录与缓存占用统计
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorageStats {
    pub cache_files: usize,
    pub cache_bytes: u64,
    pub backup_files: usize,
    pub backup_bytes: u64,
}

fn dir_usage(dir: &Path) -> (usize, u64) {
    if !dir.is_dir() {
        return (0, 0);
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if entry.file_type().is_file() {
            files += 1;
            bytes = bytes.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
        }
    }
    (files, bytes)
}

/// 统计缓存目录与快照备份目录的磁盘占用
pub fn compute_storage_stats(paths: &AppPaths) -> StorageStats {
    let (cache_files, cache_bytes) = dir_usage(&paths.cache_dir());
    let (backup_files, backup_bytes) = dir_usage(&paths.backups_dir());
    StorageStats {
        cache_files,
        cache_bytes,
        backup_files,
        backup_bytes,
    }
}

/// 清空商店与预览磁盘缓存（不影响配置、来源追踪或备份快照）
pub fn clear_store_cache(paths: &AppPaths) -> Result<usize> {
    let dir = paths.cache_dir();
    if !dir.is_dir() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(&dir).map_err(|e| CoreError::io(&dir, e))? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path.is_file() {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        } else if path.is_dir() && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

fn copy_tree_verbatim(src: &Path, dst: &Path) -> Result<()> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| CoreError::io(dst, e))?;
    for entry in WalkDir::new(src).follow_links(false).into_iter().flatten() {
        let rel = match entry.path().strip_prefix(src) {
            Ok(r) if !r.as_os_str().is_empty() => r,
            _ => continue,
        };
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

/// 将数据目录安全切换至 `target_root`（无损复制迁移配置、来源记录、禁用隔离仓与滚动快照）
/// 若目标目录已存在 `settings.json`，则直接加载目标目录而不覆盖已有配置。
pub fn migrate_data_dir(old_paths: &AppPaths, target_root: &Path) -> Result<DataDirSwitchOutcome> {
    if target_root.as_os_str().is_empty() {
        return Err(CoreError::InvalidInput("数据目录路径不能为空".to_string()));
    }
    fs::create_dir_all(target_root).map_err(|e| CoreError::io(target_root, e))?;

    let old_canon = fs::canonicalize(&old_paths.root).unwrap_or_else(|_| old_paths.root.clone());
    let new_canon = fs::canonicalize(target_root).unwrap_or_else(|_| target_root.to_path_buf());
    if old_canon == new_canon {
        return Ok(DataDirSwitchOutcome::Unchanged);
    }
    if new_canon.starts_with(&old_canon) {
        return Err(CoreError::InvalidInput(
            "不能将数据目录设置为当前数据目录的子目录".to_string(),
        ));
    }

    let new_paths = AppPaths::with_root(target_root.to_path_buf());
    new_paths.ensure_dirs()?;

    if new_paths.settings_file().is_file() {
        return Ok(DataDirSwitchOutcome::LoadedExisting);
    }

    // 复制关键持久化文件与目录（保留旧目录原样，确保零数据丢失风险）
    for (src, dst) in [
        (old_paths.settings_file(), new_paths.settings_file()),
        (old_paths.sources_file(), new_paths.sources_file()),
        (
            old_paths.managed_state_file(),
            new_paths.managed_state_file(),
        ),
    ] {
        if src.is_file() {
            let bytes = fs::read(&src).map_err(|e| CoreError::io(&src, e))?;
            atomic_write_bytes(&dst, &bytes)?;
        }
    }

    let old_managed_skills = old_paths.managed_skills_dir();
    if old_managed_skills.is_dir() {
        copy_tree_verbatim(&old_managed_skills, &new_paths.managed_skills_dir())?;
    }
    let old_managed_mcp = old_paths.managed_mcp_dir();
    if old_managed_mcp.is_dir() {
        copy_tree_verbatim(&old_managed_mcp, &new_paths.managed_mcp_dir())?;
    }

    let old_vault = old_paths.root.join("vault");
    if old_vault.is_dir() {
        copy_tree_verbatim(&old_vault, &new_paths.root.join("vault"))?;
    }

    let old_backups = old_paths.backups_dir();
    if old_backups.is_dir() {
        copy_tree_verbatim(&old_backups, &new_paths.backups_dir())?;
        // 重写迁移后的 backups/manifest.json 中的 backup_path 前缀，确保快照独立可用
        let new_manifest = new_paths.backups_manifest_file();
        if new_manifest.is_file() {
            if let Ok(raw) = fs::read_to_string(&new_manifest) {
                if let Ok(mut entries) = serde_json::from_str::<Vec<BackupEntry>>(&raw) {
                    let old_backups_canon =
                        fs::canonicalize(&old_backups).unwrap_or_else(|_| old_backups.clone());
                    for entry in &mut entries {
                        let rel = entry
                            .backup_path
                            .strip_prefix(&old_backups)
                            .or_else(|_| entry.backup_path.strip_prefix(&old_backups_canon))
                            .ok()
                            .map(|p| p.to_path_buf());
                        if let Some(r) = rel {
                            entry.backup_path = new_paths.backups_dir().join(r);
                        }
                    }
                    if let Ok(updated) = serde_json::to_string_pretty(&entries) {
                        let _ = atomic_write_bytes(&new_manifest, updated.as_bytes());
                    }
                }
            }
        }
    }

    Ok(DataDirSwitchOutcome::MigratedToNew)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_atomic_write() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));
        let mut settings = AppSettings::default();
        settings.pinned_projects.push(PathBuf::from("/tmp/demo-repo"));
        settings.show_uninstalled_agents = true;
        save_settings(&paths, &settings).unwrap();

        let loaded = load_settings(&paths).unwrap();
        assert_eq!(loaded, settings);
    }

    #[test]
    fn computes_and_clears_store_cache() {
        let temp = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_root(temp.path().join(".skills-manager"));
        paths.ensure_dirs().unwrap();
        fs::write(paths.cache_dir().join("a.json"), b"hello world").unwrap();
        fs::write(paths.cache_dir().join("b.json"), b"12345").unwrap();

        let st = compute_storage_stats(&paths);
        assert_eq!(st.cache_files, 2);
        assert_eq!(st.cache_bytes, 16);

        let cleared = clear_store_cache(&paths).unwrap();
        assert_eq!(cleared, 2);
        let st2 = compute_storage_stats(&paths);
        assert_eq!(st2.cache_files, 0);
        assert_eq!(st2.cache_bytes, 0);
    }

    #[test]
    fn bootstrap_and_migrate_data_dir_preserves_settings_and_rewrites_backup_paths() {
        let temp = tempfile::tempdir().unwrap();
        let boot_file = temp.path().join("bootstrap.json");
        let old_root = temp.path().join("old-data");
        let new_root = temp.path().join("new-data");

        let old_paths = AppPaths::with_root(old_root.clone());
        let settings = AppSettings {
            auto_backup: false,
            ..Default::default()
        };
        save_settings(&old_paths, &settings).unwrap();

        // 模拟一条快照并验证迁移后 backup_path 重写至新目录
        let dummy_cfg = temp.path().join("mcp.json");
        fs::write(&dummy_cfg, r#"{"mcpServers":{}}"#).unwrap();
        let entry = crate::safety::BackupManager::backup_file(
            &old_paths,
            10,
            "claude-code",
            "test",
            &dummy_cfg,
        )
        .unwrap()
        .unwrap();
        assert!(entry.backup_path.starts_with(old_paths.backups_dir()));

        let outcome = migrate_data_dir(&old_paths, &new_root).unwrap();
        assert_eq!(outcome, DataDirSwitchOutcome::MigratedToNew);

        let new_paths = AppPaths::with_root(new_root.clone());
        let loaded = load_settings(&new_paths).unwrap();
        assert!(!loaded.auto_backup);
        let migrated_backups = crate::safety::BackupManager::list_backups(&new_paths).unwrap();
        assert_eq!(migrated_backups.len(), 1);
        assert!(migrated_backups[0]
            .backup_path
            .starts_with(new_paths.backups_dir()));
        assert!(migrated_backups[0].backup_path.is_file());

        // 再次切换到已有数据的目录应返回 LoadedExisting
        let outcome2 = migrate_data_dir(&old_paths, &new_root).unwrap();
        assert_eq!(outcome2, DataDirSwitchOutcome::LoadedExisting);

        // 禁止迁移到自身的子目录
        let nested_err = migrate_data_dir(&old_paths, &old_root.join("child"));
        assert!(nested_err.is_err());

        // bootstrap 文件读写与重置
        write_bootstrap_to_file(&boot_file, Some(&new_root)).unwrap();
        assert_eq!(read_bootstrap_from_file(&boot_file), Some(new_root));
        write_bootstrap_to_file(&boot_file, None).unwrap();
        assert_eq!(read_bootstrap_from_file(&boot_file), None);
    }
}
