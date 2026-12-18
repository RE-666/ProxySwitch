use std::collections::HashSet;
use std::io::ErrorKind;

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

use crate::models::{EnvProxyState, ProxyMode, SystemProxyState};
use crate::proxy_win::parse_proxy_server;

const ENV_KEY_PATH: &str = "Environment";

const MANAGED_UPPER_KEYS: [&str; 4] = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DesiredEnvProxy {
    pub http_proxy: Option<String>,
    pub https_proxy: Option<String>,
    pub no_proxy: Option<String>,
}

fn parse_172_private_octet(token: &str) -> Option<u8> {
    let rest = token.strip_prefix("172.")?.strip_suffix(".*")?;
    let second = rest.parse::<u8>().ok()?;
    if (16..=31).contains(&second) {
        Some(second)
    } else {
        None
    }
}

fn convert_bypass_token(token: &str) -> String {
    if let Some(prefix) = token.strip_suffix(".*") {
        let parts: Vec<&str> = prefix.split('.').collect();
        match parts.as_slice() {
            [a] => {
                if let Ok(oa) = a.parse::<u8>() {
                    return format!("{}.0.0.0/8", oa);
                }
            }
            [a, b] => {
                if let (Ok(oa), Ok(ob)) = (a.parse::<u8>(), b.parse::<u8>()) {
                    return format!("{}.{}.0.0/16", oa, ob);
                }
            }
            [a, b, c] => {
                if let (Ok(oa), Ok(ob), Ok(oc)) =
                    (a.parse::<u8>(), b.parse::<u8>(), c.parse::<u8>())
                {
                    return format!("{}.{}.{}.0/24", oa, ob, oc);
                }
            }
            _ => {}
        }
    }

    if let Some(domain_suffix) = token.strip_prefix("*.") {
        if !domain_suffix.is_empty() {
            return format!(".{}", domain_suffix);
        }
    }

    token.to_string()
}

fn push_unique_ci(out: &mut Vec<String>, seen: &mut HashSet<String>, value: String) {
    let key = value.to_ascii_lowercase();
    if seen.insert(key) {
        out.push(value);
    }
}

/// Convert a Windows ProxyOverride bypass list into a comma-separated NO_PROXY string
/// with standard CIDR notation and local loopback entries.
pub fn format_no_proxy(bypass_list: &str) -> String {
    let raw_tokens: Vec<&str> = bypass_list
        .split(|c| c == ';' || c == ',' || c == '\n' || c == '\r')
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("<local>"))
        .collect();

    let mut octets_172: HashSet<u8> = HashSet::new();
    for tok in &raw_tokens {
        if let Some(octet) = parse_172_private_octet(tok) {
            octets_172.insert(octet);
        }
    }
    let collapse_172 = octets_172.len() == 16;

    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for base in ["localhost", "127.0.0.1", "::1"] {
        push_unique_ci(&mut out, &mut seen, base.to_string());
    }

    let mut emitted_172_cidr = false;
    for tok in raw_tokens {
        if collapse_172 && parse_172_private_octet(tok).is_some() {
            if !emitted_172_cidr {
                push_unique_ci(&mut out, &mut seen, "172.16.0.0/12".to_string());
                emitted_172_cidr = true;
            }
            continue;
        }
        let converted = convert_bypass_token(tok);
        if !converted.is_empty() {
            push_unique_ci(&mut out, &mut seen, converted);
        }
    }

    out.join(",")
}

