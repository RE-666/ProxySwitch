use crate::{
    config_store::save_config,
    runtime::{build_snapshot, cached_running_vpns, publish_snapshot},
    AppRuntimeState,
};
use std::sync::Mutex;
use tauri::{AppHandle, State};

use crate::{
    config_store::validate_profile,
    env_win::sync_env_with_system,
    models::{AppIdentity, AppSnapshot, ApplyResult, ProxyMode, ProxyProfile},
    port_check::probe_profile_with_owners,
    proxy_win::{
        apply_profile_to_system, find_matching_profile, profile_from_system_state,
        read_system_proxy,
    },
    runtime::{apply_profile_internal, build_snapshot_with_owners, resolve_active_proxy_owner},
    tray::rebuild_tray,
    vpn_scanner::snapshot_local_port_owners,
};
use uuid::Uuid;
#[tauri::command]
pub(crate) fn get_snapshot(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
) -> Result<AppSnapshot, String> {
    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };
    let _ = rebuild_tray(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) fn apply_profile(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    profile_id: String,
) -> Result<ApplyResult, String> {
    apply_profile_internal(&app, state.inner(), &profile_id)
}

#[tauri::command]
pub(crate) fn save_profile(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    mut profile: ProxyProfile,
) -> Result<AppSnapshot, String> {
    validate_profile(&profile)?;

    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        let sys_now = read_system_proxy()?;
        let owners = snapshot_local_port_owners();
        let active_owner = resolve_active_proxy_owner(&sys_now, &owners);
        let was_active =
            find_matching_profile(&guard.config.profiles, &sys_now, active_owner.as_ref())
                .as_deref()
                == Some(profile.id.as_str());

        let mut is_builtin_direct = false;
        if let Some(existing) = guard
            .config
            .profiles
            .iter_mut()
            .find(|p| p.id == profile.id)
        {
            if existing.builtin_direct {
                is_builtin_direct = true;
                existing.name = profile.name.trim().to_string();
                existing.description = profile.description.trim().to_string();
                existing.color = profile.color.clone();
            } else {
                profile.builtin_direct = false;
                *existing = profile.clone();
            }
        } else {
            if profile.id.trim().is_empty() {
                profile.id = Uuid::new_v4().to_string();
            }
            profile.builtin_direct = false;
            guard.config.profiles.push(profile.clone());
        }

        save_config(&guard.config_path, &guard.config)?;
        if was_active && !is_builtin_direct {
            if let Ok(sys) = apply_profile_to_system(&profile) {
                if guard.config.settings.sync_env_vars {
                    let _ = sync_env_with_system(&sys);
                }
            }
        }
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot_with_owners(&mut guard.config, running_vpns, &owners)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) fn delete_profile(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    profile_id: String,
) -> Result<AppSnapshot, String> {
    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        let target = guard
            .config
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| "未找到该预设".to_string())?;
        if target.builtin_direct {
            return Err("内置直连预设不可删除".to_string());
        }
        guard.config.profiles.retain(|p| p.id != profile_id);
        if guard.config.last_applied_profile_id.as_deref() == Some(profile_id.as_str()) {
            guard.config.last_applied_profile_id = None;
        }
        save_config(&guard.config_path, &guard.config)?;
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) fn duplicate_profile(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    profile_id: String,
) -> Result<AppSnapshot, String> {
    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        let idx = guard
            .config
            .profiles
            .iter()
            .position(|p| p.id == profile_id)
            .ok_or_else(|| "未找到要复制的预设".to_string())?;
        let source = &guard.config.profiles[idx];
        if source.builtin_direct {
            return Err("内置直连预设不支持复制".to_string());
        }
        let mut copy = source.clone();
        copy.id = Uuid::new_v4().to_string();
        copy.name = format!("{} (副本)", source.name);
        copy.builtin_direct = false;
        guard.config.profiles.insert(idx + 1, copy);
        save_config(&guard.config_path, &guard.config)?;
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) fn import_from_system(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    name: Option<String>,
) -> Result<AppSnapshot, String> {
    let sys = read_system_proxy()?;
    let owners = snapshot_local_port_owners();
    let active_owner = resolve_active_proxy_owner(&sys, &owners);

    let custom_name = name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let label = custom_name.unwrap_or_else(|| match sys.effective_mode {
        ProxyMode::Manual => {
            if let Some(ref owner) = active_owner {
                owner.app_name.clone()
            } else {
                format!("系统代理 ({})", sys.proxy_server.trim())
            }
        }
        ProxyMode::Pac => "系统 PAC 代理".to_string(),
        ProxyMode::Direct => "直连".to_string(),
    });

    let mut profile = profile_from_system_state(
        Uuid::new_v4().to_string(),
        label,
        "#f59e0b".to_string(),
        &sys,
    )?;
    if let Some(owner) = active_owner {
        profile.description = format!("内核 {}（系统代理捕获）", owner.core_name);
        profile.app_identity = Some(AppIdentity {
            app_key: owner.app_key,
            app_name: owner.app_name,
            core_name: owner.core_name,
            exe_path: owner.exe_path,
        });
    }

    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        guard.config.profiles.push(profile);
        save_config(&guard.config_path, &guard.config)?;
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot_with_owners(&mut guard.config, running_vpns, &owners)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) fn test_profile_ports(
    profile: ProxyProfile,
) -> Result<crate::models::ProfileStatus, String> {
    let owners = snapshot_local_port_owners();
    Ok(probe_profile_with_owners(&profile, &owners))
}

#[tauri::command]
pub(crate) fn quit_app(app: AppHandle) {
    app.exit(0);
}
