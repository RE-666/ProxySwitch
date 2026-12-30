use super::*;
/// Parse top-level `mixed-port`, `port`, and `socks-port` from a Clash/Mihomo YAML config.
pub fn parse_clash_yaml_ports(content: &str) -> (Option<u16>, Option<u16>, Option<u16>) {
    let mut mixed_port = None;
    let mut http_port = None;
    let mut socks_port = None;

    for raw_line in content.lines() {
        // Only match top-level keys (no leading whitespace) so nested proxy/listener blocks are ignored.
        if raw_line.starts_with(' ') || raw_line.starts_with('\t') {
            continue;
        }
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let clean_key = key.trim().trim_matches('"').trim_matches('\'');
        let clean_val = val.trim().trim_matches('"').trim_matches('\'').trim();
        let Ok(port) = clean_val.parse::<u16>() else {
            continue;
        };
        if port == 0 {
            continue;
        }
        match clean_key {
            "mixed-port" => mixed_port = Some(port),
            "port" => http_port = Some(port),
            "socks-port" => socks_port = Some(port),
            _ => {}
        }
    }

    (mixed_port, http_port, socks_port)
}

fn json_u16(v: &Value) -> Option<u16> {
    v.as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u16>().ok()))
        .filter(|&p| p > 0)
}

