use std::sync::Arc;

use proxyswitch_core::models::{
    AppSettings, AppSnapshot, ApplyResult, ImportResult, ProfileStatus, ProxyProfile, ScanReport,
    UiMode,
};
use proxyswitch_core::tray_model::{
    build_tray_icon_rgba, build_tray_menu_model, TrayMenuItem, TrayVisualState,
};
use proxyswitch_core::UpdateState;
use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder};
use tauri::{AppHandle, Manager};

pub const MAIN_TRAY_ID: &str = "main-tray";

pub fn build_tray_icon(state: TrayVisualState) -> Image<'static> {
    let (rgba, w, h) = build_tray_icon_rgba(state);
    Image::new_owned(rgba, w, h)
}

pub fn rebuild_tray(
    app: &AppHandle,
    snapshot: &AppSnapshot,
    update_state: Option<&UpdateState>,
) -> Result<(), String> {
    let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) else {
        return Ok(());
    };
    let model = build_tray_menu_model(snapshot, update_state, "ProxySwitch");

    let mut builder = MenuBuilder::new(app);
    for entry in model.items {
        match entry {
            TrayMenuItem::Header { id, label } => {
                let item = MenuItemBuilder::with_id(id, label)
                    .enabled(false)
                    .build(app)
                    .map_err(|e| format!("创建托盘菜单失败: {}", e))?;
                builder = builder.item(&item);
            }
            TrayMenuItem::Action { id, label } => {
                let item = MenuItemBuilder::with_id(id, label)
                    .build(app)
                    .map_err(|e| format!("创建托盘菜单项失败: {}", e))?;
                builder = builder.item(&item);
            }
            TrayMenuItem::Check { id, label, checked } => {
                let item = CheckMenuItemBuilder::with_id(id, label)
                    .checked(checked)
                    .build(app)
                    .map_err(|e| format!("创建托盘复选菜单项失败: {}", e))?;
                builder = builder.item(&item);
            }
            TrayMenuItem::Separator => {
                builder = builder.separator();
            }
        }
    }

    let menu = builder
        .build()
        .map_err(|e| format!("构建托盘菜单失败: {}", e))?;
    tray.set_menu(Some(menu))
        .map_err(|e| format!("更新托盘菜单失败: {}", e))?;
    tray.set_icon(Some(build_tray_icon(model.visual)))
        .map_err(|e| format!("更新托盘图标失败: {}", e))?;
    tray.set_tooltip(Some(model.tooltip))
        .map_err(|e| format!("更新托盘提示失败: {}", e))?;
    Ok(())
}

pub(crate) struct ControllerState(pub Arc<proxyswitch_core::CoreController>);

