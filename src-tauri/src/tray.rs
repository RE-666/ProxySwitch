use tauri::image::Image;
use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder};
use tauri::{AppHandle, Manager};

use crate::models::{AppSnapshot, PortProbeStatus, ProxyMode, UiMode};
use crate::updater::{UpdateManager, UpdatePhase};

pub const MAIN_TRAY_ID: &str = "main-tray";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayVisualState {
    Direct,
    ActiveOnline,
    ActiveWarning,
}

fn dist_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let denom = dx * dx + dy * dy;
    if denom == 0.0 {
        return (px - x1).hypot(py - y1);
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / denom).clamp(0.0, 1.0);
    (px - (x1 + t * dx)).hypot(py - (y1 + t * dy))
}

/// Generate a crisp 32x32 RGBA tray icon matching the main app icon with a status badge dot.
pub fn build_tray_icon(state: TrayVisualState) -> Image<'static> {
    let size = 32u32;
    let s = size as f32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    let margin = s * 0.06;
    let radius = s * 0.24;
    let half = s * 0.5;
    let box_half = half - margin - radius;
    let stroke = (s * 0.055).max(1.1);

    let (dot_r, dot_g, dot_b) = match state {
        TrayVisualState::Direct => (100.0f32, 116.0f32, 139.0f32), // #64748b slate
        TrayVisualState::ActiveOnline => (34.0f32, 197.0f32, 94.0f32), // #22c55e green
        TrayVisualState::ActiveWarning => (245.0f32, 158.0f32, 11.0f32), // #f59e0b amber
    };
    let dot_cx = 25.5f32;
    let dot_cy = 25.5f32;
    let dot_radius = 4.2f32;
    let halo_radius = dot_radius + 1.4f32;

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            // Signed distance to rounded rectangle (same geometry as icons/32x32.png)
            let qx = (px - half).abs() - box_half;
            let qy = (py - half).abs() - box_half;
            let sdf = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let bg_alpha = (0.5 - sdf).clamp(0.0, 1.0);

            let mut out_r = 0.0f32;
            let mut out_g = 0.0f32;
            let mut out_b = 0.0f32;
            let mut out_a = 0.0f32;

            if bg_alpha > 0.0 {
                let t = (px + py) / (2.0 * s);
                let mut r = 14.0 * (1.0 - t) + 16.0 * t;
                let mut g = 165.0 * (1.0 - t) + 185.0 * t;
                let mut b = 233.0 * (1.0 - t) + 129.0 * t;

                let d_top = dist_segment(px, py, s * 0.25, s * 0.36, s * 0.73, s * 0.36)
                    .min(dist_segment(px, py, s * 0.73, s * 0.36, s * 0.59, s * 0.24))
                    .min(dist_segment(px, py, s * 0.73, s * 0.36, s * 0.59, s * 0.48));
                let d_bot = dist_segment(px, py, s * 0.75, s * 0.64, s * 0.27, s * 0.64)
                    .min(dist_segment(px, py, s * 0.27, s * 0.64, s * 0.41, s * 0.52))
                    .min(dist_segment(px, py, s * 0.27, s * 0.64, s * 0.41, s * 0.76));
                let d_sym = d_top.min(d_bot);
                let sym_alpha = (stroke + 0.6 - d_sym).clamp(0.0, 1.0);
                if sym_alpha > 0.0 {
                    r = r * (1.0 - sym_alpha) + 255.0 * sym_alpha;
                    g = g * (1.0 - sym_alpha) + 255.0 * sym_alpha;
                    b = b * (1.0 - sym_alpha) + 255.0 * sym_alpha;
                }

                out_r = r;
                out_g = g;
                out_b = b;
                out_a = bg_alpha;
            }

            // Crisp corner status dot with white halo border
            let d_dot = (px - dot_cx).hypot(py - dot_cy);
            let halo_alpha = (halo_radius + 0.5 - d_dot).clamp(0.0, 1.0);
            if halo_alpha > 0.0 {
                let fill_alpha = (dot_radius + 0.5 - d_dot).clamp(0.0, 1.0);
                let badge_r = 255.0 * (1.0 - fill_alpha) + dot_r * fill_alpha;
                let badge_g = 255.0 * (1.0 - fill_alpha) + dot_g * fill_alpha;
                let badge_b = 255.0 * (1.0 - fill_alpha) + dot_b * fill_alpha;

                let inv = 1.0 - halo_alpha;
                let combined_a = halo_alpha + out_a * inv;
                if combined_a > 0.0 {
                    out_r = (badge_r * halo_alpha + out_r * out_a * inv) / combined_a;
                    out_g = (badge_g * halo_alpha + out_g * out_a * inv) / combined_a;
                    out_b = (badge_b * halo_alpha + out_b * out_a * inv) / combined_a;
                    out_a = combined_a;
                }
            }

            if out_a > 0.0 {
                let idx = ((y * size + x) * 4) as usize;
                rgba[idx] = out_r.round().clamp(0.0, 255.0) as u8;
                rgba[idx + 1] = out_g.round().clamp(0.0, 255.0) as u8;
                rgba[idx + 2] = out_b.round().clamp(0.0, 255.0) as u8;
                rgba[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    Image::new_owned(rgba, size, size)
}

pub fn determine_tray_visual(snapshot: &AppSnapshot) -> (TrayVisualState, String) {
    if snapshot.external_modified {
        let detail = match snapshot.system_state.effective_mode {
            ProxyMode::Manual => snapshot.system_state.proxy_server.clone(),
            ProxyMode::Pac => snapshot.system_state.auto_config_url.clone(),
            ProxyMode::Direct => "直连".to_string(),
        };
        if let Some(owner) = snapshot.active_proxy_owner.as_ref() {
            return (
                TrayVisualState::ActiveOnline,
                format!("{}（{}）", owner.app_name, detail),
            );
        }
        return (
            TrayVisualState::ActiveWarning,
            format!("外部已修改（{}）", detail),
        );
    }

    let Some(active_id) = snapshot.matched_profile_id.as_ref() else {
        return (TrayVisualState::Direct, "直连（关闭代理）".to_string());
    };

    let active_profile = snapshot.config.profiles.iter().find(|p| &p.id == active_id);

    let Some(profile) = active_profile else {
        return (TrayVisualState::Direct, "直连（关闭代理）".to_string());
    };

    if profile.mode == ProxyMode::Direct {
        return (TrayVisualState::Direct, profile.name.clone());
    }

    if profile.mode == ProxyMode::Manual {
        let st_opt = snapshot
            .port_statuses
            .iter()
            .find(|s| &s.profile_id == active_id);
        let port_status = st_opt.map(|s| s.port_status).unwrap_or(PortProbeStatus::Na);

        if port_status == PortProbeStatus::OccupiedByOther {
            let occ = st_opt
                .and_then(|s| s.occupied_by_name.as_deref())
                .unwrap_or("其他软件");
            return (
                TrayVisualState::ActiveWarning,
                format!("{}（端口正由 {} 占用）", profile.name, occ),
            );
        }

        if port_status == PortProbeStatus::Offline || port_status == PortProbeStatus::Partial {
            return (
                TrayVisualState::ActiveWarning,
                format!("{}（端口未监听）", profile.name),
            );
        }

        if profile.app_identity.is_none() {
            if let Some(owner) = snapshot.active_proxy_owner.as_ref() {
                if !owner.app_name.eq_ignore_ascii_case(&profile.name) {
                    return (
                        TrayVisualState::ActiveOnline,
                        format!("{} · {}", profile.name, owner.app_name),
                    );
                }
            }
        }
    }

    (TrayVisualState::ActiveOnline, profile.name.clone())
}

/// Rebuild the system tray menu, icon, and tooltip from the latest AppSnapshot.
pub fn rebuild_tray(app: &AppHandle, snapshot: &AppSnapshot) -> Result<(), String> {
    let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) else {
        return Ok(());
    };

    let (visual, status_label) = determine_tray_visual(snapshot);

    let header = MenuItemBuilder::with_id("status-header", format!("当前：{}", status_label))
        .enabled(false)
        .build(app)
        .map_err(|e| format!("创建托盘菜单失败: {}", e))?;

    let mut builder = MenuBuilder::new(app).item(&header).separator();

    if let Some(mgr) = app.try_state::<UpdateManager>() {
        let u = mgr.snapshot();
        if !u.skipped {
            let update_label = match (u.phase, u.latest_version.as_deref()) {
                (UpdatePhase::Ready, Some(ver)) => {
                    Some(format!("发现新版本 v{}（已下载，点击更新）", ver))
                }
                (UpdatePhase::Available, Some(ver)) => {
                    Some(format!("发现新版本 v{}（点击查看）", ver))
                }
                _ => None,
            };
            if let Some(label) = update_label {
                let update_item = MenuItemBuilder::with_id("open_update", label)
                    .build(app)
                    .map_err(|e| format!("创建更新菜单项失败: {}", e))?;
                builder = builder.item(&update_item).separator();
            }
        }
    }

    for profile in &snapshot.config.profiles {
        let is_active = snapshot.matched_profile_id.as_deref() == Some(profile.id.as_str());
        let endpoint = profile.format_endpoint(true);
        let status_tag = if profile.mode == ProxyMode::Manual {
            let st_opt = snapshot
                .port_statuses
                .iter()
                .find(|s| s.profile_id == profile.id);
            let st = st_opt.map(|s| s.port_status).unwrap_or(PortProbeStatus::Na);
            match st {
                PortProbeStatus::Online => {
                    if profile.app_identity.is_none() {
                        if let Some(owner_name) = st_opt.and_then(|s| s.live_owner_name.as_deref())
                        {
                            if !owner_name.eq_ignore_ascii_case(&profile.name) {
                                format!(" [在线: {}]", owner_name)
                            } else {
                                " [在线]".to_string()
                            }
                        } else {
                            " [在线]".to_string()
                        }
                    } else {
                        " [在线]".to_string()
                    }
                }
                PortProbeStatus::OccupiedByOther => {
                    let occ = st_opt
                        .and_then(|s| s.occupied_by_name.as_deref())
                        .unwrap_or("其他软件");
                    format!(" [正由 {} 占用]", occ)
                }
                PortProbeStatus::Partial => " [部分在线]".to_string(),
                PortProbeStatus::Offline => " [未监听]".to_string(),
                PortProbeStatus::Na => String::new(),
            }
        } else {
            String::new()
        };

        let label = if profile.mode == ProxyMode::Direct {
            profile.name.clone()
        } else {
            format!("{} ({}){}", profile.name, endpoint, status_tag)
        };

        let item = CheckMenuItemBuilder::with_id(format!("profile:{}", profile.id), label)
            .checked(is_active)
            .build(app)
            .map_err(|e| format!("创建预设菜单项失败: {}", e))?;
        builder = builder.item(&item);
    }

    let refresh_item = MenuItemBuilder::with_id("refresh", "刷新状态")
        .build(app)
        .map_err(|e| format!("创建刷新菜单项失败: {}", e))?;
    let show_item = MenuItemBuilder::with_id("show", "打开主界面")
        .build(app)
        .map_err(|e| format!("创建打开菜单项失败: {}", e))?;
    let simple_mode_item =
        CheckMenuItemBuilder::with_id("toggle_simple_mode", "傻瓜模式（自动适配 VPN）")
            .checked(snapshot.config.settings.ui_mode == UiMode::Simple)
            .build(app)
            .map_err(|e| format!("创建傻瓜模式菜单项失败: {}", e))?;
    let env_sync_item = CheckMenuItemBuilder::with_id("toggle_env_sync", "自动同步环境变量")
        .checked(snapshot.config.settings.sync_env_vars)
        .build(app)
        .map_err(|e| format!("创建环境变量同步菜单项失败: {}", e))?;
    let autostart_item = CheckMenuItemBuilder::with_id("toggle_autostart", "开机自启动")
        .checked(snapshot.config.settings.auto_start)
        .build(app)
        .map_err(|e| format!("创建自启动菜单项失败: {}", e))?;
    let quit_item = MenuItemBuilder::with_id("quit", "退出 ProxySwitch")
        .build(app)
        .map_err(|e| format!("创建退出菜单项失败: {}", e))?;

    let menu = builder
        .separator()
        .item(&refresh_item)
        .item(&show_item)
        .item(&simple_mode_item)
        .item(&env_sync_item)
        .item(&autostart_item)
        .separator()
        .item(&quit_item)
        .build()
        .map_err(|e| format!("构建托盘菜单失败: {}", e))?;

    tray.set_menu(Some(menu))
        .map_err(|e| format!("更新托盘菜单失败: {}", e))?;
    tray.set_icon(Some(build_tray_icon(visual)))
        .map_err(|e| format!("更新托盘图标失败: {}", e))?;
    tray.set_tooltip(Some(format!("ProxySwitch - {}", status_label)))
        .map_err(|e| format!("更新托盘提示失败: {}", e))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_tray_icon_produces_valid_rgba_for_all_states() {
        for state in [
            TrayVisualState::Direct,
            TrayVisualState::ActiveOnline,
            TrayVisualState::ActiveWarning,
        ] {
            let img = build_tray_icon(state);
            assert_eq!(img.width(), 32);
            assert_eq!(img.height(), 32);
            assert_eq!(img.rgba().len(), 32 * 32 * 4);
            assert!(img.rgba().chunks_exact(4).any(|px| px[3] > 200));
        }
    }
}
