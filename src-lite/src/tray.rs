use proxyswitch_core::models::AppSnapshot;
use proxyswitch_core::tray_model::{
    build_tray_icon_rgba, build_tray_menu_model, TrayMenuItem, TrayVisualState,
};
use proxyswitch_core::UpdateState;
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub fn make_tray_icon(state: TrayVisualState) -> Result<Icon, String> {
    let (rgba, width, height) = build_tray_icon_rgba(state);
    Icon::from_rgba(rgba, width, height).map_err(|e| format!("创建托盘图标失败: {}", e))
}

pub fn build_menu(
    snapshot: &AppSnapshot,
    update_state: Option<&UpdateState>,
) -> Result<(TrayVisualState, String, Menu), String> {
    let model = build_tray_menu_model(snapshot, update_state, "ProxySwitch-Lite");
    let menu = Menu::new();
    for entry in model.items {
        match entry {
            TrayMenuItem::Header { id, label } => {
                let item = MenuItem::with_id(id, label, false, None);
                menu.append(&item)
                    .map_err(|e| format!("添加菜单标题失败: {}", e))?;
            }
            TrayMenuItem::Action { id, label } => {
                let item = MenuItem::with_id(id, label, true, None);
                menu.append(&item)
                    .map_err(|e| format!("添加菜单项失败: {}", e))?;
            }
            TrayMenuItem::Check { id, label, checked } => {
                let item = CheckMenuItem::with_id(id, label, true, checked, None);
                menu.append(&item)
                    .map_err(|e| format!("添加复选菜单项失败: {}", e))?;
            }
            TrayMenuItem::Separator => {
                menu.append(&PredefinedMenuItem::separator())
                    .map_err(|e| format!("添加分割线失败: {}", e))?;
            }
        }
    }
    Ok((model.visual, model.tooltip, menu))
}

pub fn create_tray(
    snapshot: &AppSnapshot,
    update_state: Option<&UpdateState>,
) -> Result<TrayIcon, String> {
    let (visual, tooltip, menu) = build_menu(snapshot, update_state)?;
    let icon = make_tray_icon(visual)?;
    TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip(tooltip)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .map_err(|e| format!("创建系统托盘失败: {}", e))
}

pub fn update_tray(
    tray: &TrayIcon,
    snapshot: &AppSnapshot,
    update_state: Option<&UpdateState>,
) -> Result<(), String> {
    let (visual, tooltip, menu) = build_menu(snapshot, update_state)?;
    tray.set_menu(Some(Box::new(menu)));
    if let Ok(icon) = make_tray_icon(visual) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(tooltip));
    Ok(())
}