pub(crate) fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub(crate) mod commands {
    use super::*;
    use tauri::State;

    #[tauri::command]
    pub fn get_snapshot(state: State<'_, ControllerState>) -> Result<AppSnapshot, String> {
        state.0.get_snapshot()
    }

    #[tauri::command]
    pub fn apply_profile(
        state: State<'_, ControllerState>,
        profile_id: String,
    ) -> Result<ApplyResult, String> {
        state.0.apply_profile(&profile_id)
    }

    #[tauri::command]
    pub fn save_profile(
        state: State<'_, ControllerState>,
        profile: ProxyProfile,
    ) -> Result<AppSnapshot, String> {
        state.0.save_profile(profile)
    }

    #[tauri::command]
    pub fn delete_profile(
        state: State<'_, ControllerState>,
        profile_id: String,
    ) -> Result<AppSnapshot, String> {
        state.0.delete_profile(&profile_id)
    }

    #[tauri::command]
    pub fn duplicate_profile(
        state: State<'_, ControllerState>,
        profile_id: String,
    ) -> Result<AppSnapshot, String> {
        state.0.duplicate_profile(&profile_id)
    }

    #[tauri::command]
    pub fn import_from_system(
        state: State<'_, ControllerState>,
        name: Option<String>,
    ) -> Result<AppSnapshot, String> {
        state.0.import_from_system(name)
    }

    #[tauri::command]
    pub fn test_profile_ports(
        state: State<'_, ControllerState>,
        profile: ProxyProfile,
    ) -> Result<ProfileStatus, String> {
        state.0.test_profile_ports(profile)
    }

    #[tauri::command]
    pub fn update_settings(
        state: State<'_, ControllerState>,
        settings: AppSettings,
    ) -> Result<AppSnapshot, String> {
        state.0.update_settings(settings)
    }

    #[tauri::command]
    pub async fn set_ui_mode(
        state: State<'_, ControllerState>,
        mode: UiMode,
    ) -> Result<AppSnapshot, String> {
        let ctrl = Arc::clone(&state.0);
        tauri::async_runtime::spawn_blocking(move || ctrl.set_ui_mode(mode))
            .await
            .map_err(|e| format!("切换模式失败: {}", e))?
    }

    #[tauri::command]
    pub async fn reconcile_simple_now(
        state: State<'_, ControllerState>,
    ) -> Result<AppSnapshot, String> {
        let ctrl = Arc::clone(&state.0);
        tauri::async_runtime::spawn_blocking(move || ctrl.reconcile_simple_now())
            .await
            .map_err(|e| format!("检测 VPN 状态失败: {}", e))?
    }

    #[tauri::command]
    pub fn sync_env_now(state: State<'_, ControllerState>) -> Result<AppSnapshot, String> {
        state.0.sync_env_now()
    }

    #[tauri::command]
    pub fn clear_env_vars(state: State<'_, ControllerState>) -> Result<AppSnapshot, String> {
        state.0.clear_env_vars()
    }

    #[tauri::command]
    pub async fn export_profiles_dialog(
        state: State<'_, ControllerState>,
    ) -> Result<Option<String>, String> {
        let ctrl = Arc::clone(&state.0);
        tauri::async_runtime::spawn_blocking(move || ctrl.export_profiles_dialog())
            .await
            .map_err(|e| format!("打开导出窗口失败: {}", e))?
    }

    #[tauri::command]
    pub async fn import_profiles_dialog(
        state: State<'_, ControllerState>,
    ) -> Result<Option<ImportResult>, String> {
        let ctrl = Arc::clone(&state.0);
        tauri::async_runtime::spawn_blocking(move || ctrl.import_profiles_dialog())
            .await
            .map_err(|e| format!("打开导入窗口失败: {}", e))?
    }

    #[tauri::command]
    pub async fn scan_vpns(
        state: State<'_, ControllerState>,
        include_configs: bool,
    ) -> Result<ScanReport, String> {
        let ctrl = Arc::clone(&state.0);
        tauri::async_runtime::spawn_blocking(move || ctrl.scan_vpns(include_configs))
            .await
            .map_err(|e| format!("扫描本机 VPN 失败: {}", e))?
    }

    #[tauri::command]
    pub fn import_discovered_profiles(
        state: State<'_, ControllerState>,
        profiles: Vec<ProxyProfile>,
    ) -> Result<ImportResult, String> {
        state.0.import_discovered_profiles(profiles)
    }

    #[tauri::command]
    pub fn quit_app(state: State<'_, ControllerState>) {
        state.0.quit_app();
    }

    #[tauri::command]
    pub fn get_update_state(state: State<'_, ControllerState>) -> UpdateState {
        state.0.get_update_state()
    }

    #[tauri::command]
    pub async fn check_for_update(
        state: State<'_, ControllerState>,
        manual: bool,
    ) -> Result<UpdateState, String> {
        state.0.check_for_update(manual).await
    }

    #[tauri::command]
    pub async fn download_update_now(
        state: State<'_, ControllerState>,
    ) -> Result<UpdateState, String> {
        state.0.download_update_now().await
    }

    #[tauri::command]
    pub async fn install_downloaded_update(
        state: State<'_, ControllerState>,
    ) -> Result<UpdateState, String> {
        state.0.install_downloaded_update()
    }

    #[tauri::command]
    pub fn skip_update_version(
        state: State<'_, ControllerState>,
        version: Option<String>,
    ) -> Result<UpdateState, String> {
        state.0.skip_update_version(version)
    }

    #[tauri::command]
    pub fn open_update_release_page(
        state: State<'_, ControllerState>,
        url: Option<String>,
    ) -> Result<(), String> {
        state.0.open_update_release_page(url)
    }
}
