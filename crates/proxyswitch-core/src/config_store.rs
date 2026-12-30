use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::{
    AppConfig, AppSettings, ManualProxyConfig, ProxyMode, ProxyProfile, SystemProxyState,
    DEFAULT_BYPASS_LIST,
};
use crate::proxy_win::{find_matching_profile, format_proxy_server, profile_from_system_state};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportBundle {
    pub version: u32,
    pub exported_at: String,
    pub profiles: Vec<ProxyProfile>,
}

/// Built-in default preset list on first launch.
pub fn default_profiles() -> Vec<ProxyProfile> {
    vec![
        ProxyProfile {
            id: "direct".to_string(),
            name: "直连（关闭代理）".to_string(),
            description: "关闭 Windows 系统代理，所有流量直接连接网络".to_string(),
            color: "#64748b".to_string(),
            mode: ProxyMode::Direct,
            manual: None,
            pac: None,
            builtin_direct: true,
            app_identity: None,
        },
        ProxyProfile {
            id: "clash-7890".to_string(),
            name: "Clash / Mihomo".to_string(),
            description: "Clash / Mihomo 常见混合端口".to_string(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: 7890,
                http_host: "127.0.0.1".to_string(),
                http_port: Some(7890),
                https_host: "127.0.0.1".to_string(),
                https_port: Some(7890),
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(7890),
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
            }),
            pac: None,
            builtin_direct: false,
            app_identity: None,
        },
        ProxyProfile {
            id: "clash-verge-7897".to_string(),
            name: "Clash Verge".to_string(),
            description: "Clash Verge Rev 默认混合端口".to_string(),
            color: "#6366f1".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: 7897,
                http_host: "127.0.0.1".to_string(),
                http_port: Some(7897),
                https_host: "127.0.0.1".to_string(),
                https_port: Some(7897),
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(7897),
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
            }),
            pac: None,
            builtin_direct: false,
            app_identity: None,
        },
        ProxyProfile {
            id: "v2rayn-10808".to_string(),
            name: "v2rayN".to_string(),
            description: "v2rayN 常见本地代理端口".to_string(),
            color: "#10b981".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: 10808,
                http_host: "127.0.0.1".to_string(),
                http_port: Some(10809),
                https_host: "127.0.0.1".to_string(),
                https_port: Some(10809),
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(10808),
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
            }),
            pac: None,
            builtin_direct: false,
            app_identity: None,
        },
    ]
}

fn ensure_builtin_direct(profiles: &mut Vec<ProxyProfile>) {
    if let Some(idx) = profiles
        .iter()
        .position(|p| p.builtin_direct || p.id == "direct")
    {
        profiles[idx].id = "direct".to_string();
        profiles[idx].mode = ProxyMode::Direct;
        profiles[idx].builtin_direct = true;
        profiles[idx].manual = None;
        profiles[idx].pac = None;
        if idx != 0 {
            let direct = profiles.remove(idx);
            profiles.insert(0, direct);
        }
    } else {
        profiles.insert(0, default_profiles().remove(0));
    }
}

fn migrate_legacy_config_if_needed(path: &Path) {
    if path.exists() {
        return;
    }
    let Some(legacy_path) = path
        .parent()
        .and_then(|p| p.parent())
        .map(|base| base.join("com.proxyswitch.app").join("config.json"))
    else {
        return;
    };
    if !legacy_path.is_file() {
        return;
    }
    let Ok(raw) = fs::read_to_string(&legacy_path) else {
        return;
    };
    if serde_json::from_str::<AppConfig>(&raw).is_err() {
        return;
    }
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let _ = fs::copy(&legacy_path, path);
}

