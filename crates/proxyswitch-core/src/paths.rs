use std::path::PathBuf;

pub const APP_IDENTIFIER: &str = "com.proxyswitch.desktop";

/// Returns true when running under an isolated test/benchmark environment override.
pub fn is_isolated_mode() -> bool {
    std::env::var_os("PROXYSWITCH_CONFIG_DIR").is_some_and(|v| !v.is_empty())
        || std::env::var_os("PROXYSWITCH_INSTANCE_KEY").is_some_and(|v| !v.is_empty())
}

/// Optional instance namespace key for side-by-side isolated benchmarking.
pub fn instance_key_override() -> Option<String> {
    std::env::var("PROXYSWITCH_INSTANCE_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Resolve the persistent application data directory (where `config.json` lives).
/// Honors `PROXYSWITCH_CONFIG_DIR` when non-empty for isolated testing / benchmarking.
pub fn app_data_dir() -> Result<PathBuf, String> {
    if let Some(override_dir) = std::env::var_os("PROXYSWITCH_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
    {
        return Ok(override_dir);
    }

    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| "无法获取 APPDATA 环境变量".to_string())?;
        return Ok(base.join(APP_IDENTIFIER));
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| "无法获取 HOME 环境变量".to_string())?;
        return Ok(home
            .join("Library")
            .join("Application Support")
            .join(APP_IDENTIFIER));
    }

    #[cfg(target_os = "linux")]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|h| h.join(".config"))
            })
            .ok_or_else(|| "无法定位 XDG 配置目录".to_string())?;
        return Ok(base.join(APP_IDENTIFIER));
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err("当前操作系统不支持默认配置目录".to_string())
    }
}

/// Resolve the application cache directory (where staged updates and WebView2Lite profile live).
pub fn app_cache_dir() -> Result<PathBuf, String> {
    if let Some(override_dir) = std::env::var_os("PROXYSWITCH_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
    {
        return Ok(override_dir.join("cache"));
    }

    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| "无法获取 LOCALAPPDATA 环境变量".to_string())?;
        return Ok(base.join(APP_IDENTIFIER));
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| "无法获取 HOME 环境变量".to_string())?;
        return Ok(home.join("Library").join("Caches").join(APP_IDENTIFIER));
    }

    #[cfg(target_os = "linux")]
    {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|h| h.join(".cache"))
            })
            .ok_or_else(|| "无法定位 XDG 缓存目录".to_string())?;
        return Ok(base.join(APP_IDENTIFIER));
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err("当前操作系统不支持默认缓存目录".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_dir_override_redirects_data_and_cache() {
        let prev = std::env::var_os("PROXYSWITCH_CONFIG_DIR");
        let sample = std::env::temp_dir().join("ps_paths_test_override");
        std::env::set_var("PROXYSWITCH_CONFIG_DIR", &sample);
        let data = app_data_dir().expect("override data");
        let cache = app_cache_dir().expect("override cache");
        match prev {
            Some(v) => std::env::set_var("PROXYSWITCH_CONFIG_DIR", v),
            None => std::env::remove_var("PROXYSWITCH_CONFIG_DIR"),
        }
        assert_eq!(data, sample);
        assert_eq!(cache, sample.join("cache"));
    }
}
