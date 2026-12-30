use crate::models::{AppSnapshot, PortProbeStatus, ProxyMode, UiMode};
use crate::updater::{UpdatePhase, UpdateState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayVisualState {
    Direct,
    ActiveOnline,
    ActiveWarning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayMenuItem {
    Header {
        id: String,
        label: String,
    },
    Action {
        id: String,
        label: String,
    },
    Check {
        id: String,
        label: String,
        checked: bool,
    },
    Separator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuModel {
    pub visual: TrayVisualState,
    pub status_label: String,
    pub tooltip: String,
    pub items: Vec<TrayMenuItem>,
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
pub fn build_tray_icon_rgba(state: TrayVisualState) -> (Vec<u8>, u32, u32) {
    let size = 32u32;
    let s = size as f32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    let margin = s * 0.06;
    let radius = s * 0.24;
    let half = s * 0.5;
    let box_half = half - margin - radius;
    let stroke = (s * 0.055).max(1.1);

    let (dot_r, dot_g, dot_b) = match state {
        TrayVisualState::Direct => (100.0f32, 116.0f32, 139.0f32),
        TrayVisualState::ActiveOnline => (34.0f32, 197.0f32, 94.0f32),
        TrayVisualState::ActiveWarning => (245.0f32, 158.0f32, 11.0f32),
    };
    let dot_cx = 25.5f32;
    let dot_cy = 25.5f32;
    let dot_radius = 4.2f32;
    let halo_radius = dot_radius + 1.4f32;

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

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

    (rgba, size, size)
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

pub fn build_tray_menu_model(
    snapshot: &AppSnapshot,
    update_state: Option<&UpdateState>,
    app_label: &str,
) -> TrayMenuModel {
    let (visual, status_label) = determine_tray_visual(snapshot);
    let mut items = vec![
        TrayMenuItem::Header {
            id: "status-header".to_string(),
            label: format!("当前：{}", status_label),
        },
        TrayMenuItem::Separator,
    ];

    if let Some(u) = update_state {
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
                items.push(TrayMenuItem::Action {
                    id: "open_update".to_string(),
                    label,
                });
                items.push(TrayMenuItem::Separator);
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

        items.push(TrayMenuItem::Check {
            id: format!("profile:{}", profile.id),
            label,
            checked: is_active,
        });
    }

    items.push(TrayMenuItem::Separator);
    items.push(TrayMenuItem::Action {
        id: "refresh".to_string(),
        label: "刷新状态".to_string(),
    });
    items.push(TrayMenuItem::Action {
        id: "show".to_string(),
        label: "打开主界面".to_string(),
    });
    items.push(TrayMenuItem::Check {
        id: "toggle_simple_mode".to_string(),
        label: "简易模式（自动适配 VPN）".to_string(),
        checked: snapshot.config.settings.ui_mode == UiMode::Simple,
    });
    items.push(TrayMenuItem::Check {
        id: "toggle_env_sync".to_string(),
        label: "自动同步环境变量".to_string(),
        checked: snapshot.config.settings.sync_env_vars,
    });
    items.push(TrayMenuItem::Check {
        id: "toggle_autostart".to_string(),
        label: "开机自启动".to_string(),
        checked: snapshot.config.settings.auto_start,
    });
    items.push(TrayMenuItem::Separator);
    items.push(TrayMenuItem::Action {
        id: "quit".to_string(),
        label: format!("退出 {}", app_label),
    });

    TrayMenuModel {
        visual,
        tooltip: format!("{} - {}", app_label, status_label),
        status_label,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_tray_icon_rgba_produces_valid_rgba_for_all_states() {
        for state in [
            TrayVisualState::Direct,
            TrayVisualState::ActiveOnline,
            TrayVisualState::ActiveWarning,
        ] {
            let (rgba, w, h) = build_tray_icon_rgba(state);
            assert_eq!(w, 32);
            assert_eq!(h, 32);
            assert_eq!(rgba.len(), 32 * 32 * 4);
            assert!(rgba.chunks_exact(4).any(|px| px[3] > 200));
        }
    }
}
