use std::collections::BTreeMap;
use std::io::ErrorKind;

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

use crate::app_identity::identities_match;
use crate::models::{
    ActiveProxyOwner, AppIdentity, ManualProxyConfig, PacProxyConfig, ProxyMode, ProxyProfile,
    SystemProxyState,
};

const INTERNET_SETTINGS_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

/// Strip whitespace, accidental URL scheme prefixes, and trailing slashes from a proxy host.
pub fn sanitize_host(raw: &str) -> String {
    let mut s = raw.trim();
    for prefix in ["http://", "https://", "socks5://", "socks4://", "socks://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
        // Also handle case-insensitive scheme prefixes
        if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
            s = &s[prefix.len()..];
            break;
        }
    }
    s.trim_end_matches('/').trim().to_string()
}

/// Format a ManualProxyConfig into the Windows Internet Settings `ProxyServer` string.
pub fn format_proxy_server(cfg: &ManualProxyConfig) -> Result<String, String> {
    if !cfg.per_protocol {
        let host = sanitize_host(&cfg.host);
        if host.is_empty() {
            return Err("代理服务器地址不能为空".to_string());
        }
        if cfg.port == 0 {
            return Err("代理端口号必须在 1 到 65535 之间".to_string());
        }
        return Ok(format!("{}:{}", host, cfg.port));
    }

    let mut parts: Vec<String> = Vec::new();
    let entries = [
        ("http", cfg.http_host.as_str(), cfg.http_port),
        ("https", cfg.https_host.as_str(), cfg.https_port),
        ("socks", cfg.socks_host.as_str(), cfg.socks_port),
    ];

    for (proto, raw_host, port_opt) in entries {
        let host = sanitize_host(raw_host);
        if !host.is_empty() {
            let port = port_opt.unwrap_or(0);
            if port == 0 {
                return Err(format!(
                    "{} 协议已填写地址，请填写有效的端口号 (1-65535)",
                    proto.to_uppercase()
                ));
            }
            parts.push(format!("{}={}:{}", proto, host, port));
        } else if let Some(port) = port_opt {
            if port > 0 {
                return Err(format!(
                    "{} 协议已填写端口，请填写对应的服务器地址",
                    proto.to_uppercase()
                ));
            }
        }
    }

    if parts.is_empty() {
        return Err("分协议模式下请至少配置 HTTP、HTTPS 或 SOCKS 中的一项".to_string());
    }

    Ok(parts.join(";"))
}

/// Normalize bypass rules and optionally append `<local>`.
pub fn format_proxy_override(bypass_list: &str, bypass_local: bool) -> String {
    let mut items: Vec<String> = Vec::new();
    for token in bypass_list.split(|c| c == ';' || c == '\n' || c == '\r' || c == ',') {
        let trimmed = token.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("<local>") {
            continue;
        }
        if !items
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(trimmed))
        {
            items.push(trimmed.to_string());
        }
    }
    if bypass_local {
        items.push("<local>".to_string());
    }
    items.join(";")
}

/// Split a `ProxyOverride` registry string into `(bypass_list, bypass_local)`.
pub fn parse_proxy_override(raw: &str) -> (String, bool) {
    let mut bypass_local = false;
    let mut items: Vec<String> = Vec::new();
    for token in raw.split(';') {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("<local>") {
            bypass_local = true;
            continue;
        }
        if !items
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(trimmed))
        {
            items.push(trimmed.to_string());
        }
    }
    (items.join(";"), bypass_local)
}

fn split_host_port(endpoint: &str) -> Option<(String, u16)> {
    let trimmed = sanitize_host(endpoint);
    if trimmed.is_empty() {
        return None;
    }
    // Support bracketed IPv6 [::1]:7890
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((host, port_part)) = rest.split_once("]:") {
            if let Ok(port) = port_part.trim().parse::<u16>() {
                if port > 0 {
                    return Some((format!("[{}]", host), port));
                }
            }
        }
        return None;
    }
    if let Some((host, port_part)) = trimmed.rsplit_once(':') {
        if let Ok(port) = port_part.trim().parse::<u16>() {
            let h = host.trim();
            if !h.is_empty() && port > 0 {
                return Some((h.to_string(), port));
            }
        }
    }
    None
}

