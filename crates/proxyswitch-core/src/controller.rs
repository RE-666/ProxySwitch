use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use uuid::Uuid;

use crate::app_identity::{profile_matches_app_identity, ResolvedAppInfo};
use crate::autostart::{is_autostart_enabled, set_autostart};
use crate::config_store::{
    build_export_json, load_or_init_config, merge_imported_json, save_config, validate_profile,
};
use crate::edition::AppEdition;
use crate::env_win::{clear_proxy_env, read_env_proxy, sync_env_with_system};
use crate::models::{
    self, ActiveProxyOwner, AppConfig, AppIdentity, AppSettings, AppSnapshot, ApplyResult,
    ImportResult, PortProbeStatus, ProfileStatus, ProxyMode, ProxyProfile, RunningVpnInfo,
    ScanReport, SystemProxyState, UiMode,
};
use crate::port_check::{probe_all_profiles_with_owners, probe_profile_with_owners};
use crate::proxy_win::{
    apply_profile_to_system, canonical_server_for_profile, extract_local_system_proxy_ports,
    find_matching_profile, profile_from_system_state, read_system_proxy,
};
use crate::simple_mode::{collect_simple_scan, reconcile_simple_mode, reconcile_simple_with_scan};
use crate::state::AppRuntimeState;
use crate::updater::{UpdateManager, UpdateState};
use crate::vpn_scanner::{self, snapshot_local_port_owners};

#[derive(Debug, Clone)]
pub enum CoreEvent {
    SnapshotUpdated(AppSnapshot),
    UpdateStateChanged(UpdateState),
    OpenUpdateModal,
    ShowMainWindow,
    RequestExit,
}

pub type EventSink = Arc<dyn Fn(CoreEvent) + Send + Sync>;

pub fn resolve_active_proxy_owner(
    sys: &SystemProxyState,
    owners: &HashMap<u16, ResolvedAppInfo>,
) -> Option<ActiveProxyOwner> {
    let local_ports = extract_local_system_proxy_ports(sys);
    if local_ports.is_empty() {
        return None;
    }
    let primary = local_ports.iter().find_map(|p| owners.get(p))?;
    let owner_ports: Vec<u16> = local_ports
        .into_iter()
        .filter(|p| owners.get(p).is_some_and(|o| o.pid == primary.pid))
        .collect();

    Some(ActiveProxyOwner {
        app_key: primary.app_key.clone(),
        app_name: primary.app_name.clone(),
        core_name: primary.core_name.clone(),
        exe_path: primary.host_exe_path.clone(),
        icon_data_url: primary.icon_data_url.clone(),
        pid: primary.pid,
        ports: owner_ports,
    })
}

pub fn build_snapshot_with_owners(
    config: &mut AppConfig,
    running_vpns: Vec<RunningVpnInfo>,
    port_owners: &HashMap<u16, ResolvedAppInfo>,
) -> Result<AppSnapshot, String> {
    let statuses = probe_all_profiles_with_owners(&config.profiles, port_owners);
    snapshot_from_probes(config, running_vpns, port_owners, statuses)
}

pub fn snapshot_from_probes(
    config: &mut AppConfig,
    mut running_vpns: Vec<RunningVpnInfo>,
    port_owners: &vpn_scanner::Owners,
    port_statuses: Vec<models::ProfileStatus>,
) -> Result<AppSnapshot, String> {
    config.settings.auto_start = is_autostart_enabled();
    let system_state = read_system_proxy()?;
    let env_state = read_env_proxy(&system_state).unwrap_or_default();
    let active_proxy_owner = resolve_active_proxy_owner(&system_state, port_owners);
    let matched_profile_id =
        find_matching_profile(&config.profiles, &system_state, active_proxy_owner.as_ref());
    let external_modified =
        system_state.effective_mode != ProxyMode::Direct && matched_profile_id.is_none();

    for vpn in &mut running_vpns {
        vpn.active = matched_profile_id.as_deref() == Some(vpn.profile_id.as_str());
    }

    Ok(AppSnapshot {
        config: config.clone(),
        system_state,
        env_state,
        matched_profile_id,
        external_modified,
        port_statuses,
        running_vpns,
        active_proxy_owner,
    })
}

pub fn build_snapshot(
    config: &mut AppConfig,
    running_vpns: Vec<RunningVpnInfo>,
) -> Result<AppSnapshot, String> {
    let port_owners = snapshot_local_port_owners();
    build_snapshot_with_owners(config, running_vpns, &port_owners)
}

