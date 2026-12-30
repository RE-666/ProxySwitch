use crate::models::{AppIdentity, AppSettings};

use super::*;

#[test]
fn simple_mode_switches_to_direct_when_no_vpn_online() {
    let res = choose_simple_mode_target(&[], Some("vpn-a"), ProxyMode::Manual, Some("vpn-a"));
    assert_eq!(res.as_deref(), Some("direct"));

    let already_direct =
        choose_simple_mode_target(&[], Some("direct"), ProxyMode::Direct, Some("direct"));
    assert_eq!(already_direct, None);
}

#[test]
fn simple_mode_auto_switches_to_single_online_vpn() {
    let online = vec!["vpn-a".to_string()];
    let res = choose_simple_mode_target(&online, Some("direct"), ProxyMode::Direct, None);
    assert_eq!(res.as_deref(), Some("vpn-a"));
}

#[test]
fn simple_mode_keeps_steady_when_active_vpn_still_online_among_multiple() {
    let online = vec!["vpn-a".to_string(), "vpn-b".to_string()];
    let res = choose_simple_mode_target(&online, Some("vpn-b"), ProxyMode::Manual, Some("vpn-a"));
    assert_eq!(res, None);
}

#[test]
fn simple_mode_prefers_last_applied_or_first_when_current_offline() {
    let online = vec!["vpn-a".to_string(), "vpn-b".to_string()];
    let prefer_last =
        choose_simple_mode_target(&online, Some("vpn-old"), ProxyMode::Manual, Some("vpn-b"));
    assert_eq!(prefer_last.as_deref(), Some("vpn-b"));

    let fallback_first = choose_simple_mode_target(
        &online,
        Some("vpn-old"),
        ProxyMode::Manual,
        Some("vpn-dead"),
    );
    assert_eq!(fallback_first.as_deref(), Some("vpn-a"));
}

#[test]
fn resolve_running_vpns_backfills_legacy_and_splits_same_port_apps() {
    use crate::models::{DiscoveredVpn, ManualProxyConfig, ScanSource, DEFAULT_BYPASS_LIST};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let legacy_flclash = ProxyProfile {
        id: "legacy-fl".to_string(),
        name: "FlClash".to_string(),
        description: String::new(),
        color: "#0ea5e9".to_string(),
        mode: ProxyMode::Manual,
        manual: Some(ManualProxyConfig {
            per_protocol: false,
            host: "127.0.0.1".to_string(),
            port,
            bypass_list: DEFAULT_BYPASS_LIST.to_string(),
            bypass_local: true,
            ..Default::default()
        }),
        pac: None,
        builtin_direct: false,
        app_identity: None,
    };

    let mut cfg = AppConfig {
        version: 1,
        last_applied_profile_id: None,
        profiles: vec![legacy_flclash],
        settings: AppSettings::default(),
    };

    let make_scan = |app_key: &str, app_name: &str| ScanReport {
        items: vec![DiscoveredVpn {
            scan_id: format!("running:1:{}", port),
            name: app_name.to_string(),
            detail: "内核 FlClashCore.exe".to_string(),
            source: ScanSource::Running,
            running: true,
            protocol: ProxyProtocolKind::Mixed,
            ports: vec![port],
            suggested_profile: ProxyProfile {
                id: "tmp".to_string(),
                name: app_name.to_string(),
                description: "内核 FlClashCore.exe".to_string(),
                color: "#0ea5e9".to_string(),
                mode: ProxyMode::Manual,
                manual: Some(ManualProxyConfig {
                    per_protocol: false,
                    host: "127.0.0.1".to_string(),
                    port,
                    bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                    bypass_local: true,
                    ..Default::default()
                }),
                pac: None,
                builtin_direct: false,
                app_identity: Some(AppIdentity {
                    app_key: app_key.to_string(),
                    app_name: app_name.to_string(),
                    core_name: "FlClashCore.exe".to_string(),
                    exe_path: None,
                }),
            },
            already_exists: false,
            existing_profile_name: None,
            app_key: app_key.to_string(),
            app_name: app_name.to_string(),
            core_name: "FlClashCore.exe".to_string(),
            exe_path: None,
            icon_data_url: None,
        }],
        scanned_listening_ports: 1,
        scanned_config_files: 0,
    };

    // 1. FlClash runs on port -> backfills legacy FlClash profile without duplicating
    let mut owners_fl = HashMap::new();
    owners_fl.insert(
        port,
        ResolvedAppInfo {
            app_key: r"c:\apps\flclash\flclash.exe".to_string(),
            app_name: "FlClash".to_string(),
            core_name: "FlClashCore.exe".to_string(),
            host_exe_path: None,
            color: "#0ea5e9".to_string(),
            icon_data_url: None,
            pid: 100,
        },
    );
    let (vpns_1, dirty_1, statuses_1) = resolve_running_vpns_from_scan(
        &mut cfg,
        make_scan(r"c:\apps\flclash\flclash.exe", "FlClash"),
        &owners_fl,
    );
    assert!(dirty_1);
    assert_eq!(statuses_1.len(), 1);
    assert_eq!(statuses_1[0].profile_id, "legacy-fl");
    assert_eq!(cfg.profiles.len(), 1);
    assert_eq!(
        cfg.profiles[0].app_identity.as_ref().unwrap().app_name,
        "FlClash"
    );
    assert_eq!(vpns_1.len(), 1);
    assert_eq!(vpns_1[0].profile_id, "legacy-fl");

    // 2. FlClash closes, TTCLOUD starts on the exact same port -> creates separate TTCLOUD profile & only shows TTCLOUD
    let mut owners_tt = HashMap::new();
    owners_tt.insert(
        port,
        ResolvedAppInfo {
            app_key: r"c:\apps\ttcloud\ttcloud.exe".to_string(),
            app_name: "TTCLOUD".to_string(),
            core_name: "FlClashCore.exe".to_string(),
            host_exe_path: None,
            color: "#6366f1".to_string(),
            icon_data_url: None,
            pid: 200,
        },
    );
    let (vpns_2, dirty_2, statuses_2) = resolve_running_vpns_from_scan(
        &mut cfg,
        make_scan(r"c:\apps\ttcloud\ttcloud.exe", "TTCLOUD"),
        &owners_tt,
    );
    assert!(dirty_2);
    assert_eq!(statuses_2.len(), 2);
    assert_eq!(statuses_2[0].port_status, PortProbeStatus::OccupiedByOther);
    assert_eq!(cfg.profiles.len(), 2);
    assert_eq!(vpns_2.len(), 1);
    assert_eq!(vpns_2[0].app_name, "TTCLOUD");
    assert_ne!(vpns_2[0].profile_id, "legacy-fl");
}