/// Compute desired HTTP_PROXY / HTTPS_PROXY / NO_PROXY from live Windows SystemProxyState.
pub fn desired_env_from_system(sys: &SystemProxyState) -> DesiredEnvProxy {
    match sys.effective_mode {
        ProxyMode::Direct | ProxyMode::Pac => DesiredEnvProxy::default(),
        ProxyMode::Manual => {
            let cfg = parse_proxy_server(&sys.proxy_server, &sys.proxy_override);
            if !cfg.per_protocol {
                let host = cfg.host.trim();
                if !host.is_empty() && cfg.port > 0 {
                    let url = format!("http://{}:{}", host, cfg.port);
                    DesiredEnvProxy {
                        http_proxy: Some(url.clone()),
                        https_proxy: Some(url),
                        no_proxy: Some(format_no_proxy(&cfg.bypass_list)),
                    }
                } else {
                    DesiredEnvProxy::default()
                }
            } else {
                let http_proxy = {
                    let host = cfg.http_host.trim();
                    let port = cfg.http_port.unwrap_or(0);
                    if !host.is_empty() && port > 0 {
                        Some(format!("http://{}:{}", host, port))
                    } else {
                        None
                    }
                };
                let https_proxy = {
                    let host = cfg.https_host.trim();
                    let port = cfg.https_port.unwrap_or(0);
                    if !host.is_empty() && port > 0 {
                        Some(format!("http://{}:{}", host, port))
                    } else {
                        http_proxy.clone()
                    }
                };
                let no_proxy = if http_proxy.is_some() || https_proxy.is_some() {
                    Some(format_no_proxy(&cfg.bypass_list))
                } else {
                    None
                };

                DesiredEnvProxy {
                    http_proxy,
                    https_proxy,
                    no_proxy,
                }
            }
        }
    }
}

/// Check whether current HKCU\Environment proxy variables match the desired state
/// with no stale ALL_PROXY and no non-uppercase duplicate names.
pub fn is_env_in_sync(current: &EnvProxyState, desired: &DesiredEnvProxy) -> bool {
    current.http_proxy == desired.http_proxy
        && current.https_proxy == desired.https_proxy
        && current.no_proxy == desired.no_proxy
        && current.all_proxy.is_none()
        && !current.has_lowercase_duplicates
}

fn is_managed_env_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    MANAGED_UPPER_KEYS.contains(&upper.as_str())
}

/// Notify Windows top-level windows that user environment variables changed.
fn notify_environment_changed() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    let wide_env: Vec<u16> = "Environment\0".encode_utf16().collect();
    let mut result: usize = 0;
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            wide_env.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            1000,
            &mut result,
        );
    }
}

fn delete_reg_value_ignore_missing(key: &RegKey, name: &str) -> Result<bool, String> {
    match key.delete_value(name) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("删除环境变量 {} 失败: {}", name, e)),
    }
}

fn open_env_key_write() -> Result<RegKey, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    match hkcu.open_subkey_with_flags(ENV_KEY_PATH, KEY_READ | KEY_WRITE) {
        Ok(k) => Ok(k),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let (k, _) = hkcu
                .create_subkey(ENV_KEY_PATH)
                .map_err(|err| format!("创建 HKCU\\Environment 注册表项失败: {}", err))?;
            Ok(k)
        }
        Err(e) => Err(format!("无法写入用户环境变量注册表: {}", e)),
    }
}

/// Read current proxy variables from HKCU\Environment and compare against `sys`.
pub fn read_env_proxy(sys: &SystemProxyState) -> Result<EnvProxyState, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut state = EnvProxyState::default();

    let key = match hkcu.open_subkey_with_flags(ENV_KEY_PATH, KEY_READ) {
        Ok(k) => k,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let desired = desired_env_from_system(sys);
            state.in_sync = is_env_in_sync(&state, &desired);
            return Ok(state);
        }
        Err(e) => return Err(format!("无法读取用户环境变量注册表: {}", e)),
    };

    for item in key.enum_values() {
        let Ok((name, _reg_val)) = item else {
            continue;
        };
        let upper = name.to_ascii_uppercase();
        if !MANAGED_UPPER_KEYS.contains(&upper.as_str()) {
            continue;
        }
        if name != upper {
            state.has_lowercase_duplicates = true;
        }

        let val_opt = key
            .get_value::<String, _>(&name)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        match upper.as_str() {
            "HTTP_PROXY" => {
                if state.http_proxy.is_none() || name == upper {
                    state.http_proxy = val_opt;
                }
            }
            "HTTPS_PROXY" => {
                if state.https_proxy.is_none() || name == upper {
                    state.https_proxy = val_opt;
                }
            }
            "ALL_PROXY" => {
                if state.all_proxy.is_none() || name == upper {
                    state.all_proxy = val_opt;
                }
            }
            "NO_PROXY" => {
                if state.no_proxy.is_none() || name == upper {
                    state.no_proxy = val_opt;
                }
            }
            _ => {}
        }
    }

    state.has_any_proxy_var = state.http_proxy.is_some()
        || state.https_proxy.is_some()
        || state.all_proxy.is_some()
        || state.no_proxy.is_some();

    let desired = desired_env_from_system(sys);
    state.in_sync = is_env_in_sync(&state, &desired);
    Ok(state)
}

