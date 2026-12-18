use crate::{
    app_identity::{identities_match, is_non_vpn_parent_process, ResolvedAppInfo},
    config_store::save_config,
    env_win::sync_env_with_system,
    models::{
        self, AppConfig, AppSnapshot, PortProbeStatus, ProxyMode, ProxyProfile, ProxyProtocolKind,
        RunningVpnInfo, ScanReport,
    },
    port_check::probe_all_profiles_with_owners,
    proxy_win::{
        apply_profile_to_system, canonical_server_for_profile, find_matching_profile,
        is_loopback_host, read_system_proxy,
    },
    runtime::{resolve_active_proxy_owner, snapshot_from_probes},
    vpn_scanner, AppRuntimeState,
};
use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
    sync::Mutex,
};
use uuid::Uuid;
fn infer_profile_protocol(profile: &ProxyProfile) -> ProxyProtocolKind {
    let Some(m) = profile.manual.as_ref() else {
        return ProxyProtocolKind::Mixed;
    };
    if !m.per_protocol {
        return ProxyProtocolKind::Mixed;
    }
    match (m.http_port, m.socks_port) {
        (Some(_), Some(_)) => ProxyProtocolKind::HttpAndSocks,
        (Some(_), None) => ProxyProtocolKind::Http,
        (None, Some(_)) => ProxyProtocolKind::Socks5,
        (None, None) => ProxyProtocolKind::Mixed,
    }
}

/// Decide which profile Simple Mode should switch to, or `None` to keep steady.
fn choose_simple_mode_target(
    online_profile_ids: &[String],
    current_matched_profile_id: Option<&str>,
    current_system_mode: ProxyMode,
    last_applied_profile_id: Option<&str>,
) -> Option<String> {
    if online_profile_ids.is_empty() {
        return if current_system_mode != ProxyMode::Direct {
            Some("direct".to_string())
        } else {
            None
        };
    }

    if current_system_mode == ProxyMode::Manual {
        if let Some(curr_id) = current_matched_profile_id {
            if online_profile_ids.iter().any(|id| id == curr_id) {
                return None;
            }
        }
    }

    if let Some(last_id) = last_applied_profile_id {
        if online_profile_ids.iter().any(|id| id == last_id) {
            return Some(last_id.to_string());
        }
    }

    online_profile_ids.first().cloned()
}

