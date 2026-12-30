use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::app_identity::{extract_icon_data_url, ResolvedAppInfo};
use crate::models::{EndpointProbe, PortProbeStatus, ProfileStatus, ProxyMode, ProxyProfile};
use crate::proxy_win::{is_loopback_host, sanitize_host};

const PROBE_TIMEOUT_MS: u64 = 250;

/// Extract unique `(host, port)` endpoints from a `ProxyProfile`.
pub fn extract_endpoints(profile: &ProxyProfile) -> Vec<(String, u16)> {
    if profile.mode != ProxyMode::Manual {
        return Vec::new();
    }
    let Some(cfg) = profile.manual.as_ref() else {
        return Vec::new();
    };

    let mut endpoints: Vec<(String, u16)> = Vec::new();
    let mut push_unique = |raw_host: &str, port: u16| {
        let host = sanitize_host(raw_host);
        if host.is_empty() || port == 0 {
            return;
        }
        let item = (host.clone(), port);
        if !endpoints
            .iter()
            .any(|(h, p)| h.eq_ignore_ascii_case(&item.0) && *p == item.1)
        {
            endpoints.push(item);
        }
    };

    if !cfg.per_protocol {
        push_unique(&cfg.host, cfg.port);
    } else {
        if let Some(p) = cfg.http_port {
            push_unique(&cfg.http_host, p);
        }
        if let Some(p) = cfg.https_port {
            push_unique(&cfg.https_host, p);
        }
        if let Some(p) = cfg.socks_port {
            push_unique(&cfg.socks_host, p);
        }
    }

    endpoints
}

/// Probe a single TCP endpoint with a short timeout.
pub fn probe_endpoint(host: &str, port: u16, timeout_ms: u64) -> bool {
    let clean = sanitize_host(host);
    if clean.is_empty() || port == 0 {
        return false;
    }
    let timeout = Duration::from_millis(timeout_ms);

    if clean.eq_ignore_ascii_case("localhost") {
        let v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        if TcpStream::connect_timeout(&v4, timeout).is_ok() {
            return true;
        }
        let v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port);
        return TcpStream::connect_timeout(&v6, timeout).is_ok();
    }

    // Strip optional IPv6 brackets for IpAddr parsing / ToSocketAddrs
    let bare = clean.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        let addr = SocketAddr::new(ip, port);
        return TcpStream::connect_timeout(&addr, timeout).is_ok();
    }

    let Ok(addrs) = (bare, port).to_socket_addrs() else {
        return false;
    };
    for addr in addrs.take(3) {
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return true;
        }
    }
    false
}

/// Probe a single profile's endpoints concurrently, enriched with live port-owner info.
pub fn probe_profile_with_owners(
    profile: &ProxyProfile,
    owners: &HashMap<u16, ResolvedAppInfo>,
) -> ProfileStatus {
    let mut app_icon_data_url = profile
        .app_identity
        .as_ref()
        .and_then(|id| id.exe_path.as_deref())
        .and_then(extract_icon_data_url);

    let endpoints = extract_endpoints(profile);
    if endpoints.is_empty() {
        return ProfileStatus {
            profile_id: profile.id.clone(),
            port_status: PortProbeStatus::Na,
            checked_endpoints: Vec::new(),
            occupied_by_name: None,
            live_owner_name: None,
            live_owner_core: None,
            app_icon_data_url,
        };
    }

    let checked: Vec<EndpointProbe> = std::thread::scope(|scope| {
        let handles: Vec<_> = endpoints
            .iter()
            .map(|(h, p)| {
                let host = h.clone();
                let port = *p;
                scope.spawn(move || EndpointProbe {
                    listening: probe_endpoint(&host, port, PROBE_TIMEOUT_MS),
                    host,
                    port,
                })
            })
            .collect();

        handles
            .into_iter()
            .map(|handle| {
                handle.join().unwrap_or(EndpointProbe {
                    host: String::new(),
                    port: 0,
                    listening: false,
                })
            })
            .collect()
    });

    let online_count = checked.iter().filter(|e| e.listening).count();
    let mut port_status = if online_count == checked.len() {
        PortProbeStatus::Online
    } else if online_count > 0 {
        PortProbeStatus::Partial
    } else {
        PortProbeStatus::Offline
    };

    let listening_owners: Vec<&ResolvedAppInfo> = checked
        .iter()
        .filter(|ep| ep.listening && is_loopback_host(&ep.host))
        .filter_map(|ep| owners.get(&ep.port))
        .collect();

    let mut occupied_by_name = None;
    let mut live_owner_name = None;
    let mut live_owner_core = None;

    if !listening_owners.is_empty() {
        if let Some(bound) = profile.app_identity.as_ref() {
            if let Some(matched_owner) = listening_owners.iter().find(|o| o.matches_identity(bound))
            {
                live_owner_name = Some(matched_owner.app_name.clone());
                live_owner_core = Some(matched_owner.core_name.clone());
                if app_icon_data_url.is_none() {
                    app_icon_data_url = matched_owner.icon_data_url.clone();
                }
            } else {
                let occupier = listening_owners[0];
                port_status = PortProbeStatus::OccupiedByOther;
                occupied_by_name = Some(occupier.app_name.clone());
                live_owner_name = Some(occupier.app_name.clone());
                live_owner_core = Some(occupier.core_name.clone());
            }
        } else {
            let owner = listening_owners[0];
            live_owner_name = Some(owner.app_name.clone());
            live_owner_core = Some(owner.core_name.clone());
            if app_icon_data_url.is_none() {
                app_icon_data_url = owner.icon_data_url.clone();
            }
        }
    }

    ProfileStatus {
        profile_id: profile.id.clone(),
        port_status,
        checked_endpoints: checked,
        occupied_by_name,
        live_owner_name,
        live_owner_core,
        app_icon_data_url,
    }
}

