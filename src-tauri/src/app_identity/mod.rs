use std::collections::{HashMap, HashSet};
#[cfg(target_os = "windows")]
use std::ffi::c_void;
use std::path::Path;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::sync::{Mutex, OnceLock};

use base64::Engine;

use crate::models::AppIdentity;

#[derive(Debug, Clone)]
pub struct ProcessEntry {
    pub parent_pid: u32,
    pub process_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedAppInfo {
    pub app_key: String,
    pub app_name: String,
    pub core_name: String,
    pub host_exe_path: Option<String>,
    pub color: String,
    pub icon_data_url: Option<String>,
    pub pid: u32,
}

impl ResolvedAppInfo {
    pub fn to_app_identity(&self) -> AppIdentity {
        AppIdentity {
            app_key: self.app_key.clone(),
            app_name: self.app_name.clone(),
            core_name: self.core_name.clone(),
            exe_path: self.host_exe_path.clone(),
        }
    }

    pub fn matches_identity(&self, id: &AppIdentity) -> bool {
        identities_match(&self.app_key, &self.app_name, id)
    }
}

pub fn identities_match(key: &str, name: &str, other: &AppIdentity) -> bool {
    let left = normalize_app_key(key);
    let right = normalize_app_key(&other.app_key);
    (!left.is_empty() && left == right)
        || ((left.starts_with("name:") || right.starts_with("name:"))
            && !name.trim().is_empty()
            && name.trim().eq_ignore_ascii_case(other.app_name.trim()))
}

pub fn profile_matches_app_identity(
    profile: &crate::models::ProxyProfile,
    candidate: &AppIdentity,
) -> bool {
    match &profile.app_identity {
        Some(existing) => identities_match(&existing.app_key, &existing.app_name, candidate),
        None => profile
            .name
            .trim()
            .eq_ignore_ascii_case(candidate.app_name.trim()),
    }
}

pub fn normalize_app_key(raw: &str) -> String {
    raw.trim().replace('/', "\\").to_ascii_lowercase()
}

pub fn make_app_key(host_exe_path: Option<&str>, app_name: &str) -> String {
    if let Some(path) = host_exe_path.map(str::trim).filter(|s| !s.is_empty()) {
        normalize_app_key(path)
    } else {
        format!("name:{}", app_name.trim().to_ascii_lowercase())
    }
}

mod brand;
mod cache;
mod icon;
mod metadata;
mod process_rules;
mod process_tree;

pub use brand::extract_install_dir_name;
use brand::{is_generic_core_name, resolve_software_identity};
#[cfg(any(target_os = "windows", target_os = "macos"))]
use cache::FileCache;
pub use icon::extract_icon_data_url;
use metadata::{find_window_title_for_pid, read_pe_version_strings};
pub use process_rules::is_non_vpn_parent_process;
use process_rules::*;
use process_tree::find_host_process;
pub use process_tree::{query_process_exe_path, snapshot_processes};

#[test]
fn path_keys_take_precedence_over_identical_names() {
    let id = AppIdentity {
        app_key: "D:/One/Gui.exe".into(),
        app_name: "Client".into(),
        core_name: String::new(),
        exe_path: None,
    };
    assert!(identities_match(r"d:\one\gui.exe", "ignored", &id));
    assert!(identities_match("name:client", " CLIENT ", &id));
    assert!(!identities_match("d:/two/gui.exe", "Client", &id));
}
#[cfg(target_os = "windows")]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Resolve the full software identity (host GUI app, core binary, PE metadata, window title, icon)
/// for a running process PID that owns a local proxy port.
pub fn resolve_process_app(
    listening_pid: u32,
    listening_process_name: &str,
    listening_exe_path: Option<String>,
    processes: &HashMap<u32, ProcessEntry>,
) -> ResolvedAppInfo {
    let core_name = if listening_process_name.trim().is_empty() {
        listening_exe_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string()
    } else {
        listening_process_name.to_string()
    };

    let (host_pid, host_name, host_exe_path) = find_host_process(
        listening_pid,
        &core_name,
        listening_exe_path.clone(),
        processes,
    );

    let (pe_product, pe_description) = host_exe_path
        .as_deref()
        .map(read_pe_version_strings)
        .unwrap_or((None, None));

    let window_title = find_window_title_for_pid(host_pid);

    let (app_key, app_name, color) = resolve_software_identity(
        &host_name,
        host_exe_path.as_deref(),
        &core_name,
        listening_exe_path.as_deref(),
        pe_product.as_deref(),
        pe_description.as_deref(),
        window_title.as_deref(),
    );

    let icon_data_url = host_exe_path
        .as_deref()
        .and_then(extract_icon_data_url)
        .or_else(|| {
            listening_exe_path
                .as_deref()
                .and_then(extract_icon_data_url)
        });

    ResolvedAppInfo {
        app_key,
        app_name,
        core_name,
        host_exe_path: host_exe_path.or(listening_exe_path),
        color,
        icon_data_url,
        pid: listening_pid,
    }
}