pub fn cached_running_vpns(guard: &AppRuntimeState) -> Vec<RunningVpnInfo> {
    guard
        .last_snapshot
        .as_ref()
        .map(|s| s.running_vpns.clone())
        .unwrap_or_default()
}

pub struct CoreController {
    edition: AppEdition,
    runtime: Arc<Mutex<AppRuntimeState>>,
    updater: Arc<UpdateManager>,
    sink: EventSink,
    rt_handle: tokio::runtime::Handle,
}

impl CoreController {
    pub fn bootstrap(
        edition: AppEdition,
        data_dir: PathBuf,
        cache_dir: PathBuf,
        sink: EventSink,
        rt_handle: tokio::runtime::Handle,
    ) -> Result<(Arc<Self>, AppSnapshot), String> {
        let config_path = data_dir.join("config.json");
        let sys = read_system_proxy().unwrap_or(SystemProxyState {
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

        let runtime = Arc::new(Mutex::new(AppRuntimeState {
            config,
            config_path,
            revision: 0,
            last_snapshot: Some(initial_snapshot.clone()),
        }));
        let updater = Arc::new(UpdateManager::new(edition, cache_dir));

        let controller = Arc::new(Self {
            edition,
            runtime,
            updater,
            sink,
            rt_handle,
        });
        Ok((controller, initial_snapshot))
    }

    pub fn edition(&self) -> AppEdition {
        self.edition
    }

    pub fn runtime(&self) -> &Arc<Mutex<AppRuntimeState>> {
        &self.runtime
    }

    pub fn updater(&self) -> &Arc<UpdateManager> {
        &self.updater
    }

    pub fn is_latest_snapshot(&self, snapshot: &AppSnapshot) -> bool {
        self.runtime
            .lock()
            .is_ok_and(|g| g.last_snapshot.as_ref() == Some(snapshot))
    }

    pub fn last_snapshot(&self) -> Option<AppSnapshot> {
        self.runtime
            .lock()
            .ok()
            .and_then(|g| g.last_snapshot.clone())
    }

    pub fn publish_snapshot(&self, snapshot: &AppSnapshot) {
        (self.sink)(CoreEvent::SnapshotUpdated(snapshot.clone()));
        self.updater.notify_proxy_state(
            Arc::clone(&self.runtime),
            Arc::clone(&self.sink),
            self.rt_handle.clone(),
            snapshot.system_state.effective_mode,
        );
    }

    pub fn get_snapshot(&self) -> Result<AppSnapshot, String> {
        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot(&mut guard.config, running_vpns)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };
        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn apply_profile(&self, profile_id: &str) -> Result<ApplyResult, String> {
        let (snapshot, port_offline_warning, port_occupied_by, env_synced, env_changed) = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            let target_profile = guard
                .config
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .cloned()
                .ok_or_else(|| "未找到指定的代理预设".to_string())?;
            guard.invalidate_scans();
            let sync_enabled = guard.config.settings.sync_env_vars;
            let sys = apply_profile_to_system(&target_profile)?;
            if guard.config.settings.ui_mode == UiMode::Simple
                && target_profile.mode == ProxyMode::Direct
            {
                guard.config.settings.ui_mode = UiMode::Standard;
            }
            guard.config.last_applied_profile_id = Some(profile_id.to_string());
            save_config(&guard.config_path, &guard.config)?;
            let (env_synced, env_changed) = if sync_enabled {
                let (_, changed) = sync_env_with_system(&sys)?;
                (true, changed)
            } else {
                (false, false)
            };

            let running_vpns = cached_running_vpns(&guard);
            let snapshot = build_snapshot(&mut guard.config, running_vpns)?;
            let (port_offline_warning, port_occupied_by) =
                if target_profile.mode == ProxyMode::Manual {
                    let st = snapshot
                        .port_statuses
                        .iter()
                        .find(|s| s.profile_id == profile_id);
                    let offline = st
                        .map(|s| {
                            s.port_status == PortProbeStatus::Offline
                                || s.port_status == PortProbeStatus::Partial
                        })
                        .unwrap_or(false);
                    let occupied = st
                        .filter(|s| s.port_status == PortProbeStatus::OccupiedByOther)
                        .and_then(|s| s.occupied_by_name.clone());
                    (offline, occupied)
                } else {
                    (false, None)
                };
            guard.last_snapshot = Some(snapshot.clone());
            (
                snapshot,
                port_offline_warning,
                port_occupied_by,
                env_synced,
                env_changed,
            )
        };

        self.publish_snapshot(&snapshot);
        Ok(ApplyResult {
            snapshot,
            port_offline_warning,
            port_occupied_by,
            env_synced,
            env_changed,
        })
    }

    pub fn save_profile(&self, mut profile: ProxyProfile) -> Result<AppSnapshot, String> {
        validate_profile(&profile)?;
        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            let sys_now = read_system_proxy()?;
            let owners = snapshot_local_port_owners();
            let active_owner = resolve_active_proxy_owner(&sys_now, &owners);
            let was_active =
                find_matching_profile(&guard.config.profiles, &sys_now, active_owner.as_ref())
                    .as_deref()
                    == Some(profile.id.as_str());

            let mut is_builtin_direct = false;
            if let Some(existing) = guard
                .config
                .profiles
                .iter_mut()
                .find(|p| p.id == profile.id)
            {
                if existing.builtin_direct {
                    is_builtin_direct = true;
                    existing.name = profile.name.trim().to_string();
                    existing.description = profile.description.trim().to_string();
                    existing.color = profile.color.clone();
                } else {
                    profile.builtin_direct = false;
                    *existing = profile.clone();
                }
            } else {
                if profile.id.trim().is_empty() {
                    profile.id = Uuid::new_v4().to_string();
                }
                profile.builtin_direct = false;
                guard.config.profiles.push(profile.clone());
            }

            save_config(&guard.config_path, &guard.config)?;
            if was_active && !is_builtin_direct {
                if let Ok(sys) = apply_profile_to_system(&profile) {
                    if guard.config.settings.sync_env_vars {
                        let _ = sync_env_with_system(&sys);
                    }
                }
            }
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot_with_owners(&mut guard.config, running_vpns, &owners)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn delete_profile(&self, profile_id: &str) -> Result<AppSnapshot, String> {
        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            let target = guard
                .config
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| "未找到该预设".to_string())?;
            if target.builtin_direct {
                return Err("内置直连预设不可删除".to_string());
            }
            guard.config.profiles.retain(|p| p.id != profile_id);
            if guard.config.last_applied_profile_id.as_deref() == Some(profile_id) {
                guard.config.last_applied_profile_id = None;
            }
            save_config(&guard.config_path, &guard.config)?;
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot(&mut guard.config, running_vpns)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn duplicate_profile(&self, profile_id: &str) -> Result<AppSnapshot, String> {
        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            let idx = guard
                .config
                .profiles
                .iter()
                .position(|p| p.id == profile_id)
                .ok_or_else(|| "未找到要复制的预设".to_string())?;
            let source = &guard.config.profiles[idx];
            if source.builtin_direct {
                return Err("内置直连预设不支持复制".to_string());
            }
            let mut copy = source.clone();
            copy.id = Uuid::new_v4().to_string();
            copy.name = format!("{} (副本)", source.name);
            copy.builtin_direct = false;
            guard.config.profiles.insert(idx + 1, copy);
            save_config(&guard.config_path, &guard.config)?;
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot(&mut guard.config, running_vpns)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn import_from_system(&self, name: Option<String>) -> Result<AppSnapshot, String> {
        let sys = read_system_proxy()?;
        let owners = snapshot_local_port_owners();
        let active_owner = resolve_active_proxy_owner(&sys, &owners);

        let custom_name = name.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let label = custom_name.unwrap_or_else(|| match sys.effective_mode {
            ProxyMode::Manual => {
                if let Some(ref owner) = active_owner {
                    owner.app_name.clone()
                } else {
                    format!("系统代理 ({})", sys.proxy_server.trim())
                }
            }
            ProxyMode::Pac => "系统 PAC 代理".to_string(),
            ProxyMode::Direct => "直连".to_string(),
        });

        let mut profile = profile_from_system_state(
            Uuid::new_v4().to_string(),
            label,
            "#f59e0b".to_string(),
            &sys,
        )?;
        if let Some(owner) = active_owner {
            profile.description = format!("内核 {}（系统代理捕获）", owner.core_name);
            profile.app_identity = Some(AppIdentity {
                app_key: owner.app_key,
                app_name: owner.app_name,
                core_name: owner.core_name,
                exe_path: owner.exe_path,
            });
        }

        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            guard.config.profiles.push(profile);
            save_config(&guard.config_path, &guard.config)?;
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot_with_owners(&mut guard.config, running_vpns, &owners)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn test_profile_ports(&self, profile: ProxyProfile) -> Result<ProfileStatus, String> {
        let owners = snapshot_local_port_owners();
        Ok(probe_profile_with_owners(&profile, &owners))
    }

    pub fn update_settings(&self, mut settings: AppSettings) -> Result<AppSnapshot, String> {
        settings.update_mirror_url =
            crate::updater::version::normalize_mirror_prefix(&settings.update_mirror_url)?
                .unwrap_or_default();
        let skipped_opt = settings.skipped_update_version.clone();

        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            set_autostart(settings.auto_start, settings.start_minimized)?;

            if settings.sync_env_vars {
                let sys = read_system_proxy()?;
                sync_env_with_system(&sys)?;
            }

            guard.config.settings = settings;
            if guard.config.settings.poll_interval_secs == 0 {
                guard.config.settings.poll_interval_secs = 3;
            }
            save_config(&guard.config_path, &guard.config)?;
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot(&mut guard.config, running_vpns)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        if let Some(updated_state) = self
            .updater
            .sync_skipped_from_settings(skipped_opt.as_deref())
        {
            (self.sink)(CoreEvent::UpdateStateChanged(updated_state));
        }

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn set_ui_mode(&self, mode: UiMode) -> Result<AppSnapshot, String> {
        {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            guard.config.settings.ui_mode = mode;
            save_config(&guard.config_path, &guard.config)?;
        }

        let snapshot = if mode == UiMode::Simple {
            reconcile_simple_mode(&self.runtime)?
        } else {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot(&mut guard.config, running_vpns)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn reconcile_simple_now(&self) -> Result<AppSnapshot, String> {
        let snapshot = reconcile_simple_mode(&self.runtime)?;
        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn sync_env_now(&self) -> Result<AppSnapshot, String> {
        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            let sys = read_system_proxy()?;
            sync_env_with_system(&sys)?;
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot(&mut guard.config, running_vpns)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn clear_env_vars(&self) -> Result<AppSnapshot, String> {
        let snapshot = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.invalidate_scans();
            let sys = read_system_proxy()?;
            clear_proxy_env(&sys)?;

            if guard.config.settings.sync_env_vars && sys.effective_mode == ProxyMode::Manual {
                guard.config.settings.sync_env_vars = false;
                save_config(&guard.config_path, &guard.config)?;
            }
            let running_vpns = cached_running_vpns(&guard);
            let snap = build_snapshot(&mut guard.config, running_vpns)?;
            guard.last_snapshot = Some(snap.clone());
            snap
        };

        self.publish_snapshot(&snapshot);
        Ok(snapshot)
    }

    pub fn export_profiles_dialog(&self) -> Result<Option<String>, String> {
        let json = {
            let guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            build_export_json(&guard.config.profiles)?
        };

        let chosen = rfd::FileDialog::new()
            .set_title("导出代理预设配置")
            .set_file_name("proxyswitch-profiles.json")
            .add_filter("JSON 配置文件", &["json"])
            .save_file();

        let Some(path) = chosen else {
            return Ok(None);
        };
        std::fs::write(&path, json).map_err(|e| format!("写入导出文件失败: {}", e))?;
        Ok(Some(path.to_string_lossy().to_string()))
    }

    pub fn import_profiles_dialog(&self) -> Result<Option<ImportResult>, String> {
        let chosen = rfd::FileDialog::new()
            .set_title("导入代理预设配置")
            .add_filter("JSON 配置文件", &["json"])
            .pick_file();

        let Some(path) = chosen else {
            return Ok(None);
        };
        let raw = std::fs::read_to_string(&path).map_err(|e| format!("读取导入文件失败: {}", e))?;

        let result = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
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

        self.publish_snapshot(&result.snapshot);
        Ok(Some(result))
    }

    pub fn scan_vpns(&self, include_configs: bool) -> Result<ScanReport, String> {
        let existing_profiles = {
            let guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.config.profiles.clone()
        };
        Ok(vpn_scanner::scan_vpns(&existing_profiles, include_configs))
    }

    pub fn import_discovered_profiles(
        &self,
        profiles: Vec<ProxyProfile>,
    ) -> Result<ImportResult, String> {
        let result = {
            let mut guard = self.runtime.lock().map_err(|_| "状态锁异常".to_string())?;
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
            self.publish_snapshot(&result.snapshot);
        }
        Ok(result)
    }

    pub fn quit_app(&self) {
        (self.sink)(CoreEvent::RequestExit);
    }

    pub fn get_update_state(&self) -> UpdateState {
        self.updater.snapshot()
    }

    pub async fn check_for_update(&self, manual: bool) -> Result<UpdateState, String> {
        self.updater
            .run_check_flow(&self.runtime, &self.sink, manual)
            .await
    }

    pub async fn download_update_now(&self) -> Result<UpdateState, String> {
        self.updater
            .download_update_now(&self.runtime, &self.sink)
            .await
    }

    pub fn install_downloaded_update(&self) -> Result<UpdateState, String> {
        self.updater.install_downloaded_update(&self.sink)
    }

    pub fn skip_update_version(&self, version: Option<String>) -> Result<UpdateState, String> {
        self.updater
            .skip_update_version(&self.runtime, &self.sink, version)
    }

    pub fn open_update_release_page(&self, url: Option<String>) -> Result<(), String> {
        self.updater.open_update_release_page(url)
    }

    pub fn handle_tray_action(self: &Arc<Self>, id: &str) {
        if let Some(profile_id) = id.strip_prefix("profile:") {
            let _ = self.apply_profile(profile_id);
        } else if id == "show" {
            (self.sink)(CoreEvent::ShowMainWindow);
        } else if id == "open_update" {
            (self.sink)(CoreEvent::ShowMainWindow);
            (self.sink)(CoreEvent::OpenUpdateModal);
        } else if id == "refresh" {
            let ctrl = Arc::clone(self);
            std::thread::spawn(move || {
                let is_simple = ctrl
                    .runtime
                    .lock()
                    .map(|g| g.config.settings.ui_mode == UiMode::Simple)
                    .unwrap_or(false);
                let refreshed = if is_simple {
                    reconcile_simple_mode(&ctrl.runtime).ok()
                } else if let Ok(mut guard) = ctrl.runtime.lock() {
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
                    ctrl.publish_snapshot(&snap);
                }
            });
        } else if id == "toggle_simple_mode" {
            let ctrl = Arc::clone(self);
            std::thread::spawn(move || {
                let new_mode = if let Ok(mut guard) = ctrl.runtime.lock() {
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
                };
                let next_snap = match new_mode {
                    Some(UiMode::Simple) => reconcile_simple_mode(&ctrl.runtime).ok(),
                    Some(UiMode::Standard) => ctrl.runtime.lock().ok().and_then(|mut guard| {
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
                    ctrl.publish_snapshot(&snap);
                }
            });
        } else if id == "toggle_env_sync" {
            let next_snap = if let Ok(mut guard) = self.runtime.lock() {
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
            };
            if let Some(snap) = next_snap {
                self.publish_snapshot(&snap);
            }
        } else if id == "toggle_autostart" {
            let next_snap = if let Ok(mut guard) = self.runtime.lock() {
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
            };
            if let Some(snap) = next_snap {
                self.publish_snapshot(&snap);
            }
        } else if id == "quit" {
            self.quit_app();
        }
    }

    pub fn spawn_background_poller(self: &Arc<Self>) {
        let ctrl = Arc::clone(self);
        std::thread::spawn(move || loop {
            let poll_secs = ctrl
                .runtime
                .lock()
                .map(|g| g.config.settings.poll_interval_secs)
                .unwrap_or(3);
            std::thread::sleep(Duration::from_secs(poll_secs.clamp(1, 30)));
            let Ok(mode) = ctrl.runtime.lock().map(|g| g.config.settings.ui_mode) else {
                continue;
            };
            let changed_snapshot = if mode == UiMode::Simple {
                let prev_snapshot = ctrl
                    .runtime
                    .lock()
                    .ok()
                    .and_then(|g| g.last_snapshot.clone());
                match reconcile_simple_mode(&ctrl.runtime) {
                    Ok(new_snap) if prev_snapshot.as_ref() != Some(&new_snap) => Some(new_snap),
                    _ => None,
                }
            } else {
                let Ok(mut guard) = ctrl.runtime.lock() else {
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
                ctrl.publish_snapshot(&snap);
            }
        });
    }

    pub fn spawn_update_scheduler(self: &Arc<Self>) {
        self.updater.spawn_scheduler(
            Arc::clone(&self.runtime),
            Arc::clone(&self.sink),
            self.rt_handle.clone(),
        );
    }

    /// Dispatch a JSON-RPC command by name (shared with `src-lite` pipe IPC).
    pub fn dispatch_rpc(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let get_str = |k: &str| -> Result<String, String> {
            params
                .get(k)
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("缺少参数: {}", k))
        };
        let get_opt_str = |k: &str| -> Option<String> {
            params
                .get(k)
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        };
        let parse_field = |k: &str| -> Result<serde_json::Value, String> {
            params
                .get(k)
                .cloned()
                .ok_or_else(|| format!("缺少参数: {}", k))
        };

        match method {
            "get_snapshot" => serde_json::to_value(self.get_snapshot()?).map_err(|e| e.to_string()),
            "apply_profile" => {
                let id = get_str("profileId")?;
                serde_json::to_value(self.apply_profile(&id)?).map_err(|e| e.to_string())
            }
            "save_profile" => {
                let profile: ProxyProfile = serde_json::from_value(parse_field("profile")?)
                    .map_err(|e| format!("预设参数无效: {}", e))?;
                serde_json::to_value(self.save_profile(profile)?).map_err(|e| e.to_string())
            }
            "delete_profile" => {
                let id = get_str("profileId")?;
                serde_json::to_value(self.delete_profile(&id)?).map_err(|e| e.to_string())
            }
            "duplicate_profile" => {
                let id = get_str("profileId")?;
                serde_json::to_value(self.duplicate_profile(&id)?).map_err(|e| e.to_string())
            }
            "import_from_system" => {
                let name = get_opt_str("name");
                serde_json::to_value(self.import_from_system(name)?).map_err(|e| e.to_string())
            }
            "test_profile_ports" => {
                let profile: ProxyProfile = serde_json::from_value(parse_field("profile")?)
                    .map_err(|e| format!("预设参数无效: {}", e))?;
                serde_json::to_value(self.test_profile_ports(profile)?).map_err(|e| e.to_string())
            }
            "update_settings" => {
                let settings: AppSettings = serde_json::from_value(parse_field("settings")?)
                    .map_err(|e| format!("设置参数无效: {}", e))?;
                serde_json::to_value(self.update_settings(settings)?).map_err(|e| e.to_string())
            }
            "set_ui_mode" => {
                let mode: UiMode = serde_json::from_value(parse_field("mode")?)
                    .map_err(|e| format!("模式参数无效: {}", e))?;
                serde_json::to_value(self.set_ui_mode(mode)?).map_err(|e| e.to_string())
            }
            "reconcile_simple_now" => {
                serde_json::to_value(self.reconcile_simple_now()?).map_err(|e| e.to_string())
            }
            "sync_env_now" => serde_json::to_value(self.sync_env_now()?).map_err(|e| e.to_string()),
            "clear_env_vars" => {
                serde_json::to_value(self.clear_env_vars()?).map_err(|e| e.to_string())
            }
            "export_profiles_dialog" => {
                serde_json::to_value(self.export_profiles_dialog()?).map_err(|e| e.to_string())
            }
            "import_profiles_dialog" => {
                serde_json::to_value(self.import_profiles_dialog()?).map_err(|e| e.to_string())
            }
            "scan_vpns" => {
                let include_configs = params
                    .get("includeConfigs")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                serde_json::to_value(self.scan_vpns(include_configs)?).map_err(|e| e.to_string())
            }
            "import_discovered_profiles" => {
                let profiles: Vec<ProxyProfile> =
                    serde_json::from_value(parse_field("profiles")?)
                        .map_err(|e| format!("预设列表无效: {}", e))?;
                serde_json::to_value(self.import_discovered_profiles(profiles)?)
                    .map_err(|e| e.to_string())
            }
            "quit_app" => {
                self.quit_app();
                Ok(serde_json::Value::Null)
            }
            "get_update_state" => {
                serde_json::to_value(self.get_update_state()).map_err(|e| e.to_string())
            }
            "check_for_update" => {
                let manual = params
                    .get("manual")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let res = self.rt_handle.block_on(self.check_for_update(manual))?;
                serde_json::to_value(res).map_err(|e| e.to_string())
            }
            "download_update_now" => {
                let res = self.rt_handle.block_on(self.download_update_now())?;
                serde_json::to_value(res).map_err(|e| e.to_string())
            }
            "install_downloaded_update" => {
                serde_json::to_value(self.install_downloaded_update()?).map_err(|e| e.to_string())
            }
            "skip_update_version" => {
                let version = get_opt_str("version");
                serde_json::to_value(self.skip_update_version(version)?).map_err(|e| e.to_string())
            }
            "open_update_release_page" => {
                let url = get_opt_str("url");
                self.open_update_release_page(url)?;
                Ok(serde_json::Value::Null)
            }
            _ => Err(format!("未知命令: {}", method)),
        }
    }
}