/// Parse a Windows `ProxyServer` string into a `ManualProxyConfig`.
pub fn parse_proxy_server(raw: &str, raw_override: &str) -> ManualProxyConfig {
    let (bypass_list, bypass_local) = parse_proxy_override(raw_override);
    let trimmed = raw.trim();

    if trimmed.contains('=') {
        let mut cfg = ManualProxyConfig {
            per_protocol: true,
            host: String::new(),
            port: 7890,
            http_host: String::new(),
            http_port: None,
            https_host: String::new(),
            https_port: None,
            socks_host: String::new(),
            socks_port: None,
            bypass_list,
            bypass_local,
        };
        for part in trimmed.split(';') {
            if let Some((proto, addr)) = part.split_once('=') {
                if let Some((h, p)) = split_host_port(addr) {
                    match proto.trim().to_ascii_lowercase().as_str() {
                        "http" => {
                            cfg.http_host = h;
                            cfg.http_port = Some(p);
                        }
                        "https" => {
                            cfg.https_host = h;
                            cfg.https_port = Some(p);
                        }
                        "socks" | "socks5" => {
                            cfg.socks_host = h;
                            cfg.socks_port = Some(p);
                        }
                        _ => {}
                    }
                }
            }
        }
        cfg
    } else if let Some((h, p)) = split_host_port(trimmed) {
        ManualProxyConfig {
            per_protocol: false,
            host: h.clone(),
            port: p,
            http_host: h.clone(),
            http_port: Some(p),
            https_host: h.clone(),
            https_port: Some(p),
            socks_host: h,
            socks_port: Some(p),
            bypass_list,
            bypass_local,
        }
    } else {
        ManualProxyConfig {
            bypass_list,
            bypass_local,
            ..Default::default()
        }
    }
}

fn canonicalize_proxy_server(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains('=') {
        let mut map: BTreeMap<String, String> = BTreeMap::new();
        for part in trimmed.split(';') {
            if let Some((proto, addr)) = part.split_once('=') {
                if let Some((h, p)) = split_host_port(addr) {
                    let key = match proto.trim().to_ascii_lowercase().as_str() {
                        "socks5" => "socks".to_string(),
                        other => other.to_string(),
                    };
                    map.insert(key, format!("{}:{}", h.to_ascii_lowercase(), p));
                }
            }
        }
        map.into_iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join(";")
    } else if let Some((h, p)) = split_host_port(trimmed) {
        format!("{}:{}", h.to_ascii_lowercase(), p)
    } else {
        trimmed.to_ascii_lowercase()
    }
}

fn canonicalize_override(raw: &str) -> String {
    let (list, local) = parse_proxy_override(raw);
    let mut parts: Vec<String> = list
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();
    if local {
        parts.push("<local>".to_string());
    }
    parts.join(";")
}

pub fn canonical_server_for_profile(profile: &ProxyProfile) -> Option<String> {
    if profile.mode != ProxyMode::Manual {
        return None;
    }
    let cfg = profile.manual.as_ref()?;
    let formatted = format_proxy_server(cfg).ok()?;
    Some(canonicalize_proxy_server(&formatted))
}

/// Check whether a preset profile matches the current live Windows system proxy state.
pub fn profile_matches_system(profile: &ProxyProfile, sys: &SystemProxyState) -> bool {
    if profile.mode != sys.effective_mode {
        return false;
    }
    match profile.mode {
        ProxyMode::Direct => true,
        ProxyMode::Pac => {
            let expected = profile
                .pac
                .as_ref()
                .map(|p| p.url.trim())
                .unwrap_or_default();
            !expected.is_empty() && expected.eq_ignore_ascii_case(sys.auto_config_url.trim())
        }
        ProxyMode::Manual => {
            let Some(cfg) = profile.manual.as_ref() else {
                return false;
            };
            let Ok(expected_server) = format_proxy_server(cfg) else {
                return false;
            };
            let expected_override = format_proxy_override(&cfg.bypass_list, cfg.bypass_local);
            canonicalize_proxy_server(&expected_server)
                == canonicalize_proxy_server(&sys.proxy_server)
                && canonicalize_override(&expected_override)
                    == canonicalize_override(&sys.proxy_override)
        }
    }
}

fn owner_matches_app_identity(owner: &ActiveProxyOwner, id: &AppIdentity) -> bool {
    identities_match(&owner.app_key, &owner.app_name, id)
}

pub fn is_loopback_host(host: &str) -> bool {
    let clean = sanitize_host(host);
    clean == "127.0.0.1"
        || clean.eq_ignore_ascii_case("localhost")
        || clean == "::1"
        || clean == "[::1]"
}

