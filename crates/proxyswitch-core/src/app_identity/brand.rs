use super::*;
pub fn is_generic_core_name(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    matches!(
        stem,
        "flclashcore"
            | "flclash_core"
            | "flclash-core"
            | "flclashhelperservice"
            | "mihomo"
            | "mihomo-alpha"
            | "mihomo-core"
            | "verge-mihomo"
            | "verge-mihomo-alpha"
            | "clash-meta"
            | "clash.meta"
            | "clash-core"
            | "clash"
            | "xray"
            | "v2ray"
            | "sing-box"
            | "singbox"
            | "hysteria"
            | "tuic"
            | "gost"
            | "ss-local"
            | "trojan"
            | "core"
            | "proxy"
            | "service"
            | "daemon"
            | "client"
            | "app"
            | "main"
            | "helper"
            | "flutter"
            | "electron"
    )
}

pub(super) fn is_version_like_dir(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let has_digit = stripped.chars().any(|c| c.is_ascii_digit());
    let has_dot = stripped.contains('.');
    has_digit
        && has_dot
        && stripped
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub(super) fn is_system_or_generic_dir(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if lower.ends_with(':') || lower.ends_with(":\\") {
        return true;
    }
    if is_version_like_dir(name) || is_generic_core_name(name) {
        return true;
    }
    if matches!(
        lower.as_str(),
        "bin"
            | "core"
            | "cores"
            | "resources"
            | "resource"
            | "data"
            | "app"
            | "apps"
            | "x64"
            | "x86"
            | "amd64"
            | "win64"
            | "win32"
            | "release"
            | "dist"
            | "sidecar"
            | "service"
            | "services"
            | "runtime"
            | "lib"
            | "libs"
            | "current"
            | "latest"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "users"
            | "appdata"
            | "local"
            | "roaming"
            | "programs"
            | "temp"
            | "tmp"
            | "windows"
            | "system32"
            | "syswow64"
            | "desktop"
            | "downloads"
            | "documents"
            | "tools"
            | "software"
            | "portable"
            | "applications"
            | "contents"
            | "macos"
            | "opt"
            | "usr"
            | "home"
            | "share"
    ) {
        return true;
    }
    if let Ok(username) = std::env::var("USERNAME") {
        if !username.trim().is_empty() && lower == username.trim().to_ascii_lowercase() {
            return true;
        }
    }
    false
}

pub fn extract_install_dir_name(exe_path: &str) -> Option<String> {
    let parts: Vec<&str> = exe_path
        .trim()
        .split(|c| c == '/' || c == '\\')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() <= 1 {
        return None;
    }
    for &raw_name in parts[..parts.len() - 1].iter().rev().take(5) {
        let name = raw_name
            .strip_suffix(".app")
            .or_else(|| raw_name.strip_suffix(".App"))
            .unwrap_or(raw_name)
            .trim();
        if !is_system_or_generic_dir(name) {
            return Some(name.to_string());
        }
    }
    None
}

fn known_friendly_client(needle_text: &str) -> Option<(&'static str, &'static str)> {
    let lower = needle_text.to_ascii_lowercase();
    const KNOWN: &[(&str, &str, &str)] = &[
        ("clash verge", "Clash Verge", "#6366f1"),
        ("clash-verge", "Clash Verge", "#6366f1"),
        ("mihomo party", "Mihomo Party", "#0ea5e9"),
        ("mihomo-party", "Mihomo Party", "#0ea5e9"),
        ("clash party", "Clash Party", "#0ea5e9"),
        ("clash-party", "Clash Party", "#0ea5e9"),
        ("clash nyanpasu", "Clash Nyanpasu", "#ec4899"),
        ("clash-nyanpasu", "Clash Nyanpasu", "#ec4899"),
        ("clash for windows", "Clash for Windows", "#0ea5e9"),
        ("flclash", "FlClash", "#0ea5e9"),
        ("sparkle", "Sparkle", "#6366f1"),
        ("v2rayn", "v2rayN", "#10b981"),
        ("hiddify", "Hiddify", "#10b981"),
        ("nekoray", "NekoRay", "#10b981"),
        ("nekobox", "NekoBox", "#10b981"),
        ("karing", "Karing", "#6366f1"),
        ("letsvpn", "LetsVPN", "#0ea5e9"),
        ("quickq", "QuickQ", "#0ea5e9"),
        ("shadowsocks", "Shadowsocks", "#0ea5e9"),
        ("ss-local", "Shadowsocks", "#0ea5e9"),
        ("fiddler", "Fiddler", "#f59e0b"),
        ("charles", "Charles", "#f59e0b"),
        ("whistle", "Whistle", "#f59e0b"),
        ("mitm", "mitmproxy", "#f59e0b"),
        ("privoxy", "Privoxy", "#f59e0b"),
        ("sing-box", "sing-box", "#10b981"),
        ("xray", "Xray / v2rayN", "#10b981"),
        ("v2ray", "V2Ray", "#10b981"),
        ("mihomo", "Clash / Mihomo", "#0ea5e9"),
        ("clash", "Clash", "#0ea5e9"),
    ];
    for (needle, label, color) in KNOWN {
        if lower.contains(needle) {
            return Some((label, color));
        }
    }
    None
}

fn deterministic_brand_color(app_name: &str) -> String {
    const PALETTE: &[&str] = &["#0ea5e9", "#6366f1", "#10b981", "#f59e0b", "#ec4899"];
    let mut hash: u32 = 2166136261;
    for b in app_name.trim().to_ascii_lowercase().as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    PALETTE[(hash as usize) % PALETTE.len()].to_string()
}

fn is_usable_oem_label(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 40 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "flclash"
        || lower.starts_with("microsoft")
        || lower.starts_with("windows")
        || is_generic_core_name(trimmed)
        || is_system_or_generic_dir(trimmed)
    {
        return false;
    }
    true
}

/// Pure software-identity resolver (separated from Win32 calls for thorough unit testing).
pub fn resolve_software_identity(
    host_proc_name: &str,
    host_exe_path: Option<&str>,
    core_proc_name: &str,
    core_exe_path: Option<&str>,
    pe_product: Option<&str>,
    pe_description: Option<&str>,
    window_title: Option<&str>,
) -> (String, String, String) {
    let host_stem = Path::new(host_proc_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(host_proc_name)
        .trim();
    let host_lower = host_stem.to_ascii_lowercase();

    let install_dir = host_exe_path
        .and_then(extract_install_dir_name)
        .or_else(|| core_exe_path.and_then(extract_install_dir_name));

    let app_name = if !host_stem.is_empty()
        && !is_core_or_helper_process(host_stem)
        && host_lower != "flclash"
    {
        if let Some((friendly, _)) = known_friendly_client(host_stem) {
            friendly.to_string()
        } else if let Some(prod) = pe_product.map(str::trim).filter(|p| is_usable_oem_label(p)) {
            prod.to_string()
        } else {
            host_stem.to_string()
        }
    } else {
        // Host is either "FlClash.exe" or a generic/core binary (e.g. "FlClashCore.exe", "wandacloudCore.exe")
        let oem_signal = window_title
            .map(str::trim)
            .filter(|t| is_usable_oem_label(t))
            .map(str::to_string)
            .or_else(|| {
                pe_product
                    .map(str::trim)
                    .filter(|p| is_usable_oem_label(p))
                    .map(str::to_string)
            })
            .or_else(|| {
                install_dir
                    .as_deref()
                    .map(str::trim)
                    .filter(|d| is_usable_oem_label(d))
                    .map(str::to_string)
            })
            .or_else(|| {
                pe_description
                    .map(str::trim)
                    .filter(|d| is_usable_oem_label(d))
                    .map(str::to_string)
            });

        if let Some(oem) = oem_signal {
            oem
        } else {
            let combined = format!(
                "{} {} {} {}",
                host_proc_name,
                host_exe_path.unwrap_or_default(),
                core_proc_name,
                core_exe_path.unwrap_or_default()
            );
            if let Some((friendly, _)) = known_friendly_client(&combined) {
                friendly.to_string()
            } else if !host_stem.is_empty() {
                if is_core_or_helper_process(host_stem) {
                    let stripped = strip_core_suffix(host_stem);
                    if stripped.is_empty() {
                        host_stem.to_string()
                    } else {
                        stripped
                    }
                } else {
                    host_stem.to_string()
                }
            } else {
                "本地代理".to_string()
            }
        }
    };

    let color = known_friendly_client(&app_name)
        .map(|(_, c)| c.to_string())
        .unwrap_or_else(|| deterministic_brand_color(&app_name));

    let effective_key_path = host_exe_path.or(core_exe_path);
    let app_key = make_app_key(effective_key_path, &app_name);

    (app_key, app_name, color)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_flclash_vs_ttcloud_sharing_flclashcore() {
        let (_, name_fl, _) = resolve_software_identity(
            "FlClash.exe",
            Some(r"C:\Program Files\FlClash\FlClash.exe"),
            "FlClashCore.exe",
            Some(r"C:\Program Files\FlClash\FlClashCore.exe"),
            Some("FlClash"),
            Some("FlClash"),
            Some("FlClash"),
        );
        assert_eq!(name_fl, "FlClash");

        let (key_tt, name_tt, _) = resolve_software_identity(
            "TTCLOUD.exe",
            Some(r"C:\Program Files\TTCLOUD\TTCLOUD.exe"),
            "FlClashCore.exe",
            Some(r"C:\Program Files\TTCLOUD\FlClashCore.exe"),
            Some("TTCLOUD"),
            Some("TTCLOUD Client"),
            Some("TTCLOUD"),
        );
        assert_eq!(name_tt, "TTCLOUD");
        assert!(key_tt.ends_with(r"ttcloud\ttcloud.exe"));
    }

    #[test]
    fn resolves_oem_rebrand_even_when_exe_not_renamed() {
        // Case 1: Parent GUI is still named FlClash.exe, but installed under TTCLOUD\ with PE/window title TTCLOUD
        let (_, name_oem, _) = resolve_software_identity(
            "FlClash.exe",
            Some(r"C:\Program Files\TTCLOUD\FlClash.exe"),
            "FlClashCore.exe",
            Some(r"C:\Program Files\TTCLOUD\FlClashCore.exe"),
            Some("FlClash"),
            None,
            None,
        );
        assert_eq!(name_oem, "TTCLOUD");

        // Case 2: No parent GUI found, core binary inside D:\Tools\TTCLOUD\core\FlClashCore.exe
        let (_, name_core_dir, _) = resolve_software_identity(
            "FlClashCore.exe",
            Some(r"D:\Tools\TTCLOUD\core\FlClashCore.exe"),
            "FlClashCore.exe",
            Some(r"D:\Tools\TTCLOUD\core\FlClashCore.exe"),
            None,
            None,
            None,
        );
        assert_eq!(name_core_dir, "TTCLOUD");
    }

    #[test]
    fn extracts_install_dir_skipping_generic_subdirs() {
        assert_eq!(
            extract_install_dir_name(r"D:\Tools\TTCLOUD\resources\core\v1.2.3\FlClashCore.exe")
                .as_deref(),
            Some("TTCLOUD")
        );
        assert_eq!(
            extract_install_dir_name(r"C:\Program Files\TTCLOUD\FlClashCore.exe").as_deref(),
            Some("TTCLOUD")
        );
    }
}
