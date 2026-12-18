use super::*;

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn is_local_v4(dw_local_addr: u32) -> bool {
    let octets = dw_local_addr.to_ne_bytes();
    octets == [0, 0, 0, 0] || octets[0] == 127
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn is_local_v6(addr: [u8; 16]) -> bool {
    addr == [0u8; 16]
        || addr == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]
        || (addr[..12] == [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff] && addr[12] == 127)
}

#[cfg(target_os = "windows")]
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

#[cfg(target_os = "windows")]
fn collect_raw_listeners() -> Vec<(u32, u16)> {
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

    raw_entries
}

#[cfg(target_os = "linux")]
fn collect_raw_listeners() -> Vec<(u32, u16)> {
    let mut inode_ports: HashMap<u64, Vec<u16>> = HashMap::new();

    let parse_proc_tcp = |path: &str, is_v6: bool, map: &mut HashMap<u64, Vec<u16>>| {
        let Ok(content) = fs::read_to_string(path) else {
            return;
        };
        for line in content.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 10 || cols[3] != "0A" {
                continue;
            }
            let Some((ip_hex, port_hex)) = cols[1].split_once(':') else {
                continue;
            };
            let Ok(port) = u16::from_str_radix(port_hex, 16) else {
                continue;
            };
            if port == 0 {
                continue;
            }
            let local_ok = if !is_v6 {
                u32::from_str_radix(ip_hex, 16).is_ok_and(is_local_v4)
            } else if ip_hex.len() == 32 {
                let mut bytes = [0u8; 16];
                let mut ok = true;
                for i in 0..4 {
                    if let Ok(w) = u32::from_str_radix(&ip_hex[i * 8..(i + 1) * 8], 16) {
                        bytes[i * 4..(i + 1) * 4].copy_from_slice(&w.to_ne_bytes());
                    } else {
                        ok = false;
                        break;
                    }
                }
                ok && is_local_v6(bytes)
            } else {
                false
            };
            if !local_ok {
                continue;
            }
            if let Ok(inode) = cols[9].parse::<u64>() {
                if inode > 0 {
                    map.entry(inode).or_default().push(port);
                }
            }
        }
    };

    parse_proc_tcp("/proc/net/tcp", false, &mut inode_ports);
    parse_proc_tcp("/proc/net/tcp6", true, &mut inode_ports);

    if inode_ports.is_empty() {
        return Vec::new();
    }

    let mut raw_entries = Vec::new();
    let mut seen = BTreeSet::new();
    if let Ok(proc_dirs) = fs::read_dir("/proc") {
        for entry in proc_dirs.flatten() {
            let Ok(pid_str) = entry.file_name().into_string() else {
                continue;
            };
            let Ok(pid) = pid_str.parse::<u32>() else {
                continue;
            };
            let Ok(fd_dir) = fs::read_dir(entry.path().join("fd")) else {
                continue;
            };
            for fd in fd_dir.flatten() {
                let Ok(link) = fs::read_link(fd.path()) else {
                    continue;
                };
                let Some(target) = link.to_str() else {
                    continue;
                };
                let Some(inode_str) = target
                    .strip_prefix("socket:[")
                    .and_then(|s| s.strip_suffix(']'))
                else {
                    continue;
                };
                if let Ok(inode) = inode_str.parse::<u64>() {
                    if let Some(ports) = inode_ports.get(&inode) {
                        for &port in ports {
                            if seen.insert((pid, port)) {
                                raw_entries.push((pid, port));
                            }
                        }
                    }
                }
            }
        }
    }

    raw_entries
}

#[cfg(target_os = "macos")]
fn collect_raw_listeners() -> Vec<(u32, u16)> {
    fn is_local_lsof_host(host: &str) -> bool {
        let h = host.trim().trim_start_matches('[').trim_end_matches(']');
        h == "*"
            || h == "0.0.0.0"
            || h == "::"
            || h.eq_ignore_ascii_case("localhost")
            || h == "::1"
            || h.starts_with("127.")
    }

    let Ok(out) = std::process::Command::new("lsof")
        .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pn"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let mut raw_entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current_pid: Option<u32> = None;

    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(pid_part) = line.strip_prefix('p') {
            current_pid = pid_part.trim().parse::<u32>().ok();
        } else if let Some(addr_part) = line.strip_prefix('n') {
            let Some(pid) = current_pid else {
                continue;
            };
            let Some((host, port_str)) = addr_part.rsplit_once(':') else {
                continue;
            };
            let Ok(port) = port_str.trim().parse::<u16>() else {
                continue;
            };
            if port > 0 && is_local_lsof_host(host) && seen.insert((pid, port)) {
                raw_entries.push((pid, port));
            }
        }
    }

    raw_entries
}

pub(super) fn enumerate_local_listeners() -> (Vec<ListeningPort>, HashMap<u32, ProcessEntry>) {
    let raw_entries = collect_raw_listeners();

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
    let base_name = lower_name.strip_suffix(".exe").unwrap_or(&lower_name);
    const SKIP_PROCS: &[&str] = &[
        "system",
        "idle",
        "svchost",
        "lsass",
        "services",
        "wininit",
        "spoolsv",
        "searchindexer",
        "msedge",
        "chrome",
        "firefox",
        "code",
        "devenv",
        "mysqld",
        "postgres",
        "redis-server",
        "mongod",
        "sqlservr",
        "dockerd",
        "com.docker.backend",
        "wslrelay",
        "proxyswitch",
        "antigravity",
    ];
    if SKIP_PROCS.iter().any(|p| base_name == *p) || base_name.starts_with("language_server") {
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
