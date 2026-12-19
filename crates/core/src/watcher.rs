use crate::model::AgentProfile;
use crate::store::AppPaths;
use notify_debouncer_mini::notify::RecursiveMode;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, Debouncer};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;

/// 监听目标集合（区分递归与非递归，并对非递归目录做精确文件名过滤，避免 home 目录噪音触发无效重扫）
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WatchPlan {
    pub recursive_dirs: Vec<PathBuf>,
    pub shallow_dirs: Vec<PathBuf>,
    /// 非递归目录中真正关心的目标路径（如 `~/.claude.json` 或待创建的 `skills` 目录）
    pub shallow_targets: Vec<PathBuf>,
}

fn normalize_watch_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    #[cfg(windows)]
    {
        s.trim_start_matches(r"\\?\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        s.trim_end_matches('/').to_string()
    }
}

impl WatchPlan {
    /// 根据当前作用域发现的 Agent 列表与隔离仓路径构建精简监听计划
    pub fn for_agents(app_paths: &AppPaths, agents: &[AgentProfile]) -> Self {
        let mut recursive = BTreeSet::new();
        let mut shallow = BTreeSet::new();
        let mut shallow_targets = BTreeSet::new();

        for agent in agents {
            if !agent.detected {
                continue;
            }
            for dir in &agent.skills_dirs {
                if dir.is_dir() {
                    recursive.insert(dir.clone());
                } else if let Some(parent) = dir.parent() {
                    if parent.is_dir() {
                        shallow.insert(parent.to_path_buf());
                        shallow_targets.insert(dir.clone());
                    }
                }
            }
            if let Some(mcp_file) = &agent.mcp_config_path {
                // 监听 MCP 配置文件的父目录（非递归），以确保原子 rename 写入可靠触发
                if let Some(parent) = mcp_file.parent() {
                    if parent.is_dir() {
                        shallow.insert(parent.to_path_buf());
                        shallow_targets.insert(mcp_file.clone());
                    }
                }
            }
        }

        let vault = app_paths.root.join("vault");
        if vault.is_dir() {
            recursive.insert(vault);
        }
        for managed_dir in [app_paths.managed_skills_dir(), app_paths.managed_mcp_dir()] {
            if managed_dir.is_dir() {
                recursive.insert(managed_dir);
            }
        }

        // 已经被递归监听的目录无需重复加入非递归集合
        shallow.retain(|p| !recursive.contains(p));

        Self {
            recursive_dirs: recursive.into_iter().collect(),
            shallow_dirs: shallow.into_iter().collect(),
            shallow_targets: shallow_targets.into_iter().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.recursive_dirs.is_empty() && self.shallow_dirs.is_empty()
    }

    fn matches_event_path(
        event_path: &Path,
        recursive_norms: &[String],
        target_norms: &[String],
    ) -> bool {
        let norm = normalize_watch_path(event_path);
        for dir in recursive_norms {
            if norm == *dir
                || (norm.len() > dir.len()
                    && norm.starts_with(dir)
                    && matches!(norm.as_bytes()[dir.len()], b'\\' | b'/'))
            {
                return true;
            }
        }
        if target_norms.is_empty() {
            return true;
        }
        target_norms.iter().any(|t| {
            norm == *t
                || (norm.len() > t.len()
                    && norm.starts_with(t)
                    && matches!(norm.as_bytes()[t.len()], b'\\' | b'/'))
        })
    }
}

/// 后台防抖文件监听句柄（Drop 时自动停止所有 OS 监听）
pub struct WorkspaceWatcher {
    _debouncer: Debouncer<notify_debouncer_mini::notify::RecommendedWatcher>,
}

impl WorkspaceWatcher {
    /// 启动防抖文件监听并返回变更通知通道
    pub fn start(
        plan: &WatchPlan,
        debounce_ms: u64,
    ) -> std::result::Result<(Self, mpsc::UnboundedReceiver<usize>), String> {
        let (tx, rx) = mpsc::unbounded_channel();
        let recursive_norms: Vec<String> = plan
            .recursive_dirs
            .iter()
            .map(|p| normalize_watch_path(p))
            .collect();
        let target_norms: Vec<String> = plan
            .shallow_targets
            .iter()
            .map(|p| normalize_watch_path(p))
            .collect();
        let mut debouncer = new_debouncer(
            Duration::from_millis(debounce_ms.max(150)),
            move |res: DebounceEventResult| {
                if let Ok(events) = res {
                    let relevant = events
                        .iter()
                        .filter(|ev| {
                            WatchPlan::matches_event_path(
                                &ev.path,
                                &recursive_norms,
                                &target_norms,
                            )
                        })
                        .count();
                    if relevant > 0 {
                        let _ = tx.send(relevant);
                    }
                }
            },
        )
        .map_err(|e| format!("初始化文件监听器失败: {e}"))?;

        for dir in &plan.recursive_dirs {
            let _ = debouncer.watcher().watch(dir, RecursiveMode::Recursive);
        }
        for dir in &plan.shallow_dirs {
            let _ = debouncer.watcher().watch(dir, RecursiveMode::NonRecursive);
        }

        Ok((
            Self {
                _debouncer: debouncer,
            },
            rx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[tokio::test]
    async fn debounced_watcher_fires_on_external_file_change() {
        let temp = tempfile::tempdir().unwrap();
        let watch_dir = temp.path().join("skills");
        fs::create_dir_all(&watch_dir).unwrap();

        let plan = WatchPlan {
            recursive_dirs: vec![watch_dir.clone()],
            shallow_dirs: vec![],
            shallow_targets: vec![],
        };

        let (_watcher, mut rx) = WorkspaceWatcher::start(&plan, 150).unwrap();
        // 给 OS 监听器短暂就绪时间后写入外部文件
        tokio::time::sleep(Duration::from_millis(120)).await;
        fs::write(watch_dir.join("test.md"), "external update").unwrap();

        let event = tokio::time::timeout(Duration::from_secs(4), rx.recv()).await;
        assert!(event.is_ok(), "expected debounced file watch notification");
        assert!(event.unwrap().unwrap_or(0) >= 1);
    }
}
