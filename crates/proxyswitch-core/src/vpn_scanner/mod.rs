use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use uuid::Uuid;

use crate::app_identity::{
    extract_install_dir_name, normalize_app_key, resolve_process_app, snapshot_processes,
    ProcessEntry, ResolvedAppInfo,
};
use crate::models::{
    AppIdentity, DiscoveredVpn, ManualProxyConfig, ProxyMode, ProxyProfile, ProxyProtocolKind,
    ScanReport, ScanSource, DEFAULT_BYPASS_LIST,
};
use crate::proxy_win::canonical_server_for_profile;

mod assemble;
mod config_files;
mod listeners;
mod probe;
mod profiles;
use assemble::assemble_discovered_vpns;
use config_files::scan_installed_configs;
pub use listeners::is_known_non_proxy_app;
use listeners::{
    enumerate_local_listeners, is_known_http_proxy_tool, should_probe_listener, should_skip_listener,
};
use probe::probe_proxy_protocol;
use profiles::{build_manual_profile, resolve_ports_and_protocol};
#[derive(Debug, Clone)]
struct ListeningPort {
    pid: u32,
    port: u16,
    process_name: String,
    exe_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbedPortKind {
    Mixed,
    Http,
    Socks5,
}

#[derive(Debug, Clone)]
struct ConfigCandidate {
    client_name: String,
    detail: String,
    color: String,
    mixed_port: Option<u16>,
    http_port: Option<u16>,
    socks_port: Option<u16>,
}

fn format_core_detail(app_name: &str, core_name: &str) -> String {
    let stem = Path::new(core_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(core_name)
        .trim();
    if !stem.is_empty() && stem.eq_ignore_ascii_case(app_name.trim()) {
        format!("进程 {}", core_name)
    } else {
        format!("内核 {}", core_name)
    }
}

pub type Owners = HashMap<u16, ResolvedAppInfo>;

pub fn snapshot_local_port_owners() -> Owners {
    let (mut listeners, processes) = enumerate_local_listeners();
    listeners.retain(|l| !should_skip_listener(l));
    resolve_owners(&listeners, &processes).0
}

// Preserve the first owner per port for compatibility. Keep the PID map for
// protocol results when IPv4 and IPv6 share a number but have different owners.
fn resolve_owners(
    listeners: &[ListeningPort],
    processes: &HashMap<u32, ProcessEntry>,
) -> (Owners, HashMap<u32, ResolvedAppInfo>) {
    map_owners(listeners, |listener| {
        resolve_process_app(
            listener.pid,
            &listener.process_name,
            listener.exe_path.clone(),
            processes,
        )
    })
}

fn map_owners(
    listeners: &[ListeningPort],
    mut resolve: impl FnMut(&ListeningPort) -> ResolvedAppInfo,
) -> (Owners, HashMap<u32, ResolvedAppInfo>) {
    let mut pid_cache: HashMap<u32, ResolvedAppInfo> = HashMap::new();
    let mut port_map: HashMap<u16, ResolvedAppInfo> = HashMap::new();

    for listener in listeners {
        let info = pid_cache
            .entry(listener.pid)
            .or_insert_with(|| resolve(listener))
            .clone();
        port_map.entry(listener.port).or_insert(info);
    }

    (port_map, pid_cache)
}

pub fn scan_vpns(existing_profiles: &[ProxyProfile], include_configs: bool) -> ScanReport {
    scan_vpns_with_owners(existing_profiles, include_configs).0
}

pub fn scan_vpns_with_owners(
    existing_profiles: &[ProxyProfile],
    include_configs: bool,
) -> (ScanReport, Owners) {
    let (listeners, processes) = enumerate_local_listeners();
    let owned_listeners: Vec<ListeningPort> = listeners
        .into_iter()
        .filter(|l| !should_skip_listener(l))
        .collect();
    let (owners, by_pid) = resolve_owners(&owned_listeners, &processes);
    // Two-stage gate: keep read-only ownership above, but only actively probe
    // ports belonging to plausible proxy processes so OAuth callbacks survive.
    let candidates: Vec<ListeningPort> = owned_listeners
        .into_iter()
        .filter(|l| should_probe_listener(l, existing_profiles))
        .collect();
    let scanned_listening_ports = candidates.len();

    let probed: Vec<(ListeningPort, ProbedPortKind)> = std::thread::scope(|scope| {
        let handles: Vec<_> = candidates
            .into_iter()
            .map(|listener| {
                scope.spawn(move || {
                    let combined = format!(
                        "{} {}",
                        listener.process_name,
                        listener.exe_path.as_deref().unwrap_or_default()
                    );
                    let known_http_tool = is_known_http_proxy_tool(&combined);
                    probe_proxy_protocol(listener.port, known_http_tool)
                        .map(|kind| (listener, kind))
                })
            })
            .collect();

        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    });

    let mut running_groups: BTreeMap<u32, (ResolvedAppInfo, Vec<(u16, ProbedPortKind)>)> =
        BTreeMap::new();
    for (listener, kind) in probed {
        let pid = listener.pid;
        let port = listener.port;
        running_groups
            .entry(pid)
            .or_insert_with(|| (by_pid[&pid].clone(), Vec::new()))
            .1
            .push((port, kind));
    }

    let (config_candidates, scanned_config_files) = if include_configs {
        scan_installed_configs()
    } else {
        (Vec::new(), 0)
    };

    let items = assemble_discovered_vpns(running_groups, config_candidates, existing_profiles);

    (
        ScanReport {
            items,
            scanned_listening_ports,
            scanned_config_files,
        },
        owners,
    )
}

#[test]
fn resolve_once_per_pid_even_with_shared_ipv4_ipv6_ports() {
    let candidates = [(10, 7890), (10, 7891), (11, 7890)].map(|(pid, port)| ListeningPort {
        pid,
        port,
        process_name: String::new(),
        exe_path: None,
    });
    let mut calls = 0;
    let (owners, by_pid) = map_owners(&candidates, |l| {
        calls += 1;
        ResolvedAppInfo {
            pid: l.pid,
            app_key: l.pid.to_string(),
            app_name: String::new(),
            core_name: String::new(),
            color: String::new(),
            host_exe_path: None,
            icon_data_url: None,
        }
    });
    assert_eq!(calls, 2);
    assert_eq!(owners[&7890].pid, 10);
    assert_eq!(owners[&7891].pid, 10);
    assert_eq!(by_pid[&11].pid, 11);
}