#[test]
fn resolve_running_vpns_heals_stale_launcher_bound_profile() {
    use crate::models::{DiscoveredVpn, ManualProxyConfig, ScanSource, DEFAULT_BYPASS_LIST};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let stale_arke = ProxyProfile {
        id: "stale-arke".to_string(),
        name: "Arke".to_string(),
        description: "内核 wandacloudCore.exe".to_string(),
        color: "#0ea5e9".to_string(),
        mode: ProxyMode::Manual,
        manual: Some(ManualProxyConfig {
            per_protocol: false,
            host: "127.0.0.1".to_string(),
            port,
            bypass_list: DEFAULT_BYPASS_LIST.to_string(),
            bypass_local: true,
            ..Default::default()
        }),
        pac: None,
        builtin_direct: false,
        app_identity: Some(AppIdentity {
            app_key: r"c:\program files\arke\arke.exe".to_string(),
            app_name: "Arke".to_string(),
            core_name: "wandacloudCore.exe".to_string(),
            exe_path: Some(r"C:\Program Files\Arke\Arke.exe".to_string()),
        }),
    };

    let mut cfg = AppConfig {
        version: 1,
        last_applied_profile_id: Some("stale-arke".to_string()),
        profiles: vec![stale_arke],
        settings: AppSettings::default(),
    };

    let scan = ScanReport {
        items: vec![DiscoveredVpn {
            scan_id: format!("running:999:{}", port),
            name: "wandacloud".to_string(),
            detail: "内核 wandacloudCore.exe".to_string(),
            source: ScanSource::Running,
            running: true,
            protocol: ProxyProtocolKind::Mixed,
            ports: vec![port],
            suggested_profile: ProxyProfile {
                id: "tmp".to_string(),
                name: "wandacloud".to_string(),
                description: "内核 wandacloudCore.exe".to_string(),
                color: "#10b981".to_string(),
                mode: ProxyMode::Manual,
                manual: Some(ManualProxyConfig {
                    per_protocol: false,
                    host: "127.0.0.1".to_string(),
                    port,
                    bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                    bypass_local: true,
                    ..Default::default()
                }),
                pac: None,
                builtin_direct: false,
                app_identity: Some(AppIdentity {
                    app_key: r"d:\vpn\wandacloud\wandacloud.exe".to_string(),
                    app_name: "wandacloud".to_string(),
                    core_name: "wandacloudCore.exe".to_string(),
                    exe_path: Some(r"D:\VPN\wandacloud\wandacloud.exe".to_string()),
                }),
            },
            already_exists: false,
            existing_profile_name: None,
            app_key: r"d:\vpn\wandacloud\wandacloud.exe".to_string(),
            app_name: "wandacloud".to_string(),
            core_name: "wandacloudCore.exe".to_string(),
            exe_path: Some(r"D:\VPN\wandacloud\wandacloud.exe".to_string()),
            icon_data_url: None,
        }],
        scanned_listening_ports: 1,
        scanned_config_files: 0,
    };

    let mut owners = HashMap::new();
    owners.insert(
        port,
        ResolvedAppInfo {
            app_key: r"d:\vpn\wandacloud\wandacloud.exe".to_string(),
            app_name: "wandacloud".to_string(),
            core_name: "wandacloudCore.exe".to_string(),
            host_exe_path: Some(r"D:\VPN\wandacloud\wandacloud.exe".to_string()),
            color: "#10b981".to_string(),
            icon_data_url: None,
            pid: 999,
        },
    );

    let (vpns, dirty, _) = resolve_running_vpns_from_scan(&mut cfg, scan, &owners);
    assert!(dirty);
    assert_eq!(cfg.profiles.len(), 1);
    assert_eq!(cfg.profiles[0].id, "stale-arke");
    assert_eq!(cfg.profiles[0].name, "wandacloud");
    assert_eq!(
        cfg.profiles[0].app_identity.as_ref().unwrap().app_name,
        "wandacloud"
    );
    assert_eq!(vpns.len(), 1);
    assert_eq!(vpns[0].name, "wandacloud");
}