/// Extract unique loopback ports referenced by the live Windows manual system proxy.
pub fn extract_local_system_proxy_ports(sys: &SystemProxyState) -> Vec<u16> {
    if sys.effective_mode != ProxyMode::Manual {
        return Vec::new();
    }
    let cfg = parse_proxy_server(&sys.proxy_server, &sys.proxy_override);
    let mut ports = Vec::new();
    let mut push_if_local = |host: &str, port: u16| {
        if is_loopback_host(host) && port > 0 && !ports.contains(&port) {
            ports.push(port);
        }
    };

    if !cfg.per_protocol {
        push_if_local(&cfg.host, cfg.port);
    } else {
        if let Some(p) = cfg.http_port {
            push_if_local(&cfg.http_host, p);
        }
        if let Some(p) = cfg.https_port {
            push_if_local(&cfg.https_host, p);
        }
        if let Some(p) = cfg.socks_port {
            push_if_local(&cfg.socks_host, p);
        }
    }
    ports
}

pub fn find_matching_profile(
    profiles: &[ProxyProfile],
    sys: &SystemProxyState,
    active_owner: Option<&ActiveProxyOwner>,
) -> Option<String> {
    let matches: Vec<&ProxyProfile> = profiles
        .iter()
        .filter(|p| profile_matches_system(p, sys))
        .collect();

    if matches.is_empty() {
        return None;
    }

    if sys.effective_mode != ProxyMode::Manual {
        return Some(matches[0].id.clone());
    }

    let Some(owner) = active_owner else {
        return Some(matches[0].id.clone());
    };

    if let Some(exact) = matches.iter().find(|p| {
        p.app_identity
            .as_ref()
            .is_some_and(|id| owner_matches_app_identity(owner, id))
    }) {
        return Some(exact.id.clone());
    }

    if let Some(unbound) = matches.iter().find(|p| p.app_identity.is_none()) {
        return Some(unbound.id.clone());
    }

    // All matching profiles are bound to other software; don't falsely highlight the wrong app.
    None
}

/// Build a `ProxyProfile` captured from the live `SystemProxyState`.
pub fn profile_from_system_state(
    id: String,
    name: String,
    color: String,
    sys: &SystemProxyState,
) -> Result<ProxyProfile, String> {
    match sys.effective_mode {
        ProxyMode::Direct => Err("当前系统处于直连（未开启代理）状态，无需捕获".to_string()),
        ProxyMode::Pac => Ok(ProxyProfile {
            id,
            name,
            description: "从当前 Windows 系统代理捕获 (PAC)".to_string(),
            color,
            mode: ProxyMode::Pac,
            manual: None,
            pac: Some(PacProxyConfig {
                url: sys.auto_config_url.trim().to_string(),
            }),
            builtin_direct: false,
            app_identity: None,
        }),
        ProxyMode::Manual => {
            let cfg = parse_proxy_server(&sys.proxy_server, &sys.proxy_override);
            Ok(ProxyProfile {
                id,
                name,
                description: "从当前 Windows 系统代理捕获".to_string(),
                color,
                mode: ProxyMode::Manual,
                manual: Some(cfg),
                pac: None,
                builtin_direct: false,
                app_identity: None,
            })
        }
    }
}

/// Read current Windows proxy settings from HKCU Internet Settings.
pub fn read_system_proxy() -> Result<SystemProxyState, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ)
        .map_err(|e| format!("无法读取 Windows 代理注册表: {}", e))?;

    let proxy_enable_val: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    let proxy_enable = proxy_enable_val != 0;
    let proxy_server: String = key.get_value("ProxyServer").unwrap_or_default();
    let proxy_override: String = key.get_value("ProxyOverride").unwrap_or_default();
    let auto_config_url: String = key.get_value("AutoConfigURL").unwrap_or_default();

    let effective_mode = if !auto_config_url.trim().is_empty() {
        ProxyMode::Pac
    } else if proxy_enable && !proxy_server.trim().is_empty() {
        ProxyMode::Manual
    } else {
        ProxyMode::Direct
    };

    Ok(SystemProxyState {
        proxy_enable,
        proxy_server,
        proxy_override,
        auto_config_url,
        effective_mode,
    })
}

/// Notify Windows WinINet that proxy settings have changed so browsers pick it up immediately.
fn notify_system_proxy_changed() {
    use std::ptr::null_mut;
    use windows_sys::Win32::Networking::WinInet::{
        InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
    };

    unsafe {
        InternetSetOptionW(null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, null_mut(), 0);
        InternetSetOptionW(null_mut(), INTERNET_OPTION_REFRESH, null_mut(), 0);
    }
}

