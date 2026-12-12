use crate::error::{CoreError, Result};
use crate::skills::scanner::{compute_skill_dir_stats, parse_skill_markdown};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tokio::process::Command;
use walkdir::WalkDir;

/// 外部来源（本地目录 / ZIP / Git 仓库）扫描出的待安装 Skill 候选项
#[derive(Debug, Clone)]
pub struct SkillCandidate {
    pub dir_name: String,
    pub display_name: String,
    pub description: String,
    pub source_dir: PathBuf,
    pub file_count: usize,
}

/// 暂存的外部来源（携带临时目录句柄，Drop 时自动清理临时解压/克隆目录）
#[derive(Debug)]
pub struct StagedSkillBundle {
    pub source_label: String,
    pub candidates: Vec<SkillCandidate>,
    pub _temp_dir: Option<TempDir>,
}

/// 解析后的 Git / GitHub URL 规格
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedGitSpec {
    pub clone_url: String,
    pub github_owner_repo: Option<(String, String)>,
    pub branch: Option<String>,
    pub subpath: Option<String>,
}

/// 解析 owner/repo、GitHub tree 链接或通用 Git URL
pub fn parse_git_spec(raw: &str) -> Result<ParsedGitSpec> {
    let input = raw.trim().trim_end_matches('/');
    if input.is_empty() {
        return Err(CoreError::InvalidInput("Git 地址不能为空".to_string()));
    }

    // 1. 简写形式：owner/repo 或 owner/repo/subpath
    if !input.contains("://") && !input.starts_with("git@") {
        let parts: Vec<&str> = input.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() >= 2 {
            let owner = parts[0].to_string();
            let repo = parts[1].trim_end_matches(".git").to_string();
            let subpath = if parts.len() > 2 {
                Some(parts[2..].join("/"))
            } else {
                None
            };
            return Ok(ParsedGitSpec {
                clone_url: format!("https://github.com/{owner}/{repo}.git"),
                github_owner_repo: Some((owner, repo)),
                branch: None,
                subpath,
            });
        }
        return Err(CoreError::InvalidInput(format!(
            "无法识别的仓库格式: '{input}'（支持 https://... 或 owner/repo）"
        )));
    }

    // 2. GitHub 网页链接（支持 /tree/<branch>/<subpath>）
    if let Some(rest) = input
        .strip_prefix("https://github.com/")
        .or_else(|| input.strip_prefix("http://github.com/"))
    {
        let parts: Vec<&str> = rest.split('/').filter(|s| !s.is_empty()).collect();
        if parts.len() >= 2 {
            let owner = parts[0].to_string();
            let repo = parts[1].trim_end_matches(".git").to_string();
            let (branch, subpath) = if parts.len() >= 4 && parts[2] == "tree" {
                let br = parts[3].to_string();
                let sub = if parts.len() > 4 {
                    Some(parts[4..].join("/"))
                } else {
                    None
                };
                (Some(br), sub)
            } else {
                (None, None)
            };
            return Ok(ParsedGitSpec {
                clone_url: format!("https://github.com/{owner}/{repo}.git"),
                github_owner_repo: Some((owner, repo)),
                branch,
                subpath,
            });
        }
    }

    // 3. 通用 Git URL（GitLab / Gitee / 自建 Git / SSH）
    Ok(ParsedGitSpec {
        clone_url: input.to_string(),
        github_owner_repo: None,
        branch: None,
        subpath: None,
    })
}

