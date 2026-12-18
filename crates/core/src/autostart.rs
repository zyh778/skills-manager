use crate::error::{CoreError, Result};
use std::path::Path;

#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::fs;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::path::PathBuf;

#[cfg(windows)]
const APP_AUTOSTART_NAME: &str = "SkillsManager";

/// 同步系统的开机自启动配置（Windows 注册表 Run 项 / Linux XDG autostart / macOS LaunchAgent）
pub fn sync_auto_start(enabled: bool) -> Result<()> {
    let exe = std::env::current_exe()
        .map_err(|e| CoreError::InvalidInput(format!("无法定位当前程序路径: {e}")))?;
    sync_auto_start_for_exe(enabled, &exe)
}

/// 查询当前操作系统中是否已注册开机自启动
pub fn query_auto_start_enabled() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                APP_AUTOSTART_NAME,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| out.status.success())
    }
    #[cfg(target_os = "linux")]
    {
        linux_autostart_desktop_path().is_some_and(|p| p.is_file())
    }
    #[cfg(target_os = "macos")]
    {
        macos_launch_agent_path().is_some_and(|p| p.is_file())
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

pub fn format_windows_run_value(exe_path: &Path) -> String {
    let raw = exe_path.display().to_string();
    let trimmed = raw.trim().trim_matches('"');
    format!("\"{trimmed}\"")
}

pub fn build_linux_desktop_entry(exe_path: &Path) -> String {
    let escaped = exe_path.display().to_string().replace('"', "\\\"");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Skills Manager\n\
         Comment=AI Agent Skills & MCP Unified Manager\n\
         Exec=\"{escaped}\"\n\
         Icon=skills-manager\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

pub fn build_macos_launch_agent_plist(exe_path: &Path) -> String {
    let escaped = exe_path
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>Label</key>\n\
           <string>com.skillsmanager.app</string>\n\
           <key>ProgramArguments</key>\n\
           <array>\n\
             <string>{escaped}</string>\n\
           </array>\n\
           <key>RunAtLoad</key>\n\
           <true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

#[cfg(target_os = "linux")]
fn linux_autostart_desktop_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("autostart").join("skills-manager.desktop"))
}

#[cfg(target_os = "macos")]
fn macos_launch_agent_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| {
        h.join("Library")
            .join("LaunchAgents")
            .join("com.skillsmanager.app.plist")
    })
}

pub fn sync_auto_start_for_exe(enabled: bool, exe_path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let run_key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let value = format_windows_run_value(exe_path);
            let output = std::process::Command::new("reg")
                .args([
                    "add",
                    run_key,
                    "/v",
                    APP_AUTOSTART_NAME,
                    "/t",
                    "REG_SZ",
                    "/d",
                    &value,
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| CoreError::CommandFailed(format!("写入 Windows 开机自启失败: {e}")))?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(CoreError::CommandFailed(format!(
                    "写入 Windows 开机自启失败: {}",
                    stderr.trim()
                )));
            }
        } else {
            let output = std::process::Command::new("reg")
                .args(["delete", run_key, "/v", APP_AUTOSTART_NAME, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| CoreError::CommandFailed(format!("移除 Windows 开机自启失败: {e}")))?;
            // 键值本就不存在时视为成功
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let lowered = stderr.to_ascii_lowercase();
                let missing = lowered.contains("unable to find")
                    || stderr.contains("找不到")
                    || lowered.contains("not found");
                if !missing {
                    return Err(CoreError::CommandFailed(format!(
                        "移除 Windows 开机自启失败: {}",
                        stderr.trim()
                    )));
                }
            }
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        let path = linux_autostart_desktop_path()
            .ok_or_else(|| CoreError::InvalidInput("无法解析 ~/.config/autostart 目录".into()))?;
        if enabled {
            let content = build_linux_desktop_entry(exe_path);
            crate::store::atomic_write_bytes(&path, content.as_bytes())?;
        } else if path.exists() {
            fs::remove_file(&path).map_err(|e| CoreError::io(&path, e))?;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let path = macos_launch_agent_path()
            .ok_or_else(|| CoreError::InvalidInput("无法解析 LaunchAgents 目录".into()))?;
        if enabled {
            let content = build_macos_launch_agent_plist(exe_path);
            crate::store::atomic_write_bytes(&path, content.as_bytes())?;
        } else if path.exists() {
            fs::remove_file(&path).map_err(|e| CoreError::io(&path, e))?;
        }
        Ok(())
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = (enabled, exe_path);
        Err(CoreError::InvalidInput(
            "当前操作系统暂不支持开机自启动配置".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn formats_autostart_payloads_for_all_platforms() {
        let exe = PathBuf::from(r"C:\Program Files\Skills Manager\skills-manager.exe");
        assert_eq!(
            format_windows_run_value(&exe),
            r#""C:\Program Files\Skills Manager\skills-manager.exe""#
        );

        let linux = build_linux_desktop_entry(Path::new("/usr/bin/skills-manager"));
        assert!(linux.contains("Exec=\"/usr/bin/skills-manager\""));
        assert!(linux.contains("X-GNOME-Autostart-enabled=true"));

        let mac = build_macos_launch_agent_plist(Path::new("/Applications/Skills & Manager"));
        assert!(mac.contains("Skills &amp; Manager"));
        assert!(mac.contains("<key>RunAtLoad</key>"));
    }
}
