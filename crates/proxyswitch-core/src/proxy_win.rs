use std::collections::BTreeMap;
#[cfg(target_os = "windows")]
use std::io::ErrorKind;

#[cfg(target_os = "windows")]
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
#[cfg(target_os = "windows")]
use winreg::RegKey;

use crate::app_identity::identities_match;
use crate::models::{
    ActiveProxyOwner, AppIdentity, ManualProxyConfig, PacProxyConfig, ProxyMode, ProxyProfile,
    SystemProxyState,
};

#[cfg(target_os = "windows")]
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
#[cfg(target_os = "windows")]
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
#[cfg(target_os = "windows")]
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

#[cfg(target_os = "windows")]
fn delete_reg_value_ignore_missing(key: &RegKey, name: &str) -> Result<(), String> {
    match key.delete_value(name) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("删除注册表项 {} 失败: {}", name, e)),
    }
}

/// Apply a `ProxyProfile` to Windows HKCU Internet Settings and broadcast WinINet refresh.
#[cfg(target_os = "windows")]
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

#[cfg(target_os = "macos")]
mod macos_proxy {
    use super::*;
    use std::process::Command;

    fn run_networksetup(args: &[&str]) -> Result<String, String> {
        let out = Command::new("/usr/sbin/networksetup")
            .args(args)
            .output()
            .map_err(|e| format!("执行 networksetup 失败: {}", e))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("networksetup {:?} 失败", args)
            } else {
                err
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }

