mod app_identity;
mod autostart;
mod config_store;
mod env_win;
mod models;
mod port_check;
mod proxy_win;
mod tray;
mod vpn_scanner;

mod commands;
mod import_export;
mod poller;
mod runtime;
mod settings_commands;
mod simple_mode;
mod state;
mod tray_actions;
mod updater;

use config_store::load_or_init_config;
use env_win::sync_env_with_system;
use models::{ProxyMode, UiMode};
use poller::spawn_background_poller;
use proxy_win::read_system_proxy;
use runtime::build_snapshot;
use simple_mode::{collect_simple_scan, reconcile_simple_with_scan};
use state::AppRuntimeState;
use std::sync::Mutex;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};
use tray::{build_tray_icon, rebuild_tray, TrayVisualState, MAIN_TRAY_ID};
use tray_actions::show_main_window;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_minimized = std::env::args().any(|arg| arg == "--minimized");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .setup(move |app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("无法获取应用数据目录: {}", e))?;
            let config_path = data_dir.join("config.json");

            let sys = read_system_proxy().unwrap_or(crate::models::SystemProxyState {
                proxy_enable: false,
                proxy_server: String::new(),
                proxy_override: String::new(),
                auto_config_url: String::new(),
                effective_mode: ProxyMode::Direct,
            });
            let mut config = load_or_init_config(&config_path, &sys);
            let initial_snapshot = if config.settings.ui_mode == UiMode::Simple {
                let report = collect_simple_scan(&mut config);
                reconcile_simple_with_scan(&mut config, &config_path, report)?
            } else {
                if config.settings.sync_env_vars {
                    let _ = sync_env_with_system(&sys);
                }
                build_snapshot(&mut config, Vec::new())?
            };

            app.manage(Mutex::new(AppRuntimeState {
                config,
                config_path,
                revision: 0,
                last_snapshot: Some(initial_snapshot.clone()),
            }));

            app.manage(updater::UpdateManager::new());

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
                    tray_actions::handle_menu(app, event.id().as_ref());
                })
                .build(app)?;

            let _ = rebuild_tray(app.handle(), &initial_snapshot);

            if start_minimized {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            spawn_background_poller(app.handle().clone());
            updater::spawn_update_scheduler(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.app_handle().state::<Mutex<AppRuntimeState>>();
                let minimize = state
                    .lock()
                    .map(|g| g.config.settings.minimize_to_tray)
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
            settings_commands::update_settings,
            settings_commands::set_ui_mode,
            settings_commands::reconcile_simple_now,
            settings_commands::sync_env_now,
            settings_commands::clear_env_vars,
            import_export::export_profiles_dialog,
            import_export::import_profiles_dialog,
            import_export::scan_vpns,
            import_export::import_discovered_profiles,
            commands::quit_app,
            updater::get_update_state,
            updater::check_for_update,
            updater::download_update_now,
            updater::install_downloaded_update,
            updater::skip_update_version,
            updater::open_update_release_page,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ProxySwitch");
}
