use super::brand::{is_system_or_generic_dir, is_version_like_dir};
use super::*;
pub fn is_non_vpn_parent_process(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    let lower = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower)
        .trim();
    matches!(
        lower,
        "explorer.exe"
            | "services.exe"
            | "svchost.exe"
            | "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "conhost.exe"
            | "openconsole.exe"
            | "windowsterminal.exe"
            | "wininit.exe"
            | "winlogon.exe"
            | "userinit.exe"
            | "taskhostw.exe"
            | "sihost.exe"
            | "runtimebroker.exe"
            | "applicationframehost.exe"
            | "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "shellexperiencehost.exe"
            | "dllhost.exe"
            | "msiexec.exe"
            | "system"
            | "idle"
            | "wmiprvse.exe"
            | "proxyswitch.exe"
            // Common desktop organizers, folder managers, and app launchers
            | "arke.exe"
            | "listary.exe"
            | "utools.exe"
            | "flow.launcher.exe"
            | "powertoys.powerlauncher.exe"
            | "powertoys.exe"
            | "everything.exe"
            | "files.exe"
            | "totalcmd.exe"
            | "totalcmd64.exe"
            | "dopus.exe"
            | "xyplorer.exe"
            | "q-dir.exe"
            | "onecommander.exe"
            | "quicker.exe"
            | "wox.exe"
            | "launchy.exe"
            | "fences.exe"
            | "desktopmgr.exe"
            | "desktopmgr64.exe"
            | "coodesker.exe"
            | "bitdock.exe"
            | "mydock.exe"
            | "mydockfinder.exe"
            | "nexus.exe"
            | "steam.exe"
            | "wechat.exe"
            | "weixin.exe"
            | "qq.exe"
            | "dingtalk.exe"
            | "feishu.exe"
            | "code.exe"
            | "antigravity.exe"
    )
}

pub fn is_core_or_helper_process(proc_name: &str) -> bool {
    if is_generic_core_name(proc_name) {
        return true;
    }
    let lower = proc_name.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    if stem.is_empty() {
        return false;
    }
    const SUFFIXES: &[&str] = &[
        "helperservice",
        "helper",
        "service",
        "daemon",
        "sidecar",
        "core",
        "cli",
    ];
    if SUFFIXES
        .iter()
        .any(|sfx| stem.len() > sfx.len() && stem.ends_with(sfx))
    {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "mihomo",
        "xray",
        "v2ray-core",
        "sing-box",
        "singbox",
        "clash-meta",
        "clash-win",
        "verge-mihomo",
    ];
    PREFIXES.iter().any(|pfx| stem.starts_with(pfx))
}

fn is_generic_intermediate_subdir(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if is_version_like_dir(name) {
        return true;
    }
    matches!(
        lower.as_str(),
        "bin"
            | "core"
            | "cores"
            | "gui"
            | "resources"
            | "resource"
            | "static"
            | "files"
            | "win"
            | "windows"
            | "win64"
            | "win32"
            | "x64"
            | "x86"
            | "amd64"
            | "arm64"
            | "data"
            | "app"
            | "apps"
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
            | "xray"
            | "v2ray"
            | "mihomo"
            | "sing-box"
            | "singbox"
            | "clash"
            | "helper"
            | "helpers"
    )
}

fn normalize_dir_components(exe_path: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = exe_path
        .trim()
        .split(|c| c == '/' || c == '\\')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() <= 1 {
        return None;
    }
    let comps: Vec<String> = parts[..parts.len() - 1]
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    if comps.is_empty() {
        None
    } else {
        Some(comps)
    }
}

pub fn paths_share_app_root(path_a: &str, path_b: &str) -> bool {
    let Some(comps_a) = normalize_dir_components(path_a) else {
        return false;
    };
    let Some(comps_b) = normalize_dir_components(path_b) else {
        return false;
    };

    if comps_a == comps_b {
        return comps_a.len() >= 2
            && comps_a
                .last()
                .is_some_and(|last| !is_system_or_generic_dir(last));
    }

    let common_len = comps_a
        .iter()
        .zip(comps_b.iter())
        .take_while(|(a, b)| a == b)
        .count();

    if common_len < 2 {
        return false;
    }

    let lca_name = &comps_a[common_len - 1];
    if is_system_or_generic_dir(lca_name) {
        return false;
    }

    let rem_a = &comps_a[common_len..];
    let rem_b = &comps_b[common_len..];
    if rem_a.len() > 5 || rem_b.len() > 5 {
        return false;
    }

    rem_a.iter().all(|c| is_generic_intermediate_subdir(c))
        && rem_b.iter().all(|c| is_generic_intermediate_subdir(c))
}

pub(super) fn strip_core_suffix(stem: &str) -> String {
    let trimmed = stem.trim();
    let lower = trimmed.to_ascii_lowercase();
    const SUFFIXES: &[&str] = &[
        "helperservice",
        "helper",
        "service",
        "daemon",
        "sidecar",
        "core",
        "cli",
    ];
    for sfx in SUFFIXES {
        if lower.len() > sfx.len() && lower.ends_with(sfx) {
            let cut = trimmed.len() - sfx.len();
            let base = trimmed[..cut].trim_end_matches(|c| c == '-' || c == '_' || c == ' ');
            if !base.is_empty() {
                return base.to_string();
            }
        }
    }
    trimmed.to_string()
}

pub(super) fn is_known_vpn_gui_name(proc_name: &str) -> bool {
    let lower = proc_name.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    const KNOWN_GUI: &[&str] = &[
        "clash-verge",
        "clash verge",
        "flclash",
        "mihomo-party",
        "mihomo party",
        "clash-party",
        "clash-nyanpasu",
        "clash for windows",
        "v2rayn",
        "hiddify",
        "nekoray",
        "nekobox",
        "karing",
        "sparkle",
        "letsvpn",
        "quickq",
        "wandacloud",
        "wandayun",
        "ttcloud",
    ];
    KNOWN_GUI.iter().any(|k| stem.contains(k))
}

pub(super) fn processes_share_brand_token(core_name: &str, parent_name: &str) -> bool {
    let core_stem = Path::new(core_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(core_name)
        .trim();
    let parent_stem = Path::new(parent_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(parent_name)
        .trim()
        .to_ascii_lowercase();
    if parent_stem.is_empty() {
        return false;
    }

    let cleaned = strip_core_suffix(core_stem).to_ascii_lowercase();
    if cleaned.len() >= 3
        && !is_generic_core_name(&cleaned)
        && (parent_stem.contains(&cleaned) || cleaned.contains(&parent_stem))
    {
        return true;
    }

    for token in cleaned.split(|c: char| !c.is_ascii_alphanumeric()) {
        if token.len() >= 4 && !is_generic_core_name(token) && parent_stem.contains(token) {
            return true;
        }
    }
    false
}
