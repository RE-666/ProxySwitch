use serde::{Deserialize, Serialize};

pub const DEFAULT_BYPASS_LIST: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyMode {
    Direct,
    Manual,
    Pac,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualProxyConfig {
    pub per_protocol: bool,
    pub host: String,
    pub port: u16,
    pub http_host: String,
    pub http_port: Option<u16>,
    pub https_host: String,
    pub https_port: Option<u16>,
    pub socks_host: String,
    pub socks_port: Option<u16>,
    pub bypass_list: String,
    pub bypass_local: bool,
}

impl Default for ManualProxyConfig {
    fn default() -> Self {
        Self {
            per_protocol: false,
            host: "127.0.0.1".to_string(),
            port: 7890,
            http_host: "127.0.0.1".to_string(),
            http_port: Some(7890),
            https_host: "127.0.0.1".to_string(),
            https_port: Some(7890),
            socks_host: "127.0.0.1".to_string(),
            socks_port: Some(7891),
            bypass_list: DEFAULT_BYPASS_LIST.to_string(),
            bypass_local: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PacProxyConfig {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppIdentity {
    pub app_key: String,
    pub app_name: String,
    pub core_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub color: String,
    pub mode: ProxyMode,
    pub manual: Option<ManualProxyConfig>,
    pub pac: Option<PacProxyConfig>,
    #[serde(default)]
    pub builtin_direct: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_identity: Option<AppIdentity>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UiMode {
    Simple,
    Standard,
}

impl Default for UiMode {
    fn default() -> Self {
        Self::Simple
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub minimize_to_tray: bool,
    pub auto_start: bool,
    pub start_minimized: bool,
    pub poll_interval_secs: u64,
    #[serde(default = "default_true")]
    pub sync_env_vars: bool,
    #[serde(default)]
    pub ui_mode: UiMode,
    #[serde(default = "default_true")]
    pub auto_update: bool,
    #[serde(default)]
    pub update_mirror_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_update_version: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            minimize_to_tray: true,
            auto_start: false,
            start_minimized: true,
            poll_interval_secs: 3,
            sync_env_vars: true,
            ui_mode: UiMode::Simple,
            auto_update: true,
            update_mirror_url: String::new(),
            skipped_update_version: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub version: u32,
    pub last_applied_profile_id: Option<String>,
    pub profiles: Vec<ProxyProfile>,
    pub settings: AppSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxyState {
    pub proxy_enable: bool,
    pub proxy_server: String,
    pub proxy_override: String,
    pub auto_config_url: String,
    pub effective_mode: ProxyMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PortProbeStatus {
    Online,
    Partial,
    Offline,
    OccupiedByOther,
    Na,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EndpointProbe {
    pub host: String,
    pub port: u16,
    pub listening: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStatus {
    pub profile_id: String,
    pub port_status: PortProbeStatus,
    pub checked_endpoints: Vec<EndpointProbe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupied_by_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_owner_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_owner_core: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_icon_data_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EnvProxyState {
    pub http_proxy: Option<String>,
    pub https_proxy: Option<String>,
    pub all_proxy: Option<String>,
    pub no_proxy: Option<String>,
    pub has_lowercase_duplicates: bool,
    pub in_sync: bool,
    pub has_any_proxy_var: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveProxyOwner {
    pub app_key: String,
    pub app_name: String,
    pub core_name: String,
    pub exe_path: Option<String>,
    pub icon_data_url: Option<String>,
    pub pid: u32,
    pub ports: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningVpnInfo {
    pub profile_id: String,
    pub name: String,
    pub detail: String,
    pub endpoint: String,
    pub protocol: ProxyProtocolKind,
    pub ports: Vec<u16>,
    pub active: bool,
    pub app_key: String,
    pub app_name: String,
    pub core_name: String,
    pub exe_path: Option<String>,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub config: AppConfig,
    pub system_state: SystemProxyState,
    pub env_state: EnvProxyState,
    pub matched_profile_id: Option<String>,
    pub external_modified: bool,
    pub port_statuses: Vec<ProfileStatus>,
    pub running_vpns: Vec<RunningVpnInfo>,
    pub active_proxy_owner: Option<ActiveProxyOwner>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    pub snapshot: AppSnapshot,
    pub port_offline_warning: bool,
    pub port_occupied_by: Option<String>,
    pub env_synced: bool,
    pub env_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub added_count: usize,
    pub updated_count: usize,
    pub snapshot: AppSnapshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScanSource {
    Running,
    Config,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProxyProtocolKind {
    Mixed,
    HttpAndSocks,
    Http,
    Socks5,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredVpn {
    pub scan_id: String,
    pub name: String,
    pub detail: String,
    pub source: ScanSource,
    pub running: bool,
    pub protocol: ProxyProtocolKind,
    pub ports: Vec<u16>,
    pub suggested_profile: ProxyProfile,
    pub already_exists: bool,
    pub existing_profile_name: Option<String>,
    pub app_key: String,
    pub app_name: String,
    pub core_name: String,
    pub exe_path: Option<String>,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub items: Vec<DiscoveredVpn>,
    pub scanned_listening_ports: usize,
    pub scanned_config_files: usize,
}

impl ProxyProfile {
    /// Compact labels fit tray menus. The full view includes hosts and PAC URLs.
    pub fn format_endpoint(&self, compact: bool) -> String {
        match self.mode {
            ProxyMode::Direct => "直连".into(),
            ProxyMode::Pac if compact => "PAC".into(),
            ProxyMode::Pac => self.pac.as_ref().map(|p| p.url.clone()).unwrap_or_default(),
            ProxyMode::Manual => {
                let Some(m) = &self.manual else {
                    return if compact { "手动" } else { "未配置" }.into();
                };
                if !m.per_protocol {
                    return format!("{}:{}", m.host.trim(), m.port);
                }
                let mut parts = Vec::new();
                for (label, host, port) in [
                    ("HTTP", &m.http_host, m.http_port),
                    ("HTTPS", &m.https_host, m.https_port),
                    ("SOCKS", &m.socks_host, m.socks_port),
                ] {
                    if let Some(p) = port {
                        if compact {
                            parts.push(format!("{label}:{p}"));
                        } else if !host.is_empty() {
                            parts.push(format!("{label} {host}:{p}"));
                        }
                    }
                }
                if compact {
                    parts.join(" ")
                } else if parts.is_empty() {
                    "分协议未配置".into()
                } else {
                    parts.join(" · ")
                }
            }
        }
    }
}