fn resolve_running_vpns_from_scan(
    config: &mut AppConfig,
    report: ScanReport,
    port_owners: &HashMap<u16, ResolvedAppInfo>,
) -> (Vec<RunningVpnInfo>, bool, Vec<models::ProfileStatus>) {
    let mut config_dirty = false;
    let mut running_candidates: Vec<_> = report.items.into_iter().filter(|i| i.running).collect();
    // Prefer HTTP-capable proxies over SOCKS5-only proxies when choosing automatically.
    running_candidates.sort_by_key(|item| {
        if item.protocol == ProxyProtocolKind::Socks5 {
            1u8
        } else {
            0u8
        }
    });

    let mut running_vpns: Vec<RunningVpnInfo> = Vec::new();
    let mut claimed_local_ports: BTreeSet<u16> = BTreeSet::new();

    for item in running_candidates {
        let cand_server = canonical_server_for_profile(&item.suggested_profile);
        let cand_identity = item.suggested_profile.app_identity.as_ref();

        // 1. Exact software match on same server (canonical_server + app_identity)
        let exact_match = cand_server.as_deref().and_then(|srv| {
            config
                .profiles
                .iter()
                .find(|p| {
                    !p.builtin_direct
                        && canonical_server_for_profile(p).as_deref() == Some(srv)
                        && p.app_identity.as_ref().is_some_and(|ex_id| {
                            cand_identity.is_some_and(|cid| {
                                identities_match(&ex_id.app_key, &ex_id.app_name, cid)
                            })
                        })
                })
                .cloned()
        });

        let resolved_profile = if let Some(existing) = exact_match {
            existing
        } else if let Some(idx) = cand_server.as_deref().and_then(|srv| {
            // 2. Legacy unbound profile with same server and matching app name -> backfill identity
            config.profiles.iter().position(|p| {
                !p.builtin_direct
                    && p.app_identity.is_none()
                    && canonical_server_for_profile(p).as_deref() == Some(srv)
                    && p.name.trim().eq_ignore_ascii_case(item.app_name.trim())
            })
        }) {
            config.profiles[idx].app_identity = item.suggested_profile.app_identity.clone();
            if config.profiles[idx].description.trim().is_empty() {
                config.profiles[idx].description = item.detail.clone();
            }
            config_dirty = true;
            config.profiles[idx].clone()
        } else if let Some(idx) = cand_server.as_deref().and_then(|srv| {
            // 2b. Auto-heal stale launcher-bound preset (e.g. previously misidentified as Arke.exe)
            config.profiles.iter().position(|p| {
                if p.builtin_direct || canonical_server_for_profile(p).as_deref() != Some(srv) {
                    return false;
                }
                let Some(ex_id) = p.app_identity.as_ref() else {
                    return false;
                };
                if item.core_name.trim().is_empty()
                    || !ex_id.core_name.eq_ignore_ascii_case(item.core_name.trim())
                {
                    return false;
                }
                let exe_is_launcher = ex_id
                    .exe_path
                    .as_deref()
                    .and_then(|ep| Path::new(ep).file_name())
                    .and_then(|n| n.to_str())
                    .is_some_and(is_non_vpn_parent_process);
                let name_is_launcher = is_non_vpn_parent_process(&ex_id.app_name)
                    || is_non_vpn_parent_process(&format!("{}.exe", ex_id.app_name.trim()));
                exe_is_launcher || name_is_launcher
            })
        }) {
            let old_app_name = config.profiles[idx]
                .app_identity
                .as_ref()
                .map(|id| id.app_name.clone())
                .unwrap_or_default();
            if config.profiles[idx]
                .name
                .trim()
                .eq_ignore_ascii_case(old_app_name.trim())
            {
                config.profiles[idx].name = item.app_name.clone();
            }
            config.profiles[idx].app_identity = item.suggested_profile.app_identity.clone();
            config.profiles[idx].description = item.detail.clone();
            config.profiles[idx].color = item.suggested_profile.color.clone();
            config_dirty = true;
            config.profiles[idx].clone()
        } else {
            // 3. Create an independent profile for this software
            let mut new_profile = item.suggested_profile.clone();
            new_profile.id = Uuid::new_v4().to_string();
            new_profile.builtin_direct = false;
            config.profiles.push(new_profile.clone());
            config_dirty = true;
            new_profile
        };

        for p in &item.ports {
            claimed_local_ports.insert(*p);
        }

        if !running_vpns
            .iter()
            .any(|v| v.profile_id == resolved_profile.id)
        {
            running_vpns.push(RunningVpnInfo {
                profile_id: resolved_profile.id.clone(),
                name: resolved_profile.name.clone(),
                detail: item.detail,
                endpoint: resolved_profile.format_endpoint(false),
                protocol: item.protocol,
                ports: item.ports,
                active: false,
                app_key: item.app_key,
                app_name: item.app_name,
                core_name: item.core_name,
                exe_path: item.exe_path,
                icon_data_url: item.icon_data_url,
            });
        }
    }

    // Preserve manual profiles (e.g. remote LAN proxy) that are online and not claimed by another app
    let probed = probe_all_profiles_with_owners(&config.profiles, port_owners);
    for status in &probed {
        if status.port_status != PortProbeStatus::Online {
            continue;
        }
        if running_vpns
            .iter()
            .any(|v| v.profile_id == status.profile_id)
        {
            continue;
        }
        let overlaps_claimed_local = status
            .checked_endpoints
            .iter()
            .any(|ep| is_loopback_host(&ep.host) && claimed_local_ports.contains(&ep.port));
        if overlaps_claimed_local {
            continue;
        }
        if let Some(profile) = config
            .profiles
            .iter()
            .find(|p| p.id == status.profile_id && p.mode == ProxyMode::Manual)
        {
            let ports: Vec<u16> = status.checked_endpoints.iter().map(|e| e.port).collect();
            let owner_name = status
                .live_owner_name
                .clone()
                .or_else(|| profile.app_identity.as_ref().map(|i| i.app_name.clone()))
                .unwrap_or_else(|| profile.name.clone());
            let core_name = status
                .live_owner_core
                .clone()
                .or_else(|| profile.app_identity.as_ref().map(|i| i.core_name.clone()))
                .unwrap_or_default();
            let app_key = profile
                .app_identity
                .as_ref()
                .map(|i| i.app_key.clone())
                .unwrap_or_else(|| format!("profile:{}", profile.id));
            let exe_path = profile
                .app_identity
                .as_ref()
                .and_then(|i| i.exe_path.clone());

            running_vpns.push(RunningVpnInfo {
                profile_id: profile.id.clone(),
                name: profile.name.clone(),
                detail: if !core_name.is_empty() {
                    format!("内核 {}", core_name)
                } else if profile.description.trim().is_empty() {
                    "已录入端口在线".to_string()
                } else {
                    profile.description.clone()
                },
                endpoint: profile.format_endpoint(false),
                protocol: infer_profile_protocol(profile),
                ports,
                active: false,
                app_key,
                app_name: owner_name,
                core_name,
                exe_path,
                icon_data_url: status.app_icon_data_url.clone(),
            });
        }
    }

    (running_vpns, config_dirty, probed)
}