    fn list_enabled_services() -> Vec<String> {
        let Ok(out) = run_networksetup(&["-listallnetworkservices"]) else {
            return Vec::new();
        };
        out.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("An asterisk") && !l.starts_with('*'))
            .map(ToString::to_string)
            .collect()
    }

    fn service_has_ip(service: &str) -> bool {
        let Ok(info) = run_networksetup(&["-getinfo", service]) else {
            return false;
        };
        info.lines().any(|line| {
            let lower = line.trim().to_ascii_lowercase();
            lower.starts_with("ip address:")
                && !lower.ends_with("none")
                && !lower.trim_end().ends_with(':')
        })
    }

    fn target_services() -> Vec<String> {
        let all = list_enabled_services();
        let active: Vec<String> = all.iter().filter(|s| service_has_ip(s)).cloned().collect();
        if !active.is_empty() {
            return active;
        }
        let preferred: Vec<String> = all
            .iter()
            .filter(|s| {
                let l = s.to_ascii_lowercase();
                l.contains("wi-fi") || l.contains("ethernet") || l.contains("usb")
            })
            .cloned()
            .collect();
        if !preferred.is_empty() {
            preferred
        } else {
            all
        }
    }

    fn parse_kv(raw: &str) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once(':') {
                map.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
            }
        }
        map
    }

    fn parse_endpoint(raw: &str) -> Option<(String, u16)> {
        let kv = parse_kv(raw);
        let enabled = kv
            .get("enabled")
            .is_some_and(|v| v.eq_ignore_ascii_case("yes"));
        if !enabled {
            return None;
        }
        let host = kv.get("server")?.trim().to_string();
        let port = kv.get("port")?.trim().parse::<u16>().ok()?;
        if host.is_empty() || port == 0 {
            return None;
        }
        Some((host, port))
    }

    pub fn read_system_proxy() -> Result<SystemProxyState, String> {
        let services = target_services();
        let Some(svc) = services.first() else {
            return Ok(SystemProxyState {
                proxy_enable: false,
                proxy_server: String::new(),
                proxy_override: String::new(),
                auto_config_url: String::new(),
                effective_mode: ProxyMode::Direct,
            });
        };

        let pac_raw = run_networksetup(&["-getautoproxyurl", svc]).unwrap_or_default();
        let pac_kv = parse_kv(&pac_raw);
        let pac_enabled = pac_kv
            .get("enabled")
            .is_some_and(|v| v.eq_ignore_ascii_case("yes"));
        let auto_config_url = if pac_enabled {
            pac_kv
                .get("url")
                .map(|s| s.trim().to_string())
                .filter(|s| s != "(null)")
                .unwrap_or_default()
        } else {
            String::new()
        };

        let bypass_raw = run_networksetup(&["-getproxybypassdomains", svc]).unwrap_or_default();
        let bypass_items: Vec<String> = bypass_raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("There aren't any"))
            .map(ToString::to_string)
            .collect();
        let proxy_override = bypass_items.join(";");

        if !auto_config_url.is_empty() {
            return Ok(SystemProxyState {
                proxy_enable: false,
                proxy_server: String::new(),
                proxy_override,
                auto_config_url,
                effective_mode: ProxyMode::Pac,
            });
        }

        let http = run_networksetup(&["-getwebproxy", svc])
            .ok()
            .and_then(|s| parse_endpoint(&s));
        let https = run_networksetup(&["-getsecurewebproxy", svc])
            .ok()
            .and_then(|s| parse_endpoint(&s));
        let socks = run_networksetup(&["-getsocksfirewallproxy", svc])
            .ok()
            .and_then(|s| parse_endpoint(&s));

        let proxy_server = match (&http, &https, &socks) {
            (Some(a), Some(b), Some(c)) if a == b && b == c => format!("{}:{}", a.0, a.1),
            (Some(a), Some(b), None) if a == b => format!("{}:{}", a.0, a.1),
            (Some(a), None, None) => format!("{}:{}", a.0, a.1),
            _ => {
                let mut parts = Vec::new();
                if let Some((h, p)) = &http {
                    parts.push(format!("http={}:{}", h, p));
                }
                if let Some((h, p)) = &https {
                    parts.push(format!("https={}:{}", h, p));
                }
                if let Some((h, p)) = &socks {
                    parts.push(format!("socks={}:{}", h, p));
                }
                parts.join(";")
            }
        };

        let proxy_enable = !proxy_server.is_empty();
        Ok(SystemProxyState {
            proxy_enable,
            proxy_server,
            proxy_override,
            auto_config_url: String::new(),
            effective_mode: if proxy_enable {
                ProxyMode::Manual
            } else {
                ProxyMode::Direct
            },
        })
    }

    pub fn apply_profile_to_system(profile: &ProxyProfile) -> Result<SystemProxyState, String> {
        let services = target_services();
        if services.is_empty() {
            return Err("未找到可用的 macOS 网络服务".to_string());
        }

        for svc in &services {
            match profile.mode {
                ProxyMode::Direct => {
                    let _ = run_networksetup(&["-setwebproxystate", svc, "off"]);
                    let _ = run_networksetup(&["-setsecurewebproxystate", svc, "off"]);
                    let _ = run_networksetup(&["-setsocksfirewallproxystate", svc, "off"]);
                    let _ = run_networksetup(&["-setautoproxystate", svc, "off"]);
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
                    let _ = run_networksetup(&["-setwebproxystate", svc, "off"]);
                    let _ = run_networksetup(&["-setsecurewebproxystate", svc, "off"]);
                    let _ = run_networksetup(&["-setsocksfirewallproxystate", svc, "off"]);
                    run_networksetup(&["-setautoproxyurl", svc, url])?;
                    run_networksetup(&["-setautoproxystate", svc, "on"])?;
                }
                ProxyMode::Manual => {
                    let cfg = profile
                        .manual
                        .as_ref()
                        .ok_or_else(|| "手动代理配置缺少详细参数".to_string())?;
                    let _ = format_proxy_server(cfg)?;
                    let _ = run_networksetup(&["-setautoproxystate", svc, "off"]);

                    if !cfg.per_protocol {
                        let host = sanitize_host(&cfg.host);
                        let port = cfg.port.to_string();
                        run_networksetup(&["-setwebproxy", svc, &host, &port])?;
                        run_networksetup(&["-setsecurewebproxy", svc, &host, &port])?;
                        run_networksetup(&["-setsocksfirewallproxy", svc, &host, &port])?;
                    } else {
                        let http_h = sanitize_host(&cfg.http_host);
                        if !http_h.is_empty() && cfg.http_port.is_some_and(|p| p > 0) {
                            let p = cfg.http_port.unwrap().to_string();
                            run_networksetup(&["-setwebproxy", svc, &http_h, &p])?;
                        } else {
                            let _ = run_networksetup(&["-setwebproxystate", svc, "off"]);
                        }
                        let https_h = sanitize_host(&cfg.https_host);
                        if !https_h.is_empty() && cfg.https_port.is_some_and(|p| p > 0) {
                            let p = cfg.https_port.unwrap().to_string();
                            run_networksetup(&["-setsecurewebproxy", svc, &https_h, &p])?;
                        } else {
                            let _ = run_networksetup(&["-setsecurewebproxystate", svc, "off"]);
                        }
                        let socks_h = sanitize_host(&cfg.socks_host);
                        if !socks_h.is_empty() && cfg.socks_port.is_some_and(|p| p > 0) {
                            let p = cfg.socks_port.unwrap().to_string();
                            run_networksetup(&["-setsocksfirewallproxy", svc, &socks_h, &p])?;
                        } else {
                            let _ = run_networksetup(&["-setsocksfirewallproxystate", svc, "off"]);
                        }
                    }

                    let mut domains: Vec<String> = cfg
                        .bypass_list
                        .split(|c| c == ';' || c == ',' || c == '\n' || c == '\r')
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("<local>"))
                        .map(ToString::to_string)
                        .collect();
                    if cfg.bypass_local {
                        for d in ["localhost", "127.0.0.1", "*.local"] {
                            if !domains.iter().any(|x| x.eq_ignore_ascii_case(d)) {
                                domains.push(d.to_string());
                            }
                        }
                    }
                    if domains.is_empty() {
                        let _ = run_networksetup(&["-setproxybypassdomains", svc, "Empty"]);
                    } else {
                        let mut args = vec!["-setproxybypassdomains", svc];
                        let refs: Vec<&str> = domains.iter().map(String::as_str).collect();
                        args.extend(refs);
                        let _ = run_networksetup(&args);
                    }
                }
            }
        }

        read_system_proxy()
    }
}

