use crate::error::{CoreError, Result};
use crate::model::{BackupEntry, BackupKind, LinkKind, WorkspaceSnapshot};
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

/// 规范化 Windows 路径，剥离 `\\?\` 扩展前缀（避免外部工具或路径比对受影响）
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let raw = path.to_string_lossy();
        if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

/// 判断路径是否为符号链接或 Windows NTFS Directory Junction（不跟随链接）
pub fn is_symlink(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
            && fs::read_link(path).is_ok()
        {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn windows_reparse_tag(path: &Path) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;
    type Handle = *mut std::ffi::c_void;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[repr(C)]
    struct Win32FindDataW {
        file_attributes: u32,
        creation_time: FileTime,
        last_access_time: FileTime,
        last_write_time: FileTime,
        file_size_high: u32,
        file_size_low: u32,
        reserved0: u32,
        reserved1: u32,
        file_name: [u16; 260],
        alternate_file_name: [u16; 14],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstFileW(lp_file_name: *const u16, lp_find_file_data: *mut Win32FindDataW) -> Handle;
        fn FindClose(h_find_file: Handle) -> i32;
    }

    let trimmed = strip_verbatim_prefix(path);
    let raw_str = trimmed.to_string_lossy();
    let no_trailing = raw_str.trim_end_matches(['\\', '/']);
    let wide: Vec<u16> = std::ffi::OsStr::new(no_trailing)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut data: Win32FindDataW = unsafe { std::mem::zeroed() };
    let handle = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return None;
    }
    unsafe {
        FindClose(handle);
    }
    if (data.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        Some(data.reserved0)
    } else {
        None
    }
}

/// 检测路径的链接类型（Symlink 或 Windows NTFS Junction）
pub fn detect_link_kind(path: &Path) -> Option<LinkKind> {
    let meta = fs::symlink_metadata(path).ok()?;
    #[cfg(windows)]
    {
        const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
        const IO_REPARSE_TAG_SYMLINK: u32 = 0xA000_000C;
        if let Some(tag) = windows_reparse_tag(path) {
            return match tag {
                IO_REPARSE_TAG_SYMLINK => Some(LinkKind::Symlink),
                IO_REPARSE_TAG_MOUNT_POINT => Some(LinkKind::Junction),
                _ => None,
            };
        }
        meta.file_type().is_symlink().then_some(LinkKind::Symlink)
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink().then_some(LinkKind::Symlink)
    }
}

/// 读取符号链接或 Junction 指向的规范化目标路径
pub fn read_link_target(path: &Path) -> Option<PathBuf> {
    let raw = fs::read_link(path).ok()?;
    let resolved = if raw.is_absolute() {
        raw
    } else if let Some(parent) = path.parent() {
        parent.join(raw)
    } else {
        raw
    };
    Some(strip_verbatim_prefix(&resolved))
}

/// 在 Windows 上通过 Win32 `DeviceIoControl(FSCTL_SET_REPARSE_POINT)` 创建免管理员权限的 NTFS Directory Junction
#[cfg(windows)]
pub fn create_windows_junction(target_abs: &Path, link_path: &Path) -> std::io::Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null_mut;

    type Handle = *mut std::ffi::c_void;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *mut std::ffi::c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: Handle,
        ) -> Handle;
        fn DeviceIoControl(
            h_device: Handle,
            dw_io_control_code: u32,
            lp_in_buffer: *const std::ffi::c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut std::ffi::c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut std::ffi::c_void,
        ) -> i32;
        fn CloseHandle(h_object: Handle) -> i32;
    }

    let clean_target = strip_verbatim_prefix(target_abs);
    let target_str = clean_target.to_string_lossy();
    if target_str.starts_with(r"\\") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "NTFS Directory Junction 不支持网络 UNC 目标路径，请使用本地 NTFS 路径或开启 Windows 开发者模式",
        ));
    }
    let print_name = target_str.replace('/', "\\");
    let substitute_name = format!(r"\??\{print_name}");

    let sub_u16: Vec<u16> = OsStr::new(&substitute_name).encode_wide().collect();
    let print_u16: Vec<u16> = OsStr::new(&print_name).encode_wide().collect();

    let sub_len = u16::try_from(sub_u16.len().saturating_mul(2))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径过长"))?;
    let print_offset = sub_len
        .checked_add(2)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径过长"))?;
    let print_len = u16::try_from(print_u16.len().saturating_mul(2))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径过长"))?;
    let reparse_data_len = 8u16
        .checked_add(sub_len)
        .and_then(|v| v.checked_add(2))
        .and_then(|v| v.checked_add(print_len))
        .and_then(|v| v.checked_add(2))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "路径过长"))?;

    let mut buf: Vec<u8> = Vec::with_capacity(8 + reparse_data_len as usize);
    buf.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    buf.extend_from_slice(&reparse_data_len.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&sub_len.to_le_bytes());
    buf.extend_from_slice(&print_offset.to_le_bytes());
    buf.extend_from_slice(&print_len.to_le_bytes());
    for unit in &sub_u16 {
        buf.extend_from_slice(&unit.to_le_bytes());
    }
    buf.extend_from_slice(&0u16.to_le_bytes());
    for unit in &print_u16 {
        buf.extend_from_slice(&unit.to_le_bytes());
    }
    buf.extend_from_slice(&0u16.to_le_bytes());

    fs::create_dir(link_path)?;

    let link_wide: Vec<u16> = link_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let handle = unsafe {
        CreateFileW(
            link_wide.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        let err = std::io::Error::last_os_error();
        let _ = fs::remove_dir(link_path);
        return Err(err);
    }

    let mut bytes_returned: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_SET_REPARSE_POINT,
            buf.as_ptr().cast(),
            buf.len() as u32,
            null_mut(),
            0,
            &mut bytes_returned,
            null_mut(),
        )
    };
    unsafe {
        CloseHandle(handle);
    }
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        let _ = fs::remove_dir(link_path);
        return Err(err);
    }
    Ok(())
}