/// 在任意目录树中发现所有包含 SKILL.md 的候选目录
pub fn discover_skill_candidates_in_dir(root: &Path) -> Result<Vec<SkillCandidate>> {
    if !root.is_dir() {
        return Err(CoreError::InvalidInput(format!(
            "扫描路径不存在或不是目录: {}",
            root.display()
        )));
    }
    let mut candidates = Vec::new();
    for entry in WalkDir::new(root)
        .max_depth(6)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | "node_modules" | "target" | "__pycache__"
            )
        })
    {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_file() || entry.file_name() != "SKILL.md" {
            continue;
        }
        let Some(skill_dir) = entry.path().parent() else {
            continue;
        };
        let dir_name = skill_dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "skill".to_string());
        let md = fs::read_to_string(entry.path()).unwrap_or_default();
        let (display_name, description) = parse_skill_markdown(&md, &dir_name);
        let (_, file_count, _) =
            compute_skill_dir_stats(skill_dir).unwrap_or_else(|_| (String::new(), 1, 0));
        candidates.push(SkillCandidate {
            dir_name,
            display_name,
            description,
            source_dir: skill_dir.to_path_buf(),
            file_count,
        });
    }
    candidates.sort_by(|a, b| {
        a.dir_name
            .to_ascii_lowercase()
            .cmp(&b.dir_name.to_ascii_lowercase())
    });
    Ok(candidates)
}

/// 安全解压 ZIP / .skill 归档（防护 Zip Slip 路径穿越）
fn extract_zip_safely(zip_path: &Path, dst_dir: &Path) -> Result<()> {
    let file = fs::File::open(zip_path).map_err(|e| CoreError::io(zip_path, e))?;
    let mut archive = zip::ZipArchive::new(file)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dst_dir.join(enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| CoreError::io(&out_path, e))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| CoreError::io(parent, e))?;
            }
            let mut out_file = fs::File::create(&out_path).map_err(|e| CoreError::io(&out_path, e))?;
            io::copy(&mut entry, &mut out_file).map_err(|e| CoreError::io(&out_path, e))?;
        }
    }
    Ok(())
}

/// 扫描本地目录或 .zip / .skill 压缩包，返回可勾选的 Skill 候选列表
pub fn inspect_local_source(path: &Path) -> Result<StagedSkillBundle> {
    if path.is_dir() {
        let candidates = discover_skill_candidates_in_dir(path)?;
        if candidates.is_empty() {
            return Err(CoreError::InvalidInput(format!(
                "所选目录内未找到任何 SKILL.md: {}",
                path.display()
            )));
        }
        return Ok(StagedSkillBundle {
            source_label: path.display().to_string(),
            candidates,
            _temp_dir: None,
        });
    }

    if path.is_file() {
        let temp_dir = TempDir::new()?;
        extract_zip_safely(path, temp_dir.path())?;
        let candidates = discover_skill_candidates_in_dir(temp_dir.path())?;
        if candidates.is_empty() {
            return Err(CoreError::InvalidInput(format!(
                "压缩包内未找到任何 SKILL.md: {}",
                path.display()
            )));
        }
        return Ok(StagedSkillBundle {
            source_label: path.display().to_string(),
            candidates,
            _temp_dir: Some(temp_dir),
        });
    }

    Err(CoreError::InvalidInput(format!(
        "路径不存在: {}",
        path.display()
    )))
}

async fn try_git_clone(spec: &ParsedGitSpec, dest: &Path) -> Result<()> {
    let mut cmd = Command::new("git");
    cmd.arg("clone").arg("--depth").arg("1");
    if let Some(branch) = &spec.branch {
        cmd.arg("--branch").arg(branch);
    }
    cmd.arg(&spec.clone_url).arg(dest);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = tokio::time::timeout(std::time::Duration::from_secs(60), cmd.output())
        .await
        .map_err(|_| CoreError::CommandFailed("git clone 超时 (60s)".to_string()))?
        .map_err(|e| CoreError::CommandFailed(format!("无法启动 git: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(CoreError::CommandFailed(format!(
            "git clone 失败: {}",
            stderr.trim()
        )));
    }
    Ok(())
}

async fn try_github_zip_fallback(
    owner: &str,
    repo: &str,
    branch: Option<&str>,
    dest: &Path,
) -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .user_agent("skills-manager/0.1")
        .build()?;

    let branches: Vec<&str> = match branch {
        Some(b) => vec![b],
        None => vec!["main", "master"],
    };

    let mut last_err = String::new();
    for br in branches {
        let url = format!("https://github.com/{owner}/{repo}/archive/refs/heads/{br}.zip");
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let bytes = resp.bytes().await?;
                let zip_file = dest.join("archive.zip");
                fs::write(&zip_file, &bytes).map_err(|e| CoreError::io(&zip_file, e))?;
                let extract_root = dest.join("extracted");
                fs::create_dir_all(&extract_root).map_err(|e| CoreError::io(&extract_root, e))?;
                extract_zip_safely(&zip_file, &extract_root)?;
                return Ok(());
            }
            Ok(resp) => {
                last_err = format!("HTTP {} ({url})", resp.status());
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }
    Err(CoreError::CommandFailed(format!(
        "GitHub Archive 下载失败: {last_err}"
    )))
}

