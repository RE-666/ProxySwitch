use super::*;
pub(super) fn build_manual_profile(
    name: &str,
    description: &str,
    color: &str,
    protocol: ProxyProtocolKind,
    mixed_or_http: Option<u16>,
    socks: Option<u16>,
    app_identity: Option<AppIdentity>,
) -> ProxyProfile {
    let manual = match protocol {
        ProxyProtocolKind::Mixed | ProxyProtocolKind::Http => {
            let p = mixed_or_http.unwrap_or(7890);
            ManualProxyConfig {
                per_protocol: false,
                host: "127.0.0.1".to_string(),
                port: p,
                http_host: "127.0.0.1".to_string(),
                http_port: Some(p),
                https_host: "127.0.0.1".to_string(),
                https_port: Some(p),
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(p),
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
            }
        }
        ProxyProtocolKind::HttpAndSocks => {
            let hp = mixed_or_http.unwrap_or(7890);
            let sp = socks.unwrap_or(hp);
            ManualProxyConfig {
                per_protocol: true,
                host: "127.0.0.1".to_string(),
                port: hp,
                http_host: "127.0.0.1".to_string(),
                http_port: Some(hp),
                https_host: "127.0.0.1".to_string(),
                https_port: Some(hp),
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(sp),
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
            }
        }
        ProxyProtocolKind::Socks5 => {
            let sp = socks.unwrap_or(1080);
            ManualProxyConfig {
                per_protocol: true,
                host: "127.0.0.1".to_string(),
                port: sp,
                http_host: String::new(),
                http_port: None,
                https_host: String::new(),
                https_port: None,
                socks_host: "127.0.0.1".to_string(),
                socks_port: Some(sp),
                bypass_list: DEFAULT_BYPASS_LIST.to_string(),
                bypass_local: true,
            }
        }
    };

    ProxyProfile {
        id: Uuid::new_v4().to_string(),
        name: name.to_string(),
        description: description.to_string(),
        color: color.to_string(),
        mode: ProxyMode::Manual,
        manual: Some(manual),
        pac: None,
        builtin_direct: false,
        app_identity,
    }
}

pub(super) fn resolve_ports_and_protocol(
    mixed_port: Option<u16>,
    http_port: Option<u16>,
    socks_port: Option<u16>,
) -> Option<(ProxyProtocolKind, Vec<u16>, Option<u16>, Option<u16>)> {
    if let Some(m) = mixed_port {
        return Some((ProxyProtocolKind::Mixed, vec![m], Some(m), Some(m)));
    }
    match (http_port, socks_port) {
        (Some(h), Some(s)) if h == s => Some((ProxyProtocolKind::Mixed, vec![h], Some(h), Some(s))),
        (Some(h), Some(s)) => Some((
            ProxyProtocolKind::HttpAndSocks,
            vec![h, s],
            Some(h),
            Some(s),
        )),
        (Some(h), None) => Some((ProxyProtocolKind::Http, vec![h], Some(h), None)),
        (None, Some(s)) => Some((ProxyProtocolKind::Socks5, vec![s], None, Some(s))),
        (None, None) => None,
    }
}