/// Remove inactive auto-discovered profiles accidentally bound to known non-proxy apps
/// (e.g. Gemini / Codex OAuth callback listeners). Never removes active or builtin presets.
pub fn cleanup_polluted_non_proxy_presets(
    profiles: &mut Vec<ProxyProfile>,
    current_sys: &SystemProxyState,
) -> bool {
    let active_id = find_matching_profile(profiles, current_sys, None);
    let active_server = (current_sys.effective_mode == ProxyMode::Manual)
        .then(|| {
            let parsed = crate::proxy_win::parse_proxy_server(
                &current_sys.proxy_server,
                &current_sys.proxy_override,
            );
            format_proxy_server(&parsed).ok()
        })
        .flatten();
    let before = profiles.len();
    profiles.retain(|p| {
        if p.builtin_direct || p.mode != ProxyMode::Manual {
            return true;
        }
        if active_id.as_deref() == Some(p.id.as_str()) {
            return true;
        }
        if let Some(ref srv) = active_server {
            if crate::proxy_win::canonical_server_for_profile(p).as_deref() == Some(srv.as_str()) {
                return true;
            }
        }
        let Some(identity) = p.app_identity.as_ref() else {
            return true;
        };
        let is_polluted = crate::vpn_scanner::is_known_non_proxy_app(
            &identity.app_name,
            identity.exe_path.as_deref(),
        ) || crate::vpn_scanner::is_known_non_proxy_app(
            &identity.core_name,
            identity.exe_path.as_deref(),
        );
        !is_polluted
    });
    profiles.len() != before
}

/// Load config from disk, or initialize defaults (and auto-capture active system proxy if unmatched).
pub fn load_or_init_config(path: &Path, current_sys: &SystemProxyState) -> AppConfig {
    migrate_legacy_config_if_needed(path);
    if path.exists() {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
                ensure_builtin_direct(&mut cfg.profiles);
                if cfg.settings.poll_interval_secs == 0 {
                    cfg.settings.poll_interval_secs = 3;
                }
                if cleanup_polluted_non_proxy_presets(&mut cfg.profiles, current_sys) {
                    let _ = save_config(path, &cfg);
                }
                return cfg;
            }
        }
    }

    let mut profiles = default_profiles();
    if current_sys.effective_mode != ProxyMode::Direct
        && find_matching_profile(&profiles, current_sys, None).is_none()
    {
        if let Ok(captured) = profile_from_system_state(
            Uuid::new_v4().to_string(),
            "当前系统代理（自动捕获）".to_string(),
            "#f59e0b".to_string(),
            current_sys,
        ) {
            profiles.insert(1, captured);
        }
    }

    let matched = find_matching_profile(&profiles, current_sys, None);
    let cfg = AppConfig {
        version: 1,
        last_applied_profile_id: matched,
        profiles,
        settings: AppSettings::default(),
    };
    let _ = save_config(path, &cfg);
    cfg
}

/// Persist AppConfig atomically using a temporary file and rename.
pub fn save_config(path: &Path, config: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {}", e))?;
    }
    let json =
        serde_json::to_string_pretty(config).map_err(|e| format!("序列化配置失败: {}", e))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|e| format!("写入临时配置文件失败: {}", e))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path).map_err(|e| format!("保存配置文件失败: {}", e))?;
    Ok(())
}

/// Validate a profile before saving or importing.
pub fn validate_profile(profile: &ProxyProfile) -> Result<(), String> {
    if profile.name.trim().is_empty() {
        return Err("预设名称不能为空".to_string());
    }
    match profile.mode {
        ProxyMode::Direct => Ok(()),
        ProxyMode::Manual => {
            let cfg = profile
                .manual
                .as_ref()
                .ok_or_else(|| "手动代理模式缺少配置内容".to_string())?;
            format_proxy_server(cfg).map(|_| ())
        }
        ProxyMode::Pac => {
            let url = profile
                .pac
                .as_ref()
                .map(|p| p.url.trim())
                .unwrap_or_default();
            if url.is_empty() {
                return Err("PAC 脚本地址不能为空".to_string());
            }
            Ok(())
        }
    }
}

pub fn build_export_json(profiles: &[ProxyProfile]) -> Result<String, String> {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string());
    let exportable: Vec<ProxyProfile> = profiles
        .iter()
        .filter(|p| !p.builtin_direct)
        .cloned()
        .collect();
    let bundle = ExportBundle {
        version: 1,
        exported_at: ts,
        profiles: exportable,
    };
    serde_json::to_string_pretty(&bundle).map_err(|e| format!("生成导出 JSON 失败: {}", e))
}

