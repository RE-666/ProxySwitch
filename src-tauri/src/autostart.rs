#[cfg(target_os = "windows")]
mod platform {
    use std::io::ErrorKind;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APP_VALUE_NAME: &str = "ProxySwitch";

    pub fn is_autostart_enabled() -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY_PATH, KEY_READ) else {
            return false;
        };
        let val: Result<String, _> = key.get_value(APP_VALUE_NAME);
        matches!(val, Ok(s) if !s.trim().is_empty())
    }

    pub fn set_autostart(enabled: bool, start_minimized: bool) -> Result<(), String> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(RUN_KEY_PATH, KEY_READ | KEY_WRITE)
            .map_err(|e| format!("无法打开开机自启动注册表项: {}", e))?;

        if !enabled {
            match key.delete_value(APP_VALUE_NAME) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(format!("关闭开机自启动失败: {}", e)),
            }
        }

        let exe_path =
            std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {}", e))?;
        let exe_str = exe_path.to_string_lossy();
        let cmd = if start_minimized {
            format!("\"{}\" --minimized", exe_str)
        } else {
            format!("\"{}\"", exe_str)
        };

        key.set_value(APP_VALUE_NAME, &cmd)
            .map_err(|e| format!("写入开机自启动注册表项失败: {}", e))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::fs;
    use std::path::PathBuf;

    const PLIST_LABEL: &str = "com.proxyswitch.desktop";

    fn plist_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        Some(
            home.join("Library")
                .join("LaunchAgents")
                .join(format!("{}.plist", PLIST_LABEL)),
        )
    }

    fn xml_escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }

    pub fn is_autostart_enabled() -> bool {
        plist_path().is_some_and(|p| p.is_file())
    }

    pub fn set_autostart(enabled: bool, start_minimized: bool) -> Result<(), String> {
        let path = plist_path().ok_or_else(|| "无法定位 LaunchAgents 目录".to_string())?;
        if !enabled {
            if path.exists() {
                fs::remove_file(&path).map_err(|e| format!("关闭开机自启动失败: {}", e))?;
            }
            return Ok(());
        }

        let exe_path =
            std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {}", e))?;
        let exe_str = xml_escape(&exe_path.to_string_lossy());
        let min_arg = if start_minimized {
            "\n        <string>--minimized</string>"
        } else {
            ""
        };
        let content = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{PLIST_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe_str}</string>{min_arg}
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#
        );

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建 LaunchAgents 目录失败: {}", e))?;
        }
        fs::write(&path, content).map_err(|e| format!("写入开机自启动 plist 失败: {}", e))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs;
    use std::path::PathBuf;

    fn desktop_entry_path() -> Option<PathBuf> {
        let config_dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(config_dir.join("autostart").join("proxyswitch.desktop"))
    }

    pub fn is_autostart_enabled() -> bool {
        desktop_entry_path().is_some_and(|p| p.is_file())
    }

    pub fn set_autostart(enabled: bool, start_minimized: bool) -> Result<(), String> {
        let path = desktop_entry_path().ok_or_else(|| "无法定位 XDG autostart 目录".to_string())?;
        if !enabled {
            if path.exists() {
                fs::remove_file(&path).map_err(|e| format!("关闭开机自启动失败: {}", e))?;
            }
            return Ok(());
        }

        let exe_path =
            std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {}", e))?;
        let exe_str = exe_path.to_string_lossy();
        let exec_line = if start_minimized {
            format!("\"{}\" --minimized", exe_str)
        } else {
            format!("\"{}\"", exe_str)
        };
        let content = format!(
            "[Desktop Entry]\nType=Application\nVersion=1.0\nName=ProxySwitch\nComment=System proxy and VPN port switcher\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exec_line
        );

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建 autostart 目录失败: {}", e))?;
        }
        fs::write(&path, content).map_err(|e| format!("写入开机自启动配置失败: {}", e))
    }
}

/// Check if ProxySwitch autostart is enabled on the current OS.
pub fn is_autostart_enabled() -> bool {
    platform::is_autostart_enabled()
}

/// Enable or disable OS login autostart for the current executable.
pub fn set_autostart(enabled: bool, start_minimized: bool) -> Result<(), String> {
    platform::set_autostart(enabled, start_minimized)
}