pub(crate) struct SimpleScan {
    owners: vpn_scanner::Owners,
    running: Vec<RunningVpnInfo>,
    dirty: bool,
    statuses: Vec<models::ProfileStatus>,
}

pub(crate) fn collect_simple_scan(config: &mut AppConfig) -> SimpleScan {
    let (report, owners) = vpn_scanner::scan_vpns_with_owners(&config.profiles, false);
    let (running, dirty, statuses) = resolve_running_vpns_from_scan(config, report, &owners);
    SimpleScan {
        owners,
        running,
        dirty,
        statuses,
    }
}

pub(crate) fn reconcile_simple_with_scan(
    config: &mut AppConfig,
    config_path: &Path,
    scan: SimpleScan,
) -> Result<AppSnapshot, String> {
    let SimpleScan {
        owners: port_owners,
        running: running_vpns,
        dirty: mut config_dirty,
        statuses,
    } = scan;
    let online_ids: Vec<String> = running_vpns.iter().map(|v| v.profile_id.clone()).collect();
    let sys = read_system_proxy()?;
    let active_owner = resolve_active_proxy_owner(&sys, &port_owners);
    let matched = find_matching_profile(&config.profiles, &sys, active_owner.as_ref());

    if let Some(target_id) = choose_simple_mode_target(
        &online_ids,
        matched.as_deref(),
        sys.effective_mode,
        config.last_applied_profile_id.as_deref(),
    ) {
        if let Some(target_profile) = config.profiles.iter().find(|p| p.id == target_id).cloned() {
            let new_sys = apply_profile_to_system(&target_profile)?;
            if config.settings.sync_env_vars {
                let _ = sync_env_with_system(&new_sys);
            }
            config.last_applied_profile_id = Some(target_id);
            config_dirty = true;
        }
    } else if config.settings.sync_env_vars {
        let _ = sync_env_with_system(&sys);
    }

    if config_dirty {
        save_config(config_path, config)?;
    }

    snapshot_from_probes(config, running_vpns, &port_owners, statuses)
}

pub(crate) fn reconcile_simple_mode(state: &Mutex<AppRuntimeState>) -> Result<AppSnapshot, String> {
    let (ticket, mut config) = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        (guard.begin_scan()?, guard.config.clone())
    };

    let scan = collect_simple_scan(&mut config);
    let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
    guard.check_scan(ticket)?;
    // Keep the lock from revision check through the final system/config writes.
    let snapshot = reconcile_simple_with_scan(&mut config, &guard.config_path, scan)?;
    guard.config = config;
    guard.last_snapshot = Some(snapshot.clone());
    Ok(snapshot)
}

#[cfg(test)]
#[path = "simple_mode_tests.rs"]
mod tests;