/// Synchronize HKCU\Environment (HTTP_PROXY, HTTPS_PROXY, NO_PROXY) with `sys`,
/// cleaning up any stale ALL_PROXY or non-uppercase duplicates.
/// Returns `(latest_env_state, changed)`.
pub fn sync_env_with_system(sys: &SystemProxyState) -> Result<(EnvProxyState, bool), String> {
    let current = read_env_proxy(sys)?;
    if current.in_sync {
        return Ok((current, false));
    }

    let desired = desired_env_from_system(sys);
    let key = open_env_key_write()?;

    let existing_names: Vec<String> = key
        .enum_values()
        .filter_map(Result::ok)
        .map(|(name, _)| name)
        .filter(|name| is_managed_env_name(name))
        .collect();

    let mut changed = false;
    for name in existing_names {
        let upper = name.to_ascii_uppercase();
        if upper == "ALL_PROXY" || name != upper {
            if delete_reg_value_ignore_missing(&key, &name)? {
                changed = true;
            }
        }
    }

    let targets = [
        ("HTTP_PROXY", &desired.http_proxy),
        ("HTTPS_PROXY", &desired.https_proxy),
        ("NO_PROXY", &desired.no_proxy),
    ];

    for (name, target_opt) in targets {
        match target_opt {
            Some(val) => {
                let existing = key.get_value::<String, _>(name).ok();
                if existing.as_deref() != Some(val.as_str()) {
                    key.set_value(name, val)
                        .map_err(|e| format!("写入环境变量 {} 失败: {}", name, e))?;
                    changed = true;
                }
            }
            None => {
                if delete_reg_value_ignore_missing(&key, name)? {
                    changed = true;
                }
            }
        }
    }

    if changed {
        notify_environment_changed();
    }

    Ok((read_env_proxy(sys)?, changed))
}