/// 创建目录链接：优先原生 symlink，Windows 无管理员/开发者模式权限时自动回退免权限 NTFS Directory Junction
pub fn create_dir_link(target_dir: &Path, link_path: &Path) -> Result<LinkKind> {
    if !target_dir.is_dir() {
        return Err(CoreError::InvalidInput(format!(
            "软链接目标目录不存在: {}",
            target_dir.display()
        )));
    }
    if let Some(parent) = link_path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
    }
    if link_path.exists() || is_symlink(link_path) {
        return Err(CoreError::AlreadyExists(format!(
            "链接位置已存在同名项: {}",
            link_path.display()
        )));
    }
    let abs_target = strip_verbatim_prefix(
        &fs::canonicalize(target_dir).unwrap_or_else(|_| target_dir.to_path_buf()),
    );

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&abs_target, link_path)
            .map_err(|e| CoreError::io(link_path, e))?;
        Ok(LinkKind::Symlink)
    }

    #[cfg(windows)]
    {
        match std::os::windows::fs::symlink_dir(&abs_target, link_path) {
            Ok(()) => Ok(LinkKind::Symlink),
            Err(sym_err) => {
                create_windows_junction(&abs_target, link_path).map_err(|junc_err| {
                    CoreError::InvalidInput(format!(
                        "创建目录链接失败（symlink: {sym_err}；NTFS Junction 回退: {junc_err}）"
                    ))
                })?;
                Ok(LinkKind::Junction)
            }
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        Err(CoreError::InvalidInput("当前平台不支持创建目录链接".to_string()))
    }
}

