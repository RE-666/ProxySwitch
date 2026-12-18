use crate::{
    env_win::sync_env_with_system,
    models::UiMode,
    proxy_win::read_system_proxy,
    runtime::{build_snapshot, cached_running_vpns, publish_snapshot},
    simple_mode::reconcile_simple_mode,
    AppRuntimeState,
};
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager};
pub(crate) fn spawn_background_poller(app: AppHandle) {
    std::thread::spawn(move || loop {
        let state = app.state::<Mutex<AppRuntimeState>>();
        let poll_secs = state
            .lock()
            .map(|g| g.config.settings.poll_interval_secs)
            .unwrap_or(3);
        std::thread::sleep(Duration::from_secs(poll_secs.clamp(1, 30)));
        let Ok(mode) = state.lock().map(|g| g.config.settings.ui_mode) else {
            continue;
        };
        let changed_snapshot = if mode == UiMode::Simple {
            let prev_snapshot = state.lock().ok().and_then(|g| g.last_snapshot.clone());
            match reconcile_simple_mode(state.inner()) {
                Ok(new_snap) if prev_snapshot.as_ref() != Some(&new_snap) => Some(new_snap),
                _ => None,
            }
        } else {
            let state = app.state::<Mutex<AppRuntimeState>>();
            let Ok(mut guard) = state.lock() else {
                continue;
            };
            if guard.config.settings.ui_mode != UiMode::Standard {
                continue;
            }
            if guard.config.settings.sync_env_vars {
                if let Ok(sys) = read_system_proxy() {
                    let _ = sync_env_with_system(&sys);
                }
            }
            let running_vpns = cached_running_vpns(&guard);
            let Ok(new_snap) = build_snapshot(&mut guard.config, running_vpns) else {
                continue;
            };
            if guard.last_snapshot.as_ref() != Some(&new_snap) {
                guard.last_snapshot = Some(new_snap.clone());
                Some(new_snap)
            } else {
                None
            }
        };

        if let Some(snap) = changed_snapshot {
            publish_snapshot(&app, &snap);
        }
    });
}