/// Remove all proxy-related variables (HTTP_PROXY, HTTPS_PROXY, ALL_PROXY, NO_PROXY,
/// regardless of casing) from HKCU\Environment.
pub fn clear_proxy_env(sys: &SystemProxyState) -> Result<(EnvProxyState, bool), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = match hkcu.open_subkey_with_flags(ENV_KEY_PATH, KEY_READ | KEY_WRITE) {
        Ok(k) => k,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Ok((read_env_proxy(sys)?, false));
        }
        Err(e) => return Err(format!("无法写入用户环境变量注册表: {}", e)),
    };

    let existing_names: Vec<String> = key
        .enum_values()
        .filter_map(Result::ok)
        .map(|(name, _)| name)
        .filter(|name| is_managed_env_name(name))
        .collect();

    let mut changed = false;
    for name in existing_names {
        if delete_reg_value_ignore_missing(&key, &name)? {
            changed = true;
        }
    }

    if changed {
        notify_environment_changed();
    }

    Ok((read_env_proxy(sys)?, changed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DEFAULT_BYPASS_LIST;

    #[test]
    fn format_no_proxy_converts_default_bypass_list_to_cidr() {
        let res = format_no_proxy(DEFAULT_BYPASS_LIST);
        assert_eq!(
            res,
            "localhost,127.0.0.1,::1,127.0.0.0/8,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16"
        );
    }

    #[test]
    fn format_no_proxy_converts_wildcard_domains_and_deduplicates() {
        let res =
            format_no_proxy("*.internal.corp; LOCALHOST; 10.20.30.*; <local>; .internal.corp");
        assert_eq!(res, "localhost,127.0.0.1,::1,.internal.corp,10.20.30.0/24");
    }

    #[test]
    fn desired_env_direct_and_pac_are_empty() {
        let direct = SystemProxyState {
            proxy_enable: false,
            proxy_server: "127.0.0.1:7890".to_string(),
            proxy_override: "localhost".to_string(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Direct,
        };
        assert_eq!(desired_env_from_system(&direct), DesiredEnvProxy::default());

        let pac = SystemProxyState {
            proxy_enable: false,
            proxy_server: String::new(),
            proxy_override: String::new(),
            auto_config_url: "http://127.0.0.1:8080/proxy.pac".to_string(),
            effective_mode: ProxyMode::Pac,
        };
        assert_eq!(desired_env_from_system(&pac), DesiredEnvProxy::default());
    }

    #[test]
    fn desired_env_manual_unified_sets_http_https_and_no_proxy() {
        let sys = SystemProxyState {
            proxy_enable: true,
            proxy_server: "127.0.0.1:7890".to_string(),
            proxy_override: "localhost;192.168.*;<local>".to_string(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Manual,
        };
        let desired = desired_env_from_system(&sys);
        assert_eq!(desired.http_proxy.as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(
            desired.https_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            desired.no_proxy.as_deref(),
            Some("localhost,127.0.0.1,::1,192.168.0.0/16")
        );
    }

    #[test]
    fn desired_env_manual_per_protocol_falls_back_https_to_http_and_skips_socks_only() {
        let http_only = SystemProxyState {
            proxy_enable: true,
            proxy_server: "http=127.0.0.1:10809;socks=127.0.0.1:10808".to_string(),
            proxy_override: "localhost".to_string(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Manual,
        };
        let d1 = desired_env_from_system(&http_only);
        assert_eq!(d1.http_proxy.as_deref(), Some("http://127.0.0.1:10809"));
        assert_eq!(d1.https_proxy.as_deref(), Some("http://127.0.0.1:10809"));
        assert_eq!(d1.no_proxy.as_deref(), Some("localhost,127.0.0.1,::1"));

        let socks_only = SystemProxyState {
            proxy_enable: true,
            proxy_server: "socks=127.0.0.1:10808".to_string(),
            proxy_override: "localhost".to_string(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Manual,
        };
        assert_eq!(
            desired_env_from_system(&socks_only),
            DesiredEnvProxy::default()
        );
    }

    #[test]
    fn is_env_in_sync_rejects_stale_all_proxy_and_lowercase_duplicates() {
        let desired = DesiredEnvProxy {
            http_proxy: Some("http://127.0.0.1:7890".to_string()),
            https_proxy: Some("http://127.0.0.1:7890".to_string()),
            no_proxy: Some("localhost,127.0.0.1,::1".to_string()),
        };

        let matching = EnvProxyState {
            http_proxy: Some("http://127.0.0.1:7890".to_string()),
            https_proxy: Some("http://127.0.0.1:7890".to_string()),
            all_proxy: None,
            no_proxy: Some("localhost,127.0.0.1,::1".to_string()),
            has_lowercase_duplicates: false,
            in_sync: true,
            has_any_proxy_var: true,
        };
        assert!(is_env_in_sync(&matching, &desired));

        let with_all_proxy = EnvProxyState {
            all_proxy: Some("http://127.0.0.1:7892".to_string()),
            ..matching.clone()
        };
        assert!(!is_env_in_sync(&with_all_proxy, &desired));

        let with_lowercase = EnvProxyState {
            has_lowercase_duplicates: true,
            ..matching
        };
        assert!(!is_env_in_sync(&with_lowercase, &desired));
    }
}
