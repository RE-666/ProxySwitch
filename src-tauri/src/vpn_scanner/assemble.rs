use super::*;
use crate::app_identity::profile_matches_app_identity;

fn find_duplicate(
    candidate: &ProxyProfile,
    existing_profiles: &[ProxyProfile],
) -> (bool, Option<String>) {
    let Some(target_server) = canonical_server_for_profile(candidate) else {
        return (false, None);
    };
    for existing in existing_profiles {
        if let Some(existing_server) = canonical_server_for_profile(existing) {
            if existing_server == target_server {
                if let Some(cand_id) = candidate.app_identity.as_ref() {
                    if profile_matches_app_identity(existing, cand_id) {
                        return (true, Some(existing.name.clone()));
                    }
                } else {
                    return (true, Some(existing.name.clone()));
                }
            }
        }
    }
    (false, None)
}

/// Build grouped DiscoveredVpn entries from running probe results and optional config candidates.
pub(super) fn assemble_discovered_vpns(
    mut running_groups: BTreeMap<u32, (ResolvedAppInfo, Vec<(u16, ProbedPortKind)>)>,
    config_candidates: Vec<ConfigCandidate>,
    existing_profiles: &[ProxyProfile],
) -> Vec<DiscoveredVpn> {
    let mut items: Vec<DiscoveredVpn> = Vec::new();
    let mut running_port_sets: Vec<(usize, BTreeSet<u16>)> = Vec::new();

    // Disambiguate if two distinct apps resolve to the exact same display name
    let mut name_keys: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (app, _) in running_groups.values() {
        name_keys
            .entry(app.app_name.to_ascii_lowercase())
            .or_default()
            .insert(normalize_app_key(&app.app_key));
    }
    for (app, _) in running_groups.values_mut() {
        let count = name_keys
            .get(&app.app_name.to_ascii_lowercase())
            .map(|s| s.len())
            .unwrap_or(0);
        if count > 1 {
            if let Some(dir_name) = app
                .host_exe_path
                .as_deref()
                .and_then(extract_install_dir_name)
            {
                if !app
                    .app_name
                    .to_ascii_lowercase()
                    .contains(&dir_name.to_ascii_lowercase())
                {
                    app.app_name = format!("{} ({})", app.app_name, dir_name);
                }
            }
        }
    }

    for (pid, (app, port_list)) in running_groups {
        let mut mixed_port = None;
        let mut http_port = None;
        let mut socks_port = None;

        for (port, kind) in port_list {
            match kind {
                ProbedPortKind::Mixed => {
                    if mixed_port.is_none() {
                        mixed_port = Some(port);
                    }
                }
                ProbedPortKind::Http => {
                    if http_port.is_none() {
                        http_port = Some(port);
                    }
                }
                ProbedPortKind::Socks5 => {
                    if socks_port.is_none() {
                        socks_port = Some(port);
                    }
                }
            }
        }

        let Some((protocol, ports, primary_http, primary_socks)) =
            resolve_ports_and_protocol(mixed_port, http_port, socks_port)
        else {
            continue;
        };

        let detail = format_core_detail(&app.app_name, &app.core_name);
        let identity = app.to_app_identity();
        let suggested_profile = build_manual_profile(
            &app.app_name,
            &detail,
            &app.color,
            protocol,
            primary_http,
            primary_socks,
            Some(identity),
        );
        let (already_exists, existing_profile_name) =
            find_duplicate(&suggested_profile, existing_profiles);
        let port_set: BTreeSet<u16> = ports.iter().copied().collect();
        let ports_key = ports
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join("-");

        running_port_sets.push((items.len(), port_set));
        items.push(DiscoveredVpn {
            scan_id: format!("running:{}:{}", pid, ports_key),
            name: app.app_name.clone(),
            detail,
            source: ScanSource::Running,
            running: true,
            protocol,
            ports,
            suggested_profile,
            already_exists,
            existing_profile_name,
            app_key: app.app_key,
            app_name: app.app_name,
            core_name: app.core_name,
            exe_path: app.host_exe_path,
            icon_data_url: app.icon_data_url,
        });
    }

    for cfg in config_candidates {
        let Some((protocol, ports, primary_http, primary_socks)) =
            resolve_ports_and_protocol(cfg.mixed_port, cfg.http_port, cfg.socks_port)
        else {
            continue;
        };
        let cfg_port_set: BTreeSet<u16> = ports.iter().copied().collect();

        // Merge with an already-discovered running process if ports overlap
        if let Some((idx, _)) = running_port_sets
            .iter()
            .find(|(_, rset)| !rset.is_disjoint(&cfg_port_set))
        {
            let existing_item = &mut items[*idx];
            existing_item.source = ScanSource::Both;
            // Only prefer specific config client name if running binary was generic
            if existing_item.name.contains("Clash / Mihomo")
                || existing_item.name.contains("Xray")
                || existing_item.name == "Clash"
            {
                existing_item.name = cfg.client_name.clone();
                existing_item.app_name = cfg.client_name.clone();
                existing_item.suggested_profile.name = cfg.client_name;
                existing_item.suggested_profile.color = cfg.color;
            }
            continue;
        }

        // Deduplicate multiple config paths pointing to identical ports
        let already_in_items = items
            .iter()
            .any(|item| item.ports == ports && item.name == cfg.client_name);
        if already_in_items {
            continue;
        }

        let suggested_profile = build_manual_profile(
            &cfg.client_name,
            &format!("自动扫描发现 ({})", cfg.detail),
            &cfg.color,
            protocol,
            primary_http,
            primary_socks,
            None,
        );
        let (already_exists, existing_profile_name) =
            find_duplicate(&suggested_profile, existing_profiles);
        let ports_key = ports
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join("-");

        items.push(DiscoveredVpn {
            scan_id: format!("config:{}:{}", cfg.client_name, ports_key),
            name: cfg.client_name.clone(),
            detail: cfg.detail,
            source: ScanSource::Config,
            running: false,
            protocol,
            ports,
            suggested_profile,
            already_exists,
            existing_profile_name,
            app_key: format!("config:{}", cfg.client_name.to_ascii_lowercase()),
            app_name: cfg.client_name,
            core_name: String::new(),
            exe_path: None,
            icon_data_url: None,
        });
    }

    items.sort_by(|a, b| {
        a.already_exists
            .cmp(&b.already_exists)
            .then_with(|| b.running.cmp(&a.running))
            .then_with(|| a.name.cmp(&b.name))
    });

    items
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assemble_merges_http_and_socks_and_marks_duplicates() {
        let mut running_groups = BTreeMap::new();
        running_groups.insert(
            1001,
            (
                ResolvedAppInfo {
                    app_key: r"c:\apps\v2rayn\v2rayn.exe".to_string(),
                    app_name: "v2rayN".to_string(),
                    core_name: "xray.exe".to_string(),
                    host_exe_path: Some(r"C:\Apps\v2rayN\v2rayN.exe".to_string()),
                    color: "#10b981".to_string(),
                    icon_data_url: None,
                    pid: 1001,
                },
                vec![
                    (10808, ProbedPortKind::Socks5),
                    (10809, ProbedPortKind::Http),
                ],
            ),
        );

        let existing = vec![ProxyProfile {
            id: "existing-clash".to_string(),
            name: "Clash 7890".to_string(),
            description: String::new(),
            color: "#0ea5e9".to_string(),
            mode: ProxyMode::Manual,
            manual: Some(ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: 7890,
                ..Default::default()
            }),
            pac: None,
            builtin_direct: false,
            app_identity: None,
        }];

        let configs = vec![ConfigCandidate {
            client_name: "Clash Verge".to_string(),
            detail: "配置文件 clash-verge.yaml".to_string(),
            color: "#6366f1".to_string(),
            mixed_port: Some(7890),
            http_port: None,
            socks_port: None,
        }];

        let items = assemble_discovered_vpns(running_groups, configs, &existing);
        assert_eq!(items.len(), 2);

        // New running item comes first, merged as HttpAndSocks
        assert_eq!(items[0].name, "v2rayN");
        assert_eq!(items[0].protocol, ProxyProtocolKind::HttpAndSocks);
        assert!(!items[0].already_exists);
        let m = items[0].suggested_profile.manual.as_ref().unwrap();
        assert!(m.per_protocol);
        assert_eq!(m.http_port, Some(10809));
        assert_eq!(m.socks_port, Some(10808));

        // Config item matching existing 7890 is marked already_exists
        assert!(items[1].already_exists);
        assert_eq!(
            items[1].existing_profile_name.as_deref(),
            Some("Clash 7890")
        );
    }
}
