use crate::{
    autostart::{is_autostart_enabled, set_autostart},
    config_store::save_config,
    env_win::sync_env_with_system,
    models::UiMode,
    proxy_win::read_system_proxy,
    runtime::{apply_profile_internal, build_snapshot, cached_running_vpns, publish_snapshot},
    simple_mode::reconcile_simple_mode,
    AppRuntimeState,
};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

pub(crate) fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub(crate) fn handle_menu(app: &AppHandle, id: &str) {
    if let Some(profile_id) = id.strip_prefix("profile:") {
        let state = app.state::<Mutex<AppRuntimeState>>();
        let _ = apply_profile_internal(app, state.inner(), profile_id);
    } else if id == "show" {
        show_main_window(app);
    } else if id == "open_update" {
        show_main_window(app);
        let _ = app.emit("open-update-modal", ());
    } else if id == "refresh" {
        let app_handle = app.clone();
        std::thread::spawn(move || {
            let state = app_handle.state::<Mutex<AppRuntimeState>>();
            let is_simple = state
                .lock()
                .map(|g| g.config.settings.ui_mode == UiMode::Simple)
                .unwrap_or(false);
            let refreshed = if is_simple {
                reconcile_simple_mode(state.inner()).ok()
            } else if let Ok(mut guard) = state.lock() {
                let running_vpns = cached_running_vpns(&guard);
                build_snapshot(&mut guard.config, running_vpns)
                    .ok()
                    .map(|snap| {
                        guard.last_snapshot = Some(snap.clone());
                        snap
                    })
            } else {
                None
            };
            if let Some(snap) = refreshed {
                publish_snapshot(&app_handle, &snap);
            }
        });
    } else if id == "toggle_simple_mode" {
        let app_handle = app.clone();
        std::thread::spawn(move || {
            let state = app_handle.state::<Mutex<AppRuntimeState>>();
            let new_mode = {
                if let Ok(mut guard) = state.lock() {
                    guard.invalidate_scans();
                    let next = match guard.config.settings.ui_mode {
                        UiMode::Simple => UiMode::Standard,
                        UiMode::Standard => UiMode::Simple,
                    };
                    guard.config.settings.ui_mode = next;
                    let _ = save_config(&guard.config_path, &guard.config);
                    Some(next)
                } else {
                    None
                }
            };
            let next_snap = match new_mode {
                Some(UiMode::Simple) => reconcile_simple_mode(state.inner()).ok(),
                Some(UiMode::Standard) => state.lock().ok().and_then(|mut guard| {
                    let running_vpns = cached_running_vpns(&guard);
                    build_snapshot(&mut guard.config, running_vpns)
                        .ok()
                        .map(|snap| {
                            guard.last_snapshot = Some(snap.clone());
                            snap
                        })
                }),
                None => None,
            };
            if let Some(snap) = next_snap {
                publish_snapshot(&app_handle, &snap);
            }
        });
    } else if id == "toggle_env_sync" {
        let state = app.state::<Mutex<AppRuntimeState>>();
        let next_snap = {
            if let Ok(mut guard) = state.lock() {
                guard.invalidate_scans();
                let new_val = !guard.config.settings.sync_env_vars;
                guard.config.settings.sync_env_vars = new_val;
                let _ = save_config(&guard.config_path, &guard.config);
                if new_val {
                    if let Ok(sys) = read_system_proxy() {
                        let _ = sync_env_with_system(&sys);
                    }
                }
                let running_vpns = cached_running_vpns(&guard);
                build_snapshot(&mut guard.config, running_vpns)
                    .ok()
                    .inspect(|s| guard.last_snapshot = Some(s.clone()))
            } else {
                None
            }
        };
        if let Some(snap) = next_snap {
            publish_snapshot(app, &snap);
        }
    } else if id == "toggle_autostart" {
        let state = app.state::<Mutex<AppRuntimeState>>();
        let next_snap = {
            if let Ok(mut guard) = state.lock() {
                guard.invalidate_scans();
                let new_val = !is_autostart_enabled();
                let start_min = guard.config.settings.start_minimized;
                if set_autostart(new_val, start_min).is_ok() {
                    guard.config.settings.auto_start = new_val;
                    let _ = save_config(&guard.config_path, &guard.config);
                }
                let running_vpns = cached_running_vpns(&guard);
                build_snapshot(&mut guard.config, running_vpns)
                    .ok()
                    .inspect(|s| guard.last_snapshot = Some(s.clone()))
            } else {
                None
            }
        };
        if let Some(snap) = next_snap {
            publish_snapshot(app, &snap);
        }
    } else if id == "quit" {
        app.exit(0);
    }
}