/// Parse an exported JSON bundle (or raw Vec<ProxyProfile>) and merge into config.
pub fn merge_imported_json(
    config: &mut AppConfig,
    raw_json: &str,
) -> Result<(usize, usize), String> {
    let imported: Vec<ProxyProfile> = if let Ok(bundle) =
        serde_json::from_str::<ExportBundle>(raw_json)
    {
        bundle.profiles
    } else if let Ok(list) = serde_json::from_str::<Vec<ProxyProfile>>(raw_json) {
        list
    } else {
        return Err("无法解析导入文件：请确认这是 ProxySwitch 导出的有效 JSON 文件".to_string());
    };

    let mut added = 0usize;
    let mut updated = 0usize;

    for mut item in imported {
        if item.builtin_direct || item.id == "direct" || item.mode == ProxyMode::Direct {
            continue;
        }
        validate_profile(&item)?;
        if item.id.trim().is_empty() {
            item.id = Uuid::new_v4().to_string();
        }
        item.builtin_direct = false;

        if let Some(existing) = config
            .profiles
            .iter_mut()
            .find(|p| p.id == item.id && !p.builtin_direct)
        {
            *existing = item;
            updated += 1;
        } else {
            config.profiles.push(item);
            added += 1;
        }
    }

    ensure_builtin_direct(&mut config.profiles);
    Ok((added, updated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::PacProxyConfig;

    #[test]
    fn first_run_captures_unmatched_system_proxy() {
        let dir = std::env::temp_dir().join(format!("proxyswitch_test_{}", Uuid::new_v4()));
        let path = dir.join("config.json");
        let sys = SystemProxyState {
            proxy_enable: true,
            proxy_server: "127.0.0.1:9999".to_string(),
            proxy_override: "localhost;<local>".to_string(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Manual,
        };

        let cfg = load_or_init_config(&path, &sys);
        assert!(cfg.profiles.iter().any(|p| p.builtin_direct));
        assert!(cfg
            .profiles
            .iter()
            .any(|p| p.name.contains("自动捕获") && p.manual.as_ref().unwrap().port == 9999));

        // Reloading preserves persisted profiles
        let reloaded = load_or_init_config(&path, &sys);
        assert_eq!(reloaded.profiles.len(), cfg.profiles.len());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_and_import_roundtrip_merges_cleanly() {
        let mut cfg = AppConfig {
            version: 1,
            last_applied_profile_id: None,
            profiles: default_profiles(),
            settings: AppSettings::default(),
        };
        let extra = ProxyProfile {
            id: "custom-pac".to_string(),
            name: "公司 PAC".to_string(),
            description: String::new(),
            color: "#8b5cf6".to_string(),
            mode: ProxyMode::Pac,
            manual: None,
            pac: Some(PacProxyConfig {
                url: "http://127.0.0.1:8080/proxy.pac".to_string(),
            }),
            builtin_direct: false,
            app_identity: None,
        };
        let json = build_export_json(&[cfg.profiles[0].clone(), extra]).unwrap();
        let (added, updated) = merge_imported_json(&mut cfg, &json).unwrap();
        assert_eq!(added, 1);
        assert_eq!(updated, 0);

        // Re-importing same ID updates instead of duplicating
        let (added2, updated2) = merge_imported_json(&mut cfg, &json).unwrap();
        assert_eq!(added2, 0);
        assert_eq!(updated2, 1);
    }

    #[test]
    fn migrates_legacy_config_dir_when_new_path_missing() {
        let base = std::env::temp_dir().join(format!("proxyswitch_mig_{}", Uuid::new_v4()));
        let legacy_dir = base.join("com.proxyswitch.app");
        let new_dir = base.join("com.proxyswitch.desktop");
        let legacy_path = legacy_dir.join("config.json");
        let new_path = new_dir.join("config.json");

        let mut legacy_cfg = AppConfig {
            version: 1,
            last_applied_profile_id: Some("custom-1".to_string()),
            profiles: default_profiles(),
            settings: AppSettings::default(),
        };
        legacy_cfg.profiles.push(ProxyProfile {
            id: "custom-1".to_string(),
            name: "Legacy VPN".to_string(),
            description: String::new(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Pac,
            manual: None,
            pac: Some(PacProxyConfig {
                url: "http://127.0.0.1:8080/proxy.pac".to_string(),
            }),
            builtin_direct: false,
            app_identity: None,
        });
        save_config(&legacy_path, &legacy_cfg).unwrap();

        let sys = SystemProxyState {
            proxy_enable: false,
            proxy_server: String::new(),
            proxy_override: String::new(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Direct,
        };
        let loaded = load_or_init_config(&new_path, &sys);
        assert!(new_path.is_file());
        assert!(legacy_path.is_file());
        assert!(loaded.profiles.iter().any(|p| p.id == "custom-1"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn cleans_inactive_polluted_non_proxy_presets_only() {
        use crate::models::AppIdentity;

        let mut profiles = default_profiles();
        profiles.push(ProxyProfile {
            id: "polluted-gemini".to_string(),
            name: "Gemini".to_string(),
            description: "进程 Gemini.exe".to_string(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: 54321,
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: Some(AppIdentity {
                app_key: "gemini".to_string(),
                app_name: "Gemini".to_string(),
                core_name: "Gemini.exe".to_string(),
                exe_path: Some(r"C:\Users\u\AppData\Local\Google\Gemini\Gemini.exe".to_string()),
            }),
        });
        profiles.push(ProxyProfile {
            id: "active-codex".to_string(),
            name: "codex".to_string(),
            description: "进程 codex.exe".to_string(),
            color: "#10b981".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: 1455,
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: Some(AppIdentity {
                app_key: "codex".to_string(),
                app_name: "codex".to_string(),
                core_name: "codex.exe".to_string(),
                exe_path: Some(r"C:\Users\u\AppData\Local\OpenAI\Codex\codex.exe".to_string()),
            }),
        });
        let sys = SystemProxyState {
            proxy_enable: true,
            proxy_server: "127.0.0.1:1455".to_string(),
            proxy_override: String::new(),
            auto_config_url: String::new(),
            effective_mode: ProxyMode::Manual,
        };
        assert!(cleanup_polluted_non_proxy_presets(&mut profiles, &sys));
        assert!(!profiles.iter().any(|p| p.id == "polluted-gemini"));
        assert!(profiles.iter().any(|p| p.id == "active-codex"));
        assert!(profiles.iter().any(|p| p.id == "clash-7890"));
    }

    #[test]
    fn v021_config_defaults_updater_settings_without_version_bump() {
        let raw = r#"{
            "version": 1,
            "lastAppliedProfileId": "direct",
            "profiles": [],
            "settings": {
                "theme": "dark",
                "minimizeToTray": true,
                "autoStart": false,
                "startMinimized": true,
                "pollIntervalSecs": 3,
                "syncEnvVars": true,
                "uiMode": "simple"
            }
        }"#;
        let cfg: AppConfig = serde_json::from_str(raw).unwrap();
        assert_eq!(cfg.version, 1);
        assert!(cfg.settings.auto_update);
        assert_eq!(cfg.settings.update_mirror_url, "");
        assert_eq!(cfg.settings.skipped_update_version, None);

        let dir = std::env::temp_dir().join(format!("proxyswitch_cfg_v030_{}", Uuid::new_v4()));
        let path = dir.join("config.json");
        save_config(&path, &cfg).unwrap();
        let reloaded: AppConfig =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(reloaded.version, 1);
        assert!(reloaded.settings.auto_update);
        assert_eq!(reloaded.settings.update_mirror_url, "");
        assert_eq!(reloaded.settings.skipped_update_version, None);
        let _ = fs::remove_dir_all(&dir);
    }
}
