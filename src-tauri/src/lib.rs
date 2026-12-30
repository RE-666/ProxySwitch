mod tray;

use std::sync::Arc;

use proxyswitch_core::paths::{app_cache_dir, app_data_dir};
use proxyswitch_core::tray_model::TrayVisualState;
use proxyswitch_core::{AppEdition, CoreController, CoreEvent, EventSink};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};
use tray::{build_tray_icon, commands, rebuild_tray, show_main_window, ControllerState, MAIN_TRAY_ID};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|arg| arg == "--minimized");

    let mut builder = tauri::Builder::default();
    // Respect PROXYSWITCH_INSTANCE_KEY for isolated side-by-side benchmarking.
    if proxyswitch_core::paths::instance_key_override().is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }));
    }

    builder
        .setup(move |app| {
            let data_dir = app_data_dir()?;
            let cache_dir = app_cache_dir()?;
            let app_handle = app.handle().clone();

            let sink: EventSink = Arc::new(move |event| {
                let handle = app_handle.clone();
                match event {
                    CoreEvent::SnapshotUpdated(snap) => {
                        let _ = app_handle.run_on_main_thread(move || {
                            if let Some(st) = handle.try_state::<ControllerState>() {
                                if st.0.is_latest_snapshot(&snap) {
                                    let update_state = st.0.get_update_state();
                                    let _ = rebuild_tray(&handle, &snap, Some(&update_state));
                                    let _ = handle.emit("state-updated", &snap);
                                }
                            }
                        });
                    }
                    CoreEvent::UpdateStateChanged(update_state) => {
                        let _ = app_handle.emit("update-state-changed", &update_state);
                        let _ = app_handle.run_on_main_thread(move || {
                            if let Some(st) = handle.try_state::<ControllerState>() {
                                if let Some(snap) = st.0.last_snapshot() {
                                    let _ = rebuild_tray(&handle, &snap, Some(&update_state));
                                }
                            }
                        });
                    }
                    CoreEvent::OpenUpdateModal => {
                        let _ = app_handle.emit("open-update-modal", ());
                    }
                    CoreEvent::ShowMainWindow => {
                        let _ = app_handle.run_on_main_thread(move || {
                            show_main_window(&handle);
                        });
                    }
                    CoreEvent::RequestExit => {
                        app_handle.exit(0);
                    }
                }
            });

            let rt_handle = tauri::async_runtime::handle().inner().clone();
            let (controller, initial_snapshot) = CoreController::bootstrap(
                AppEdition::Classic,
                data_dir,
                cache_dir,
                sink,
                rt_handle,
            )?;

            app.manage(ControllerState(Arc::clone(&controller)));

            let _tray = TrayIconBuilder::with_id(MAIN_TRAY_ID)
                .icon(build_tray_icon(TrayVisualState::Direct))
                .tooltip("ProxySwitch - 系统代理快切")
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| {
                    if let Some(st) = app.try_state::<ControllerState>() {
                        st.0.handle_tray_action(event.id().as_ref());
                    }
                })
                .build(app)?;

            let init_update = controller.get_update_state();
            let _ = rebuild_tray(app.handle(), &initial_snapshot, Some(&init_update));

            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            controller.spawn_background_poller();
            controller.spawn_update_scheduler();
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let minimize = window
                    .app_handle()
                    .try_state::<ControllerState>()
                    .and_then(|st| st.0.runtime().lock().ok().map(|g| g.config.settings.minimize_to_tray))
                    .unwrap_or(true);
                if minimize {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::apply_profile,
            commands::save_profile,
            commands::delete_profile,
            commands::duplicate_profile,
            commands::import_from_system,
            commands::test_profile_ports,
            commands::update_settings,
            commands::set_ui_mode,
            commands::reconcile_simple_now,
            commands::sync_env_now,
            commands::clear_env_vars,
            commands::export_profiles_dialog,
            commands::import_profiles_dialog,
            commands::scan_vpns,
            commands::import_discovered_profiles,
            commands::quit_app,
            commands::get_update_state,
            commands::check_for_update,
            commands::download_update_now,
            commands::install_downloaded_update,
            commands::skip_update_version,
            commands::open_update_release_page,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ProxySwitch");
}