fn delete_reg_value_ignore_missing(key: &RegKey, name: &str) -> Result<(), String> {
    match key.delete_value(name) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("删除注册表项 {} 失败: {}", name, e)),
    }
}

/// Apply a `ProxyProfile` to Windows HKCU Internet Settings and broadcast WinINet refresh.
pub fn apply_profile_to_system(profile: &ProxyProfile) -> Result<SystemProxyState, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(INTERNET_SETTINGS_PATH, KEY_READ | KEY_WRITE)
        .map_err(|e| format!("无法写入 Windows 代理注册表: {}", e))?;

    match profile.mode {
        ProxyMode::Direct => {
            key.set_value("ProxyEnable", &0u32)
                .map_err(|e| format!("写入 ProxyEnable 失败: {}", e))?;
            delete_reg_value_ignore_missing(&key, "AutoConfigURL")?;
        }
        ProxyMode::Manual => {
            let cfg = profile
                .manual
                .as_ref()
                .ok_or_else(|| "手动代理配置缺少详细参数".to_string())?;
            let server = format_proxy_server(cfg)?;
            let bypass = format_proxy_override(&cfg.bypass_list, cfg.bypass_local);

            key.set_value("ProxyServer", &server)
                .map_err(|e| format!("写入 ProxyServer 失败: {}", e))?;
            key.set_value("ProxyOverride", &bypass)
                .map_err(|e| format!("写入 ProxyOverride 失败: {}", e))?;
            key.set_value("ProxyEnable", &1u32)
                .map_err(|e| format!("写入 ProxyEnable 失败: {}", e))?;
            delete_reg_value_ignore_missing(&key, "AutoConfigURL")?;
        }
        ProxyMode::Pac => {
            let pac = profile
                .pac
                .as_ref()
                .ok_or_else(|| "PAC 配置缺少脚本地址".to_string())?;
            let url = pac.url.trim();
            if url.is_empty() {
                return Err("PAC 脚本地址不能为空".to_string());
            }
            key.set_value("ProxyEnable", &0u32)
                .map_err(|e| format!("写入 ProxyEnable 失败: {}", e))?;
            key.set_value("AutoConfigURL", &url)
                .map_err(|e| format!("写入 AutoConfigURL 失败: {}", e))?;
        }
    }

    notify_system_proxy_changed();
    read_system_proxy()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_host_strips_schemes_and_slashes() {
        assert_eq!(sanitize_host("  http://127.0.0.1/ "), "127.0.0.1");
        assert_eq!(sanitize_host("HTTPS://localhost/"), "localhost");
        assert_eq!(sanitize_host("socks5://127.0.0.1"), "127.0.0.1");
    }

    #[test]
    fn format_and_parse_unified_proxy_server() {
        let cfg = ManualProxyConfig {
            per_protocol: false,
            host: "http://127.0.0.1".to_string(),
            port: 7890,
            bypass_list: "localhost; 192.168.*\n10.*".to_string(),
            bypass_local: true,
            ..Default::default()
        };
        let server = format_proxy_server(&cfg).unwrap();
        assert_eq!(server, "127.0.0.1:7890");
        let ov = format_proxy_override(&cfg.bypass_list, cfg.bypass_local);
        assert_eq!(ov, "localhost;192.168.*;10.*;<local>");

        let parsed = parse_proxy_server(&server, &ov);
        assert!(!parsed.per_protocol);
        assert_eq!(parsed.host, "127.0.0.1");
        assert_eq!(parsed.port, 7890);
        assert_eq!(parsed.bypass_list, "localhost;192.168.*;10.*");
        assert!(parsed.bypass_local);
    }

    #[test]
    fn format_and_parse_per_protocol_proxy_server() {
        let cfg = ManualProxyConfig {
            per_protocol: true,
            http_host: "127.0.0.1".to_string(),
            http_port: Some(7890),
            https_host: "127.0.0.1".to_string(),
            https_port: Some(7890),
            socks_host: "127.0.0.1".to_string(),
            socks_port: Some(7891),
            bypass_list: "localhost".to_string(),
            bypass_local: false,
            ..Default::default()
        };
        let server = format_proxy_server(&cfg).unwrap();
        assert_eq!(
            server,
            "http=127.0.0.1:7890;https=127.0.0.1:7890;socks=127.0.0.1:7891"
        );

        let parsed = parse_proxy_server(&server, "localhost");
        assert!(parsed.per_protocol);
        assert_eq!(parsed.http_port, Some(7890));
        assert_eq!(parsed.https_port, Some(7890));
        assert_eq!(parsed.socks_port, Some(7891));
        assert!(!parsed.bypass_local);
    }

    #[test]
    fn profile_matching_handles_order_and_case() {
        let p = ProxyProfile {
            id: "clash".to_string(),
            name: "Clash".to_string(),
            description: String::new(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: true,
                http_host: "127.0.0.1".to_string(),
                http_port: Some(7890),
                https_host: String::new(),
                https_port: None,
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(7891),
                bypass_list: "localhost;192.168.*".to_string(),
                bypass_local: true,
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: None,
        };

        let sys_match = SystemProxyState {
            proxy_enable: true,
            proxy_server: "socks=127.0.0.1:7891;http=127.0.0.1:7890".to_string(),
            proxy_override: "LOCALHOST;192.168.*;<local>".to_string(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Manual,
        };
        assert!(profile_matches_system(&p, &sys_match));

        let sys_diff = SystemProxyState {
            proxy_server: "127.0.0.1:10808".to_string(),
            ..sys_match
        };
        assert!(!profile_matches_system(&p, &sys_diff));
    }

    #[test]
    fn format_proxy_override_deduplicates_local() {
        let res = format_proxy_override("localhost;<local>;127.*;<LOCAL>", true);
        assert_eq!(res, "localhost;127.*;<local>");
        let res_no_local = format_proxy_override("localhost;<local>;127.*", false);
        assert_eq!(res_no_local, "localhost;127.*");
    }

    #[test]
    fn find_matching_profile_prefers_active_software_on_shared_port() {
        let make_bound = |id: &str, name: &str, key: &str| ProxyProfile {
            id: id.to_string(),
            name: name.to_string(),
            description: String::new(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: 7890,
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: Some(AppIdentity {
                app_key: key.to_string(),
                app_name: name.to_string(),
                core_name: "FlClashCore.exe".to_string(),
                exe_path: None,
            }),
        };

        let profiles = vec![
            make_bound("p-flclash", "FlClash", r"c:\apps\flclash\flclash.exe"),
            make_bound("p-ttcloud", "TTCLOUD", r"c:\apps\ttcloud\ttcloud.exe"),
        ];

        let sys = SystemProxyState {
            proxy_enable: true,
            proxy_server: "127.0.0.1:7890".to_string(),
            proxy_override: crate::models::DEFAULT_BYPASS_LIST.to_string() + ";<local>",
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Manual,
        };

        let tt_owner = ActiveProxyOwner {
            app_key: r"C:\Apps\TTCLOUD\TTCLOUD.exe".to_string(),
            app_name: "TTCLOUD".to_string(),
            core_name: "FlClashCore.exe".to_string(),
            exe_path: None,
            icon_data_url: None,
            pid: 123,
            ports: vec![7890],
        };
        assert_eq!(
            find_matching_profile(&profiles, &sys, Some(&tt_owner)).as_deref(),
            Some("p-ttcloud")
        );

        let fl_owner = ActiveProxyOwner {
            app_key: r"C:\Apps\FlClash\FlClash.exe".to_string(),
            app_name: "FlClash".to_string(),
            core_name: "FlClashCore.exe".to_string(),
            exe_path: None,
            icon_data_url: None,
            pid: 456,
            ports: vec![7890],
        };
        assert_eq!(
            find_matching_profile(&profiles, &sys, Some(&fl_owner)).as_deref(),
            Some("p-flclash")
        );

        let other_owner = ActiveProxyOwner {
            app_key: r"C:\Apps\Other\Other.exe".to_string(),
            app_name: "Other".to_string(),
            core_name: "mihomo.exe".to_string(),
            exe_path: None,
            icon_data_url: None,
            pid: 789,
            ports: vec![7890],
        };
        assert_eq!(
            find_matching_profile(&profiles, &sys, Some(&other_owner)),
            None
        );
    }
}

#[test]
fn loopback_check_matches_system_and_profile_probes() {
    for local in ["127.0.0.1", "LocalHost", "::1", "[::1]"] {
        assert!(is_loopback_host(local));
    }
    assert!(!is_loopback_host("localhost.example.com"));
    assert!(!is_loopback_host("192.168.1.10"));
}
