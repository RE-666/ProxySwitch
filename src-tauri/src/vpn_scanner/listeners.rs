use super::*;
fn is_local_v4(dw_local_addr: u32) -> bool {
    let octets = dw_local_addr.to_ne_bytes();
    octets == [0, 0, 0, 0] || octets[0] == 127
}

fn is_local_v6(addr: [u8; 16]) -> bool {
    addr == [0u8; 16]
        || addr == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]
        || (addr[..12] == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff] && addr[12] == 127)
}

fn fetch_tcp_table_raw(family: u16) -> Option<Vec<u32>> {
    use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER,
    };

    let mut size: u32 = 0;
    let first = unsafe {
        GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            0,
            family as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if first != ERROR_INSUFFICIENT_BUFFER && first != NO_ERROR {
        return None;
    }
    if size == 0 {
        return None;
    }
    // Add extra padding in case a new socket opens between the two calls.
    let alloc_bytes = size as usize + 2048;
    let mut words = vec![0u32; (alloc_bytes + 3) / 4];
    let mut actual_size = (words.len() * 4) as u32;
    let second = unsafe {
        GetExtendedTcpTable(
            words.as_mut_ptr().cast(),
            &mut actual_size,
            0,
            family as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        )
    };
    if second != NO_ERROR {
        return None;
    }
    Some(words)
}

pub(super) fn enumerate_local_listeners() -> (Vec<ListeningPort>, HashMap<u32, ProcessEntry>) {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
        MIB_TCPTABLE_OWNER_PID,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    let mut raw_entries: Vec<(u32, u16)> = Vec::new();
    let mut seen: BTreeSet<(u32, u16)> = BTreeSet::new();

    if let Some(words) = fetch_tcp_table_raw(AF_INET) {
        unsafe {
            let table = &*(words.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
            let count = table.dwNumEntries as usize;
            let base = table.table.as_ptr() as *const MIB_TCPROW_OWNER_PID;
            for i in 0..count {
                let row = &*base.add(i);
                if !is_local_v4(row.dwLocalAddr) {
                    continue;
                }
                let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                if port > 0 && seen.insert((row.dwOwningPid, port)) {
                    raw_entries.push((row.dwOwningPid, port));
                }
            }
        }
    }

    if let Some(words) = fetch_tcp_table_raw(AF_INET6) {
        unsafe {
            let table = &*(words.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
            let count = table.dwNumEntries as usize;
            let base = table.table.as_ptr() as *const MIB_TCP6ROW_OWNER_PID;
            for i in 0..count {
                let row = &*base.add(i);
                if !is_local_v6(row.ucLocalAddr) {
                    continue;
                }
                let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                if port > 0 && seen.insert((row.dwOwningPid, port)) {
                    raw_entries.push((row.dwOwningPid, port));
                }
            }
        }
    }

    let processes = snapshot_processes();
    let mut exe_cache: HashMap<u32, Option<String>> = HashMap::new();

    let listeners = raw_entries
        .into_iter()
        .map(|(pid, port)| {
            let exe_path = exe_cache
                .entry(pid)
                .or_insert_with(|| crate::app_identity::query_process_exe_path(pid))
                .clone();
            let process_name = processes
                .get(&pid)
                .map(|p| p.process_name.clone())
                .or_else(|| {
                    exe_path
                        .as_deref()
                        .and_then(|p| Path::new(p).file_name())
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_else(|| format!("PID {}", pid));
            ListeningPort {
                pid,
                port,
                process_name,
                exe_path,
            }
        })
        .collect();

    (listeners, processes)
}

fn is_known_vpn_keyword(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    const KEYWORDS: &[&str] = &[
        "clash",
        "mihomo",
        "v2ray",
        "xray",
        "sing-box",
        "singbox",
        "hiddify",
        "flclash",
        "neko",
        "shadowsocks",
        "ss-local",
        "trojan",
        "privoxy",
        "karing",
        "sparkle",
        "letsvpn",
        "quickq",
        "v2box",
        "fiddler",
        "charles",
        "whistle",
        "mitm",
        "gost",
        "hysteria",
        "tuic",
        "naive",
        "vpn",
        "proxy",
    ];
    KEYWORDS.iter().any(|k| lower.contains(k))
}

pub(super) fn is_known_http_proxy_tool(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ["fiddler", "charles", "privoxy", "whistle", "mitm"]
        .iter()
        .any(|k| lower.contains(k))
}

pub(super) fn should_skip_listener(item: &ListeningPort) -> bool {
    if item.pid == 0 || item.pid == 4 {
        return true;
    }
    if matches!(item.port, 135 | 139 | 445 | 5040 | 5357 | 7680) {
        return true;
    }
    let lower_name = item.process_name.to_ascii_lowercase();
    const SKIP_PROCS: &[&str] = &[
        "system",
        "idle",
        "svchost.exe",
        "lsass.exe",
        "services.exe",
        "wininit.exe",
        "spoolsv.exe",
        "searchindexer.exe",
        "msedge.exe",
        "chrome.exe",
        "firefox.exe",
        "code.exe",
        "devenv.exe",
        "mysqld.exe",
        "postgres.exe",
        "redis-server.exe",
        "mongod.exe",
        "sqlservr.exe",
        "dockerd.exe",
        "com.docker.backend.exe",
        "wslrelay.exe",
        "proxyswitch.exe",
        "antigravity.exe",
    ];
    if SKIP_PROCS.iter().any(|p| lower_name == *p) || lower_name.starts_with("language_server") {
        return true;
    }

    let combined = format!(
        "{} {}",
        item.process_name,
        item.exe_path.as_deref().unwrap_or_default()
    );
    if item.port >= 49152 && !is_known_vpn_keyword(&combined) {
        return true;
    }

    false
}