/// 异步拉取 Git / GitHub 仓库并扫描可安装的 Skills（优先系统 git，失败时回退 GitHub Archive ZIP）
pub async fn fetch_git_source(raw_input: &str) -> Result<StagedSkillBundle> {
    let spec = parse_git_spec(raw_input)?;
    let temp_dir = TempDir::new()?;
    let repo_dir = temp_dir.path().join("repo");

    let scan_base = match try_git_clone(&spec, &repo_dir).await {
        Ok(()) => repo_dir,
        Err(git_err) => {
            if let Some((owner, repo)) = &spec.github_owner_repo {
                let fallback_dir = temp_dir.path().join("zip_fallback");
                fs::create_dir_all(&fallback_dir).map_err(|e| CoreError::io(&fallback_dir, e))?;
                try_github_zip_fallback(owner, repo, spec.branch.as_deref(), &fallback_dir)
                    .await
                    .map_err(|zip_err| {
                        CoreError::CommandFailed(format!("{git_err}；且 Archive 回退失败: {zip_err}"))
                    })?;
                let extracted = fallback_dir.join("extracted");
                let first_sub = fs::read_dir(&extracted)
                    .ok()
                    .and_then(|mut it| it.next())
                    .and_then(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.is_dir());
                first_sub.unwrap_or(extracted)
            } else {
                return Err(git_err);
            }
        }
    };

    let effective_root = match &spec.subpath {
        Some(sub) => scan_base.join(sub),
        None => scan_base,
    };

    let candidates = discover_skill_candidates_in_dir(&effective_root)?;
    if candidates.is_empty() {
        return Err(CoreError::InvalidInput(format!(
            "仓库中未发现任何包含 SKILL.md 的 Skill 目录 ({raw_input})"
        )));
    }

    Ok(StagedSkillBundle {
        source_label: raw_input.trim().to_string(),
        candidates,
        _temp_dir: Some(temp_dir),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn parses_github_shorthand_tree_url_and_generic_git_url() {
        let s1 = parse_git_spec("anthropics/skills").unwrap();
        assert_eq!(s1.clone_url, "https://github.com/anthropics/skills.git");
        assert_eq!(
            s1.github_owner_repo,
            Some(("anthropics".into(), "skills".into()))
        );
        assert_eq!(s1.subpath, None);

        let s2 =
            parse_git_spec("https://github.com/anthropics/skills/tree/main/skills/pdf").unwrap();
        assert_eq!(s2.branch.as_deref(), Some("main"));
        assert_eq!(s2.subpath.as_deref(), Some("skills/pdf"));

        let s3 = parse_git_spec("https://gitlab.com/team/my-skills.git").unwrap();
        assert_eq!(s3.clone_url, "https://gitlab.com/team/my-skills.git");
        assert_eq!(s3.github_owner_repo, None);
    }

    #[test]
    fn inspects_zip_archive_and_discovers_multiple_skills() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("bundle.zip");
        {
            let file = fs::File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("repo-main/skills/foo/SKILL.md", options)
                .unwrap();
            zip.write_all(b"---\nname: Foo Skill\ndescription: Does foo\n---\n")
                .unwrap();
            zip.start_file("repo-main/skills/bar/SKILL.md", options)
                .unwrap();
            zip.write_all(b"# Bar Skill\nDoes bar\n").unwrap();
            zip.finish().unwrap();
        }

        let bundle = inspect_local_source(&zip_path).unwrap();
        assert_eq!(bundle.candidates.len(), 2);
        assert_eq!(bundle.candidates[0].dir_name, "bar");
        assert_eq!(bundle.candidates[1].dir_name, "foo");
    }
}
