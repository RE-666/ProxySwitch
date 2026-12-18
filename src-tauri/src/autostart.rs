use std::io::ErrorKind;

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_VALUE_NAME: &str = "ProxySwitch";

/// Check if ProxySwitch is registered under Windows HKCU Run key.
pub fn is_autostart_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY_PATH, KEY_READ) else {
        return false;
    };
    let val: Result<String, _> = key.get_value(APP_VALUE_NAME);
    matches!(val, Ok(s) if !s.trim().is_empty())
}

/// Enable or disable Windows HKCU Run autostart for the current executable.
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

    let exe_path = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {}", e))?;
    let exe_str = exe_path.to_string_lossy();
    let cmd = if start_minimized {
        format!("\"{}\" --minimized", exe_str)
    } else {
        format!("\"{}\"", exe_str)
    };

    key.set_value(APP_VALUE_NAME, &cmd)
        .map_err(|e| format!("写入开机自启动注册表项失败: {}", e))
}