/// 安全移除符号链接/Junction 本身，绝不删除真实目标目录
pub fn remove_symlink_only(path: &Path) -> Result<()> {
    if !is_symlink(path) {
        return Err(CoreError::InvalidInput(format!(
            "拒绝执行仅删链操作，目标不是符号链接或 Junction: {}",
            path.display()
        )));
    }
    // Windows 目录符号链接/Junction 需要 remove_dir，文件符号链接需要 remove_file
    #[cfg(windows)]
    {
        if let Err(dir_err) = fs::remove_dir(path) {
            fs::remove_file(path).map_err(|_| CoreError::io(path, dir_err))?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        if let Err(file_err) = fs::remove_file(path) {
            fs::remove_dir(path).map_err(|_| CoreError::io(path, file_err))?;
        }
        Ok(())
    }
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

/// 安全原子替换目录（先复制到同级临时目录，再将旧目录暂移后换入；若换入失败自动回滚旧目录）
pub fn replace_dir_atomically(src_dir: &Path, dst_dir: &Path) -> Result<()> {
    let parent = dst_dir
        .parent()
        .ok_or_else(|| CoreError::InvalidInput("无效的目标目录路径".to_string()))?;
    fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
    let stage = tempfile::Builder::new()
        .prefix(".stage-")
        .tempdir_in(parent)
        .map_err(|e| CoreError::io(parent, e))?;
    let staged_copy = stage.path().join("new");
    copy_dir_recursive(src_dir, &staged_copy)?;

    let backup_old = stage.path().join("old");
    let mut moved_old = false;
    if is_symlink(dst_dir) {
        remove_symlink_only(dst_dir)?;
    } else if dst_dir.exists() {
        if fs::rename(dst_dir, &backup_old).is_ok() {
            moved_old = true;
        } else {
            safe_delete_path(dst_dir, true)?;
        }
    }

    if let Err(rename_err) = fs::rename(&staged_copy, dst_dir) {
        if let Err(copy_err) = copy_dir_recursive(&staged_copy, dst_dir) {
            if moved_old {
                let _ = fs::rename(&backup_old, dst_dir);
            }
            return Err(CoreError::InvalidInput(format!(
                "替换目录 '{}' 失败（rename: {rename_err}; copy: {copy_err}）",
                dst_dir.display()
            )));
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
        entries.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(entries)
    }

    /// 仅返回显式创建的手动备份记录（过滤历史自动快照）
    pub fn list_manual_backups(app_paths: &AppPaths) -> Result<Vec<BackupEntry>> {
        Ok(Self::list_backups(app_paths)?
            .into_iter()
            .filter(|e| e.kind == BackupKind::ManualBundle)
            .collect())
    }

    fn save_manifest(app_paths: &AppPaths, entries: &[BackupEntry]) -> Result<()> {
        app_paths.ensure_dirs()?;
        let json = serde_json::to_string_pretty(entries)?;
        atomic_write_bytes(&app_paths.backups_manifest_file(), json.as_bytes())
    }

    fn prune_old(app_paths: &AppPaths, entries: &mut Vec<BackupEntry>, max_backups: usize) {
        let limit = max_backups.max(1);
        entries.sort_by_key(|a| std::cmp::Reverse(a.created_at));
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
        if app_paths.managed_state_file().is_file() {
            if let Ok(bytes) = fs::read(app_paths.managed_state_file()) {
                zip.start_file("app/managed.json", options)?;
                zip.write_all(&bytes)
                    .map_err(|e| CoreError::io(dest_zip, e))?;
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
        entries.sort_by_key(|a| std::cmp::Reverse(a.created_at));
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

        // 4. 若当前处于托管模式而恢复写入了真实目录副本，关闭托管标志以避免失效软链状态误报
        if !manifest.skill_dirs.is_empty() && crate::managed::is_managed_enabled(app_paths) {
            if let Ok(mut state) = crate::managed::load_managed_state(app_paths) {
                state.enabled = false;
                let _ = crate::managed::save_managed_state(app_paths, &state);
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

    #[test]
    fn dir_link_create_read_and_safe_unlink_preserves_target() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("hub").join("demo-skill");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("SKILL.md"), "# Demo Skill\nSafe content").unwrap();

        let link = temp.path().join("agent").join("demo-skill");
        let kind = create_dir_link(&target, &link).unwrap();
        assert!(is_symlink(&link));
        assert_eq!(detect_link_kind(&link), Some(kind));
        assert!(link.join("SKILL.md").is_file());
        assert!(read_link_target(&link).is_some());

        // 安全移除链接本身，绝不伤及源目录
        safe_delete_path(&link, true).unwrap();
        assert!(!link.exists() && !is_symlink(&link));
        assert!(target.join("SKILL.md").is_file());

        #[cfg(windows)]
        {
            // 显式测试免管理员权限的 NTFS Directory Junction（含中文路径）
            let target_cn = temp.path().join("中心仓").join("技能A");
            fs::create_dir_all(&target_cn).unwrap();
            fs::write(target_cn.join("SKILL.md"), "# 中文技能").unwrap();
            let junc = temp.path().join("代理目录").join("技能A");
            fs::create_dir_all(junc.parent().unwrap()).unwrap();
            create_windows_junction(&target_cn, &junc).unwrap();
            assert!(is_symlink(&junc));
            assert_eq!(detect_link_kind(&junc), Some(LinkKind::Junction));
            assert_eq!(
                fs::read_to_string(junc.join("SKILL.md")).unwrap(),
                "# 中文技能"
            );
            remove_symlink_only(&junc).unwrap();
            assert!(!junc.exists() && !is_symlink(&junc));
            assert!(target_cn.join("SKILL.md").is_file());
        }
    }
}
