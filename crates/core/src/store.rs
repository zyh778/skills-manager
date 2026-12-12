use crate::error::{CoreError, Result};
use crate::model::{AppSettings, Scope};
use std::fs;
use std::path::{Path, PathBuf};

/// 本工具自身的管理数据目录布局（默认位于 ~/.skills-manager/）
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
}

impl AppPaths {
    pub fn default_home() -> Result<Self> {
        let home = dirs::home_dir()
            .ok_or_else(|| CoreError::InvalidInput("无法解析用户主目录".to_string()))?;
        Ok(Self::with_root(home.join(".skills-manager")))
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

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            self.root.clone(),
            self.disabled_skills_root(),
            self.disabled_mcp_dir(),
            self.backups_dir(),
        ] {
            fs::create_dir_all(&dir).map_err(|e| CoreError::io(&dir, e))?;
        }
        Ok(())
    }
}

/// 原子写入文本文件（同目录临时文件 + 替换）
pub fn atomic_write_bytes(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| CoreError::io(parent, e))?;
    use std::io::Write;
    temp.write_all(data).map_err(|e| CoreError::io(path, e))?;
    temp.flush().map_err(|e| CoreError::io(path, e))?;
    temp.persist(path)
        .map_err(|e| CoreError::io(path, e.error))?;
    Ok(())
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
}
