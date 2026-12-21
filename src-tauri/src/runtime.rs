use crate::{
    app_identity::ResolvedAppInfo,
    autostart::is_autostart_enabled,
    config_store::save_config,
    env_win::{read_env_proxy, sync_env_with_system},
    models::{
        self, ActiveProxyOwner, AppConfig, AppSnapshot, ApplyResult, PortProbeStatus, ProxyMode,
        RunningVpnInfo, SystemProxyState, UiMode,
    },
    port_check::probe_all_profiles_with_owners,
    proxy_win::{
        apply_profile_to_system, extract_local_system_proxy_ports, find_matching_profile,
        read_system_proxy,
    },
    tray::rebuild_tray,
    vpn_scanner::{self, snapshot_local_port_owners},
    AppRuntimeState,
};
use std::{collections::HashMap, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager};

// Queue tray + UI updates together. A later command can supersede a queued poll.
// Never hold the state mutex while calling into the Windows message loop.
pub(crate) fn publish_snapshot(app: &AppHandle, snapshot: &AppSnapshot) {
    let app_handle = app.clone();
    let snap = snapshot.clone();
    let _ = app.run_on_main_thread(move || {
        let state = app_handle.state::<Mutex<AppRuntimeState>>();
        let current = state
            .lock()
            .is_ok_and(|g| g.last_snapshot.as_ref() == Some(&snap));
        if current {
            let _ = rebuild_tray(&app_handle, &snap);
            let _ = app_handle.emit("state-updated", &snap);
            crate::updater::notify_proxy_state(&app_handle, snap.system_state.effective_mode);
        }
    });
}

pub(crate) fn resolve_active_proxy_owner(
    sys: &SystemProxyState,
    owners: &HashMap<u16, ResolvedAppInfo>,
) -> Option<ActiveProxyOwner> {
    let local_ports = extract_local_system_proxy_ports(sys);
    if local_ports.is_empty() {
        return None;
    }
    let primary = local_ports.iter().find_map(|p| owners.get(p))?;
    let owner_ports: Vec<u16> = local_ports
        .into_iter()
        .filter(|p| owners.get(p).is_some_and(|o| o.pid == primary.pid))
        .collect();

    Some(ActiveProxyOwner {
        app_key: primary.app_key.clone(),
        app_name: primary.app_name.clone(),
        core_name: primary.core_name.clone(),
        exe_path: primary.host_exe_path.clone(),
        icon_data_url: primary.icon_data_url.clone(),
        pid: primary.pid,
        ports: owner_ports,
    })
}

pub(crate) fn build_snapshot_with_owners(
    config: &mut AppConfig,
    running_vpns: Vec<RunningVpnInfo>,
    port_owners: &HashMap<u16, ResolvedAppInfo>,
) -> Result<AppSnapshot, String> {
    let statuses = probe_all_profiles_with_owners(&config.profiles, port_owners);
    snapshot_from_probes(config, running_vpns, port_owners, statuses)
}

pub(crate) fn snapshot_from_probes(
    config: &mut AppConfig,
    mut running_vpns: Vec<RunningVpnInfo>,
    port_owners: &vpn_scanner::Owners,
    port_statuses: Vec<models::ProfileStatus>,
) -> Result<AppSnapshot, String> {
    config.settings.auto_start = is_autostart_enabled();
    let system_state = read_system_proxy()?;
    let env_state = read_env_proxy(&system_state).unwrap_or_default();
    let active_proxy_owner = resolve_active_proxy_owner(&system_state, port_owners);
    let matched_profile_id =
        find_matching_profile(&config.profiles, &system_state, active_proxy_owner.as_ref());
    let external_modified =
        system_state.effective_mode != ProxyMode::Direct && matched_profile_id.is_none();

    for vpn in &mut running_vpns {
        vpn.active = matched_profile_id.as_deref() == Some(vpn.profile_id.as_str());
    }

    Ok(AppSnapshot {
        config: config.clone(),
        system_state,
        env_state,
        matched_profile_id,
        external_modified,
        port_statuses,
        running_vpns,
        active_proxy_owner,
    })
}

pub(crate) fn build_snapshot(
    config: &mut AppConfig,
    running_vpns: Vec<RunningVpnInfo>,
) -> Result<AppSnapshot, String> {
    let port_owners = snapshot_local_port_owners();
    build_snapshot_with_owners(config, running_vpns, &port_owners)
}

pub(crate) fn cached_running_vpns(guard: &AppRuntimeState) -> Vec<RunningVpnInfo> {
    guard
        .last_snapshot
        .as_ref()
        .map(|s| s.running_vpns.clone())
        .unwrap_or_default()
}

pub(crate) fn apply_profile_internal(
    app: &AppHandle,
    state: &Mutex<AppRuntimeState>,
    profile_id: &str,
) -> Result<ApplyResult, String> {
    let (snapshot, port_offline_warning, port_occupied_by, env_synced, env_changed) = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        let target_profile = guard
            .config
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "未找到指定的代理预设".to_string())?;
        guard.invalidate_scans();
        let sync_enabled = guard.config.settings.sync_env_vars;
        let sys = apply_profile_to_system(&target_profile)?;
        if guard.config.settings.ui_mode == UiMode::Simple
            && target_profile.mode == ProxyMode::Direct
        {
            guard.config.settings.ui_mode = UiMode::Standard;
        }
        guard.config.last_applied_profile_id = Some(profile_id.to_string());
        save_config(&guard.config_path, &guard.config)?;
        // Persist manual intent even if environment sync subsequently fails.
        let (env_synced, env_changed) = if sync_enabled {
            let (_, changed) = sync_env_with_system(&sys)?;
            (true, changed)
        } else {
            (false, false)
        };

        let running_vpns = cached_running_vpns(&guard);
        let snapshot = build_snapshot(&mut guard.config, running_vpns)?;
        let (port_offline_warning, port_occupied_by) = if target_profile.mode == ProxyMode::Manual {
            let st = snapshot
                .port_statuses
                .iter()
                .find(|s| s.profile_id == profile_id);
            let offline = st
                .map(|s| {
                    s.port_status == PortProbeStatus::Offline
                        || s.port_status == PortProbeStatus::Partial
                })
                .unwrap_or(false);
            let occupied = st
                .filter(|s| s.port_status == PortProbeStatus::OccupiedByOther)
                .and_then(|s| s.occupied_by_name.clone());
            (offline, occupied)
        } else {
            (false, None)
        };
        guard.last_snapshot = Some(snapshot.clone());
        (
            snapshot,
            port_offline_warning,
            port_occupied_by,
            env_synced,
            env_changed,
        )
    };

    publish_snapshot(app, &snapshot);

    Ok(ApplyResult {
        snapshot,
        port_offline_warning,
        port_occupied_by,
        env_synced,
        env_changed,
    })
}
