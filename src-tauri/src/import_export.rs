use crate::{
    config_store::save_config,
    runtime::{build_snapshot, cached_running_vpns, publish_snapshot},
    AppRuntimeState,
};
use std::sync::Mutex;
use tauri::{AppHandle, State};

use crate::{
    app_identity::profile_matches_app_identity,
    config_store::{build_export_json, merge_imported_json, validate_profile},
    models::{ImportResult, ProxyMode, ProxyProfile, ScanReport},
    proxy_win::canonical_server_for_profile,
    vpn_scanner,
};
use uuid::Uuid;
#[tauri::command]
pub(crate) async fn export_profiles_dialog(
    state: State<'_, Mutex<AppRuntimeState>>,
) -> Result<Option<String>, String> {
    let json = {
        let guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        build_export_json(&guard.config.profiles)?
    };

    let chosen = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title("导出代理预设配置")
            .set_file_name("proxyswitch-profiles.json")
            .add_filter("JSON 配置文件", &["json"])
            .save_file()
    })
    .await
    .map_err(|e| format!("打开导出窗口失败: {}", e))?;

    let Some(path) = chosen else {
        return Ok(None);
    };

    std::fs::write(&path, json).map_err(|e| format!("写入导出文件失败: {}", e))?;
    Ok(Some(path.to_string_lossy().to_string()))
}

#[tauri::command]
pub(crate) async fn import_profiles_dialog(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
) -> Result<Option<ImportResult>, String> {
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title("导入代理预设配置")
            .add_filter("JSON 配置文件", &["json"])
            .pick_file()
    })
    .await
    .map_err(|e| format!("打开导入窗口失败: {}", e))?;

    let Some(path) = chosen else {
        return Ok(None);
    };

    let raw = std::fs::read_to_string(&path).map_err(|e| format!("读取导入文件失败: {}", e))?;

    let result = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        let (added_count, updated_count) = merge_imported_json(&mut guard.config, &raw)?;
        save_config(&guard.config_path, &guard.config)?;
        let running_vpns = cached_running_vpns(&guard);
        let snapshot = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snapshot.clone());
        ImportResult {
            added_count,
            updated_count,
            snapshot,
        }
    };

    publish_snapshot(&app, &result.snapshot);
    Ok(Some(result))
}

#[tauri::command]
pub(crate) async fn scan_vpns(
    state: State<'_, Mutex<AppRuntimeState>>,
    include_configs: bool,
) -> Result<ScanReport, String> {
    let existing_profiles = {
        let guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.config.profiles.clone()
    };

    tauri::async_runtime::spawn_blocking(move || {
        vpn_scanner::scan_vpns(&existing_profiles, include_configs)
    })
    .await
    .map_err(|e| format!("扫描本机 VPN 失败: {}", e))
}

#[tauri::command]
pub(crate) fn import_discovered_profiles(
    app: AppHandle,
    state: State<'_, Mutex<AppRuntimeState>>,
    profiles: Vec<ProxyProfile>,
) -> Result<ImportResult, String> {
    let result = {
        let mut guard = state.lock().map_err(|_| "状态锁异常".to_string())?;
        guard.invalidate_scans();
        let mut added_count = 0usize;

        for mut item in profiles {
            if item.mode == ProxyMode::Direct || item.builtin_direct {
                continue;
            }
            validate_profile(&item)?;
            if let Some(target_server) = canonical_server_for_profile(&item) {
                let exists = guard.config.profiles.iter().any(|existing| {
                    if canonical_server_for_profile(existing).as_deref()
                        != Some(target_server.as_str())
                    {
                        return false;
                    }
                    if let Some(cand_id) = item.app_identity.as_ref() {
                        profile_matches_app_identity(existing, cand_id)
                    } else {
                        true
                    }
                });
                if exists {
                    continue;
                }
            }
            item.id = Uuid::new_v4().to_string();
            item.builtin_direct = false;
            guard.config.profiles.push(item);
            added_count += 1;
        }

        if added_count > 0 {
            save_config(&guard.config_path, &guard.config)?;
        }
        let running_vpns = cached_running_vpns(&guard);
        let snapshot = build_snapshot(&mut guard.config, running_vpns)?;
        guard.last_snapshot = Some(snapshot.clone());
        ImportResult {
            added_count,
            updated_count: 0,
            snapshot,
        }
    };

    if result.added_count > 0 {
        publish_snapshot(&app, &result.snapshot);
    }
    Ok(result)
}