/// Parse `mixed`, `http`, and `socks` ports from v2rayN (`inbound`) or sing-box/Hiddify (`inbounds`) JSON.
pub fn parse_v2ray_or_singbox_json_ports(content: &str) -> (Option<u16>, Option<u16>, Option<u16>) {
    let Ok(root) = serde_json::from_str::<Value>(content) else {
        return (None, None, None);
    };

    let mut mixed_port = None;
    let mut http_port = None;
    let mut socks_port = None;

    let array_opt = root
        .get("inbound")
        .and_then(|v| v.as_array())
        .or_else(|| root.get("inbounds").and_then(|v| v.as_array()));

    let Some(items) = array_opt else {
        return (None, None, None);
    };

    for entry in items {
        let proto = entry
            .get("protocol")
            .or_else(|| entry.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        let port_opt = entry
            .get("localPort")
            .or_else(|| entry.get("listen_port"))
            .or_else(|| entry.get("port"))
            .and_then(json_u16);

        let Some(port) = port_opt else {
            continue;
        };

        match proto.as_str() {
            "mixed" => mixed_port = mixed_port.or(Some(port)),
            "http" => http_port = http_port.or(Some(port)),
            "socks" | "socks5" => socks_port = socks_port.or(Some(port)),
            _ => {}
        }
    }

    (mixed_port, http_port, socks_port)
}

fn find_v2rayn_configs(base: &Path) -> Vec<(String, PathBuf, bool)> {
    let mut out = Vec::new();
    let direct = base.join("guiConfigs").join("guiNConfig.json");
    if direct.is_file() {
        out.push(("v2rayN".to_string(), direct, true));
    }
    let root_cfg = base.join("guiNConfig.json");
    if root_cfg.is_file() {
        out.push(("v2rayN".to_string(), root_cfg, true));
    }
    out
}

pub(super) fn scan_installed_configs() -> (Vec<ConfigCandidate>, usize) {
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let local_appdata = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let user_profile = std::env::var_os("USERPROFILE").map(PathBuf::from);

    let mut targets: Vec<(&str, &str, PathBuf, bool)> = Vec::new();

    if let Some(ref ad) = appdata {
        targets.push((
            "Clash Verge Rev",
            "#6366f1",
            ad.join("io.github.clash-verge-rev.clash-verge-rev")
                .join("clash-verge.yaml"),
            false,
        ));
        targets.push((
            "Clash Verge Rev",
            "#6366f1",
            ad.join("io.github.clash-verge-rev.clash-verge-rev")
                .join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash Verge",
            "#6366f1",
            ad.join("clash-verge").join("config.yaml"),
            false,
        ));
        targets.push((
            "Mihomo Party",
            "#0ea5e9",
            ad.join("mihomo-party").join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash Party",
            "#0ea5e9",
            ad.join("clash-party").join("config.yaml"),
            false,
        ));
        targets.push((
            "Sparkle",
            "#6366f1",
            ad.join("sparkle").join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash for Windows",
            "#0ea5e9",
            ad.join("clash_win").join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash Nyanpasu",
            "#ec4899",
            ad.join("clash-nyanpasu").join("clash-config.yaml"),
            false,
        ));
        targets.push((
            "FlClash",
            "#0ea5e9",
            ad.join("com.follow.clash").join("config.yaml"),
            false,
        ));
        targets.push((
            "Hiddify",
            "#10b981",
            ad.join("Hiddify").join("hiddify.json"),
            true,
        ));
        targets.push((
            "Karing",
            "#6366f1",
            ad.join("Karing").join("config.json"),
            true,
        ));
        for (name, p, is_json) in find_v2rayn_configs(ad) {
            let _ = name;
            targets.push(("v2rayN", "#10b981", p, is_json));
        }
        targets.push((
            "v2rayN",
            "#10b981",
            ad.join("v2rayN").join("guiConfigs").join("guiNConfig.json"),
            true,
        ));
    }

    if let Some(ref lad) = local_appdata {
        targets.push((
            "Clash Verge Rev",
            "#6366f1",
            lad.join("io.github.clash-verge-rev.clash-verge-rev")
                .join("clash-verge.yaml"),
            false,
        ));
        targets.push((
            "v2rayN",
            "#10b981",
            lad.join("v2rayN")
                .join("guiConfigs")
                .join("guiNConfig.json"),
            true,
        ));
        targets.push((
            "Hiddify",
            "#10b981",
            lad.join("Hiddify").join("hiddify.json"),
            true,
        ));
        targets.push((
            "NekoBox",
            "#10b981",
            lad.join("nekoray")
                .join("config")
                .join("groups")
                .join("nekobox.json"),
            true,
        ));
    }

    if let Some(ref up) = user_profile {
        targets.push((
            "Clash",
            "#0ea5e9",
            up.join(".config").join("clash").join("config.yaml"),
            false,
        ));
        targets.push((
            "Mihomo",
            "#0ea5e9",
            up.join(".config").join("mihomo").join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash for Windows",
            "#0ea5e9",
            up.join(".config").join("clash_win").join("config.yaml"),
            false,
        ));
    }

    let mut posix_roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        posix_roots.push(home.join("Library").join("Application Support"));
        posix_roots.push(home.join(".config"));
        posix_roots.push(home.join(".local").join("share"));
    }
    if let Some(xdg_cfg) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
        posix_roots.push(xdg_cfg);
    }
    if let Some(xdg_data) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from) {
        posix_roots.push(xdg_data);
    }
    for root in &posix_roots {
        targets.push((
            "Clash Verge Rev",
            "#6366f1",
            root.join("io.github.clash-verge-rev.clash-verge-rev")
                .join("clash-verge.yaml"),
            false,
        ));
        targets.push((
            "Clash Verge Rev",
            "#6366f1",
            root.join("io.github.clash-verge-rev.clash-verge-rev")
                .join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash Verge",
            "#6366f1",
            root.join("clash-verge").join("config.yaml"),
            false,
        ));
        targets.push((
            "Mihomo Party",
            "#0ea5e9",
            root.join("mihomo-party").join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash Party",
            "#0ea5e9",
            root.join("clash-party").join("config.yaml"),
            false,
        ));
        targets.push((
            "FlClash",
            "#0ea5e9",
            root.join("com.follow.clash").join("config.yaml"),
            false,
        ));
        targets.push((
            "Clash Nyanpasu",
            "#ec4899",
            root.join("clash-nyanpasu").join("clash-config.yaml"),
            false,
        ));
        targets.push((
            "Hiddify",
            "#10b981",
            root.join("Hiddify").join("hiddify.json"),
            true,
        ));
        targets.push((
            "Karing",
            "#6366f1",
            root.join("Karing").join("config.json"),
            true,
        ));
        for (name, p, is_json) in find_v2rayn_configs(root) {
            let _ = name;
            targets.push(("v2rayN", "#10b981", p, is_json));
        }
        targets.push((
            "Clash",
            "#0ea5e9",
            root.join("clash").join("config.yaml"),
            false,
        ));
        targets.push((
            "Mihomo",
            "#0ea5e9",
            root.join("mihomo").join("config.yaml"),
            false,
        ));
    }

    let mut seen_paths = BTreeSet::new();
    let mut results = Vec::new();
    let mut scanned_files = 0usize;

    for (client_name, color, path, is_json) in targets {
        if !path.is_file() || !seen_paths.insert(path.clone()) {
            continue;
        }
        scanned_files += 1;
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let (mixed_port, http_port, socks_port) = if is_json {
            parse_v2ray_or_singbox_json_ports(&content)
        } else {
            parse_clash_yaml_ports(&content)
        };
        if mixed_port.is_none() && http_port.is_none() && socks_port.is_none() {
            continue;
        }
        let detail = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config")
            .to_string();
        results.push(ConfigCandidate {
            client_name: client_name.to_string(),
            detail: format!("配置文件 {}", detail),
            color: color.to_string(),
            mixed_port,
            http_port,
            socks_port,
        });
    }

    (results, scanned_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_clash_yaml_extracts_top_level_ports_only() {
        let yaml = r#"
# mixed-port: 9999
port: 7890
socks-port: 7891
external-controller: '127.0.0.1:9090'
proxies:
  - name: test
    port: 443
"#;
        assert_eq!(parse_clash_yaml_ports(yaml), (None, Some(7890), Some(7891)));

        let mixed_yaml = "mixed-port: 7897\nallow-lan: false\n";
        assert_eq!(parse_clash_yaml_ports(mixed_yaml), (Some(7897), None, None));
    }

    #[test]
    fn parse_v2rayn_and_singbox_json_ports() {
        let v2rayn = r#"{
            "inbound": [
                { "localPort": 10808, "protocol": "socks" },
                { "localPort": 10809, "protocol": "http" }
            ]
        }"#;
        assert_eq!(
            parse_v2ray_or_singbox_json_ports(v2rayn),
            (None, Some(10809), Some(10808))
        );

        let singbox = r#"{
            "inbounds": [
                { "type": "mixed", "listen_port": 2334 }
            ]
        }"#;
        assert_eq!(
            parse_v2ray_or_singbox_json_ports(singbox),
            (Some(2334), None, None)
        );
    }
}