/// Probe all profiles concurrently with live local port owners.
pub fn probe_all_profiles_with_owners(
    profiles: &[ProxyProfile],
    owners: &HashMap<u16, ResolvedAppInfo>,
) -> Vec<ProfileStatus> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = profiles
            .iter()
            .map(|profile| scope.spawn(move || probe_profile_with_owners(profile, owners)))
            .collect();

        handles
            .into_iter()
            .enumerate()
            .map(|(idx, handle)| {
                handle.join().unwrap_or_else(|_| ProfileStatus {
                    profile_id: profiles[idx].id.clone(),
                    port_status: PortProbeStatus::Na,
                    checked_endpoints: Vec::new(),
                    occupied_by_name: None,
                    live_owner_name: None,
                    live_owner_core: None,
                    app_icon_data_url: None,
                })
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ManualProxyConfig;
    use std::net::TcpListener;

    #[test]
    fn probe_live_and_closed_local_ports() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let open_port = listener.local_addr().unwrap().port();

        // Find a second ephemeral port and drop its listener immediately to get a closed port
        let closed_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed_listener.local_addr().unwrap().port();
        drop(closed_listener);

        assert!(probe_endpoint("127.0.0.1", open_port, 250));
        assert!(!probe_endpoint("127.0.0.1", closed_port, 150));

        let profile_online = ProxyProfile {
            id: "test-online".to_string(),
            name: "Online".to_string(),
            description: String::new(),
            color: "#10b981".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: open_port,
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: None,
        };
        let status = probe_profile_with_owners(&profile_online, &HashMap::new());
        assert_eq!(status.port_status, PortProbeStatus::Online);
    }

    #[test]
    fn probe_partial_when_one_protocol_port_is_closed() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let open_port = listener.local_addr().unwrap().port();
        let closed_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let closed_port = closed_listener.local_addr().unwrap().port();
        drop(closed_listener);

        let profile = ProxyProfile {
            id: "partial".to_string(),
            name: "Partial".to_string(),
            description: String::new(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: true,
                http_host: "127.0.0.1".to_string(),
                http_port: Some(open_port),
                https_host: String::new(),
                https_port: None,
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(closed_port),
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: None,
        };
        let status = probe_profile_with_owners(&profile, &HashMap::new());
        assert_eq!(status.port_status, PortProbeStatus::Partial);
        assert_eq!(status.checked_endpoints.len(), 2);
    }

    #[test]
    fn bound_profile_marks_occupied_by_other_when_port_owned_by_different_app() {
        use crate::models::AppIdentity;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let open_port = listener.local_addr().unwrap().port();

        let flclash_profile = ProxyProfile {
            id: "flclash".to_string(),
            name: "FlClash".to_string(),
            description: String::new(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: open_port,
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: Some(AppIdentity {
                app_key: r"c:\apps\flclash\flclash.exe".to_string(),
                app_name: "FlClash".to_string(),
                core_name: "FlClashCore.exe".to_string(),
                exe_path: None,
            }),
        };

        let mut owners = HashMap::new();
        owners.insert(
            open_port,
            ResolvedAppInfo {
                app_key: r"c:\apps\ttcloud\ttcloud.exe".to_string(),
                app_name: "TTCLOUD".to_string(),
                core_name: "FlClashCore.exe".to_string(),
                host_exe_path: None,
                color: "#6366f1".to_string(),
                icon_data_url: None,
                pid: 4242,
            },
        );

        let status = probe_profile_with_owners(&flclash_profile, &owners);
        assert_eq!(status.port_status, PortProbeStatus::OccupiedByOther);
        assert_eq!(status.occupied_by_name.as_deref(), Some("TTCLOUD"));
    }
}
