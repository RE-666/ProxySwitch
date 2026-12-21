use crate::{
    config_store::save_config,
    runtime::{build_snapshot, cached_running_vpns, publish_snapshot},
    AppRuntimeState,
};
use std::sync::Mutex;
use tauri::{AppHandle, State};

use crate::{
    autostart::set_autostart,
    env_win::{clear_proxy_env, sync_env_with_system},
    models::{AppSettings, AppSnapshot, ProxyMode, UiMode},
    proxy_win::read_system_proxy,
    simple_mode::reconcile_simple_mode,
};
use tauri::{Emitter, Manager};
#[tauri::command]
pub(crate) fn update_settings(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    mut settings: AppSettings,
) -> Result<AppSnapshot, String> {
    settings.update_mirror_url =
        crate::updater::version::normalize_mirror_prefix(&settings.update_mirror_url)?
            .unwrap_or_default();
    let skipped_opt = settings.skipped_update_version.clone();

    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        set_autostart(settings.auto_start, settings.start_minimized)?;

        if settings.sync_env_vars {
            let sys = read_system_proxy()?;
            sync_env_with_system(&sys)?;
        }

        guard.config.settings = settings;
        if guard.config.settings.poll_interval_secs == 0 {
            guard.config.settings.poll_interval_secs = 3;
        }
        save_config(&guard.config_path, &guard.config)?;
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    if let Some(mgr) = app.try_state::<crate::updater::UpdateManager>() {
        if let Some(updated_state) = mgr.sync_skipped_from_settings(skipped_opt.as_deref()) {
            let _ = app.emit("update-state-changed", &updated_state);
        }
    }

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) async fn set_ui_mode(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    mode: UiMode,
) -> Result<AppSnapshot, String> {
    {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        guard.config.settings.ui_mode = mode;
        save_config(&guard.config_path, &guard.config)?;
    }

    let snapshot = if mode == UiMode::Simple {
        let app_clone = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let st = app_clone.state::<Mutex<AppRuntimeState>>();
            reconcile_simple_mode(st.inner())
        })
        .await
        .map_err(|e| format!("切换到傻瓜模式失败: {}", e))??
    } else {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) async fn reconcile_simple_now(app: AppHandle) -> Result<AppSnapshot, String> {
    let app_clone = app.clone();
    let snapshot = tauri::async_runtime::spawn_blocking(move || {
        let st = app_clone.state::<Mutex<AppRuntimeState>>();
        reconcile_simple_mode(st.inner())
    })
    .await
    .map_err(|e| format!("检测 VPN 状态失败: {}", e))??;

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) fn sync_env_now(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
) -> Result<AppSnapshot, String> {
    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        let sys = read_system_proxy()?;
        sync_env_with_system(&sys)?;

        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub(crate) fn clear_env_vars(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
) -> Result<AppSnapshot, String> {
    let snapshot = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        let sys = read_system_proxy()?;
        clear_proxy_env(&sys)?;

        if guard.config.settings.sync_env_vars && sys.effective_mode == ProxyMode::Manual {
            guard.config.settings.sync_env_vars = false;
            save_config(&guard.config_path, &guard.config)?;
        }
        let running_vpns = cached_running_vpns(&guard);
        let snap = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snap.clone());
        snap
    };

    publish_snapshot(&app, &snapshot);
    Ok(snapshot)
}