#[cfg(target_os = "macos")]
pub fn read_system_proxy() -> Result<SystemProxyState, String> {
    macos_proxy::read_system_proxy()
}

#[cfg(target_os = "macos")]
pub fn apply_profile_to_system(profile: &ProxyProfile) -> Result<SystemProxyState, String> {
    macos_proxy::apply_profile_to_system(profile)
}

#[cfg(target_os = "linux")]
mod linux_proxy {
    use super::*;
    use std::process::Command;

    enum Backend {
        Gnome,
        Kde(&'static str, &'static str),
        None,
    }

    fn cmd_exists(bin: &str) -> bool {
        Command::new("which")
            .arg(bin)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    fn detect_backend() -> Backend {
        if cmd_exists("gsettings") {
            let ok = Command::new("gsettings")
                .args(["list-schemas"])
                .output()
                .is_ok_and(|o| {
                    o.status.success()
                        && String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .any(|l| l.trim() == "org.gnome.system.proxy")
                });
            if ok {
                return Backend::Gnome;
            }
        }
        if cmd_exists("kwriteconfig6") && cmd_exists("kreadconfig6") {
            return Backend::Kde("kreadconfig6", "kwriteconfig6");
        }
        if cmd_exists("kwriteconfig5") && cmd_exists("kreadconfig5") {
            return Backend::Kde("kreadconfig5", "kwriteconfig5");
        }
        Backend::None
    }

    fn gsettings_get(schema: &str, key: &str) -> String {
        Command::new("gsettings")
            .args(["get", schema, key])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .trim_matches('\'')
                    .to_string()
            })
            .unwrap_or_default()
    }

    fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<(), String> {
        let out = Command::new("gsettings")
            .args(["set", schema, key, value])
            .output()
            .map_err(|e| format!("执行 gsettings 失败: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "gsettings set {} {} 失败: {}",
                schema,
                key,
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    fn parse_gsettings_ignore_hosts(raw: &str) -> String {
        let trimmed = raw.trim();
        let inner = trimmed
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(trimmed);
        inner
            .split(',')
            .map(|s| s.trim().trim_matches('\'').trim_matches('"'))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(";")
    }

    fn format_gsettings_ignore_hosts(bypass_list: &str, bypass_local: bool) -> String {
        let mut items: Vec<String> = bypass_list
            .split(|c| c == ';' || c == ',' || c == '\n' || c == '\r')
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("<local>"))
            .map(|s| format!("'{}'", s.replace('\'', "")))
            .collect();
        if bypass_local {
            for d in ["'localhost'", "'127.0.0.0/8'", "'::1'"] {
                if !items.iter().any(|x| x == d) {
                    items.push(d.to_string());
                }
            }
        }
        format!("[{}]", items.join(", "))
    }

    fn kread(bin: &str, key: &str) -> String {
        Command::new(bin)
            .args(["--file", "kioslaverc", "--group", "Proxy Settings", "--key", key])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    }

    fn kwrite(bin: &str, key: &str, val: &str) -> Result<(), String> {
        let out = Command::new(bin)
            .args([
                "--file",
                "kioslaverc",
                "--group",
                "Proxy Settings",
                "--key",
                key,
                val,
            ])
            .output()
            .map_err(|e| format!("执行 {} 失败: {}", bin, e))?;
        if !out.status.success() {
            return Err(format!(
                "{} 写入 {} 失败: {}",
                bin,
                key,
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    fn strip_scheme_host_port(raw: &str) -> Option<(String, u16)> {
        let cleaned = sanitize_host(raw);
        let (h, p_str) = cleaned.rsplit_once(':')?;
        let port = p_str.trim().parse::<u16>().ok()?;
        let host = h.trim();
        if host.is_empty() || port == 0 {
            return None;
        }
        Some((host.to_string(), port))
    }

    pub fn read_system_proxy() -> Result<SystemProxyState, String> {
        match detect_backend() {
            Backend::Gnome => {
                let mode = gsettings_get("org.gnome.system.proxy", "mode");
                let proxy_override = parse_gsettings_ignore_hosts(&gsettings_get(
                    "org.gnome.system.proxy",
                    "ignore-hosts",
                ));
                if mode == "auto" {
                    let url = gsettings_get("org.gnome.system.proxy", "autoconfig-url");
                    if !url.is_empty() {
                        return Ok(SystemProxyState {
                            proxy_enable: false,
                            proxy_server: String::new(),
                            proxy_override,
                            auto_config_url: url,
                            effective_mode: ProxyMode::Pac,
                        });
                    }
                }
                if mode == "manual" {
                    let read_proto = |sub: &str| -> Option<(String, u16)> {
                        let schema = format!("org.gnome.system.proxy.{}", sub);
                        let host = gsettings_get(&schema, "host");
                        let port = gsettings_get(&schema, "port").parse::<u16>().unwrap_or(0);
                        if host.is_empty() || port == 0 {
                            None
                        } else {
                            Some((host, port))
                        }
                    };
                    let http = read_proto("http");
                    let https = read_proto("https");
                    let socks = read_proto("socks");
                    let proxy_server = match (&http, &https, &socks) {
                        (Some(a), Some(b), Some(c)) if a == b && b == c => {
                            format!("{}:{}", a.0, a.1)
                        }
                        (Some(a), Some(b), None) if a == b => format!("{}:{}", a.0, a.1),
                        (Some(a), None, None) => format!("{}:{}", a.0, a.1),
                        _ => {
                            let mut parts = Vec::new();
                            if let Some((h, p)) = &http {
                                parts.push(format!("http={}:{}", h, p));
                            }
                            if let Some((h, p)) = &https {
                                parts.push(format!("https={}:{}", h, p));
                            }
                            if let Some((h, p)) = &socks {
                                parts.push(format!("socks={}:{}", h, p));
                            }
                            parts.join(";")
                        }
                    };
                    let proxy_enable = !proxy_server.is_empty();
                    return Ok(SystemProxyState {
                        proxy_enable,
                        proxy_server,
                        proxy_override,
                        auto_config_url: String::new(),
                        effective_mode: if proxy_enable {
                            ProxyMode::Manual
                        } else {
                            ProxyMode::Direct
                        },
                    });
                }
                Ok(SystemProxyState {
                    proxy_enable: false,
                    proxy_server: String::new(),
                    proxy_override,
                    auto_config_url: String::new(),
                    effective_mode: ProxyMode::Direct,
                })
            }
            Backend::Kde(kread_bin, _) => {
                let ptype = kread(kread_bin, "ProxyType");
                let proxy_override = kread(kread_bin, "NoProxyFor").replace(',', ";");
                if ptype == "2" {
                    let url = kread(kread_bin, "Proxy Config Script");
                    if !url.is_empty() {
                        return Ok(SystemProxyState {
                            proxy_enable: false,
                            proxy_server: String::new(),
                            proxy_override,
                            auto_config_url: url,
                            effective_mode: ProxyMode::Pac,
                        });
                    }
                }
                if ptype == "1" {
                    let http = strip_scheme_host_port(&kread(kread_bin, "httpProxy"));
                    let https = strip_scheme_host_port(&kread(kread_bin, "httpsProxy"));
                    let socks = strip_scheme_host_port(&kread(kread_bin, "socksProxy"));
                    let proxy_server = match (&http, &https, &socks) {
                        (Some(a), Some(b), Some(c)) if a == b && b == c => {
                            format!("{}:{}", a.0, a.1)
                        }
                        (Some(a), Some(b), None) if a == b => format!("{}:{}", a.0, a.1),
                        _ => {
                            let mut parts = Vec::new();
                            if let Some((h, p)) = &http {
                                parts.push(format!("http={}:{}", h, p));
                            }
                            if let Some((h, p)) = &https {
                                parts.push(format!("https={}:{}", h, p));
                            }
                            if let Some((h, p)) = &socks {
                                parts.push(format!("socks={}:{}", h, p));
                            }
                            parts.join(";")
                        }
                    };
                    let proxy_enable = !proxy_server.is_empty();
                    return Ok(SystemProxyState {
                        proxy_enable,
                        proxy_server,
                        proxy_override,
                        auto_config_url: String::new(),
                        effective_mode: if proxy_enable {
                            ProxyMode::Manual
                        } else {
                            ProxyMode::Direct
                        },
                    });
                }
                Ok(SystemProxyState {
                    proxy_enable: false,
                    proxy_server: String::new(),
                    proxy_override,
                    auto_config_url: String::new(),
                    effective_mode: ProxyMode::Direct,
                })
            }
            Backend::None => Ok(SystemProxyState {
                proxy_enable: false,
                proxy_server: String::new(),
                proxy_override: String::new(),
                auto_config_url: String::new(),
                effective_mode: ProxyMode::Direct,
            }),
        }
    }

    pub fn apply_profile_to_system(profile: &ProxyProfile) -> Result<SystemProxyState, String> {
        match detect_backend() {
            Backend::Gnome => {
                match profile.mode {
                    ProxyMode::Direct => {
                        gsettings_set("org.gnome.system.proxy", "mode", "none")?;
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
                        gsettings_set("org.gnome.system.proxy", "autoconfig-url", url)?;
                        gsettings_set("org.gnome.system.proxy", "mode", "auto")?;
                    }
                    ProxyMode::Manual => {
                        let cfg = profile
                            .manual
                            .as_ref()
                            .ok_or_else(|| "手动代理配置缺少详细参数".to_string())?;
                        let _ = format_proxy_server(cfg)?;
                        if !cfg.per_protocol {
                            let host = sanitize_host(&cfg.host);
                            let port = cfg.port.to_string();
                            for sub in ["http", "https", "socks"] {
                                let schema = format!("org.gnome.system.proxy.{}", sub);
                                gsettings_set(&schema, "host", &host)?;
                                gsettings_set(&schema, "port", &port)?;
                            }
                        } else {
                            let set_or_clear = |sub: &str, h: &str, p: Option<u16>| -> Result<(), String> {
                                let schema = format!("org.gnome.system.proxy.{}", sub);
                                let clean = sanitize_host(h);
                                if !clean.is_empty() && p.is_some_and(|v| v > 0) {
                                    gsettings_set(&schema, "host", &clean)?;
                                    gsettings_set(&schema, "port", &p.unwrap().to_string())?;
                                } else {
                                    gsettings_set(&schema, "host", "")?;
                                    gsettings_set(&schema, "port", "0")?;
                                }
                                Ok(())
                            };
                            set_or_clear("http", &cfg.http_host, cfg.http_port)?;
                            set_or_clear("https", &cfg.https_host, cfg.https_port)?;
                            set_or_clear("socks", &cfg.socks_host, cfg.socks_port)?;
                        }
                        let ignore =
                            format_gsettings_ignore_hosts(&cfg.bypass_list, cfg.bypass_local);
                        let _ = gsettings_set("org.gnome.system.proxy", "ignore-hosts", &ignore);
                        gsettings_set("org.gnome.system.proxy", "mode", "manual")?;
                    }
                }
                read_system_proxy()
            }
            Backend::Kde(_, kwrite_bin) => {
                match profile.mode {
                    ProxyMode::Direct => {
                        kwrite(kwrite_bin, "ProxyType", "0")?;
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
                        kwrite(kwrite_bin, "Proxy Config Script", url)?;
                        kwrite(kwrite_bin, "ProxyType", "2")?;
                    }
                    ProxyMode::Manual => {
                        let cfg = profile
                            .manual
                            .as_ref()
                            .ok_or_else(|| "手动代理配置缺少详细参数".to_string())?;
                        let _ = format_proxy_server(cfg)?;
                        if !cfg.per_protocol {
                            let host = sanitize_host(&cfg.host);
                            let http_url = format!("http://{}:{}", host, cfg.port);
                            let socks_url = format!("socks://{}:{}", host, cfg.port);
                            kwrite(kwrite_bin, "httpProxy", &http_url)?;
                            kwrite(kwrite_bin, "httpsProxy", &http_url)?;
                            kwrite(kwrite_bin, "socksProxy", &socks_url)?;
                        } else {
                            let http_h = sanitize_host(&cfg.http_host);
                            let http_url = if !http_h.is_empty() && cfg.http_port.is_some_and(|p| p > 0) {
                                format!("http://{}:{}", http_h, cfg.http_port.unwrap())
                            } else {
                                String::new()
                            };
                            let https_h = sanitize_host(&cfg.https_host);
                            let https_url = if !https_h.is_empty() && cfg.https_port.is_some_and(|p| p > 0) {
                                format!("http://{}:{}", https_h, cfg.https_port.unwrap())
                            } else {
                                String::new()
                            };
                            let socks_h = sanitize_host(&cfg.socks_host);
                            let socks_url = if !socks_h.is_empty() && cfg.socks_port.is_some_and(|p| p > 0) {
                                format!("socks://{}:{}", socks_h, cfg.socks_port.unwrap())
                            } else {
                                String::new()
                            };
                            kwrite(kwrite_bin, "httpProxy", &http_url)?;
                            kwrite(kwrite_bin, "httpsProxy", &https_url)?;
                            kwrite(kwrite_bin, "socksProxy", &socks_url)?;
                        }
                        let no_proxy = format_proxy_override(&cfg.bypass_list, cfg.bypass_local)
                            .replace(';', ",");
                        let _ = kwrite(kwrite_bin, "NoProxyFor", &no_proxy);
                        kwrite(kwrite_bin, "ProxyType", "1")?;
                    }
                }
                read_system_proxy()
            }
            Backend::None => {
                if profile.mode == ProxyMode::Direct {
                    read_system_proxy()
                } else {
                    Err("当前 Linux 桌面未检测到 GNOME (gsettings) 或 KDE (kwriteconfig) 系统代理服务，环境变量仍可同步使用".to_string())
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub fn read_system_proxy() -> Result<SystemProxyState, String> {
    linux_proxy::read_system_proxy()
}

#[cfg(target_os = "linux")]
pub fn apply_profile_to_system(profile: &ProxyProfile) -> Result<SystemProxyState, String> {
    linux_proxy::apply_profile_to_system(profile)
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
