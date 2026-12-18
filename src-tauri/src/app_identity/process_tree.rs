use super::*;

#[cfg(target_os = "windows")]
pub fn snapshot_processes() -> HashMap<u32, ProcessEntry> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut map = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return map;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if !name.is_empty() {
                    map.insert(
                        entry.th32ProcessID,
                        ProcessEntry {
                            parent_pid: entry.th32ParentProcessID,
                            process_name: name,
                        },
                    );
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    map
}

#[cfg(target_os = "windows")]
pub fn query_process_exe_path(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 || pid == 4 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        if ok != 0 && size > 0 {
            Some(String::from_utf16_lossy(&buf[..size as usize]))
        } else {
            None
        }
    }
}

#[cfg(target_os = "linux")]
pub fn snapshot_processes() -> HashMap<u32, ProcessEntry> {
    let mut map = HashMap::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return map;
    };
    for entry in entries.flatten() {
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(pid) = file_name.parse::<u32>() else {
            continue;
        };
        let stat_path = entry.path().join("stat");
        let Ok(stat) = std::fs::read_to_string(stat_path) else {
            continue;
        };
        let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
            continue;
        };
        if close <= open {
            continue;
        }
        let comm = stat[open + 1..close].trim().to_string();
        let rest = stat[close + 1..].trim_start();
        let mut fields = rest.split_whitespace();
        let _state = fields.next();
        let Some(ppid_str) = fields.next() else {
            continue;
        };
        let Ok(parent_pid) = ppid_str.parse::<u32>() else {
            continue;
        };
        let process_name = query_process_exe_path(pid)
            .and_then(|p| {
                Path::new(&p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(ToString::to_string)
            })
            .unwrap_or(comm);
        if !process_name.is_empty() {
            map.insert(
                pid,
                ProcessEntry {
                    parent_pid,
                    process_name,
                },
            );
        }
    }
    map
}

#[cfg(target_os = "linux")]
pub fn query_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    std::fs::read_link(format!("/proc/{}/exe", pid))
        .ok()
        .and_then(|p| p.to_str().map(ToString::to_string))
}

#[cfg(target_os = "macos")]
pub fn snapshot_processes() -> HashMap<u32, ProcessEntry> {
    let mut map = HashMap::new();
    let Ok(out) = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,comm="])
        .output()
    else {
        return map;
    };
    if !out.status.success() {
        return map;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((pid_str, rest1)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let rest1 = rest1.trim_start();
        let Some((ppid_str, comm)) = rest1.split_once(char::is_whitespace) else {
            continue;
        };
        let (Ok(pid), Ok(parent_pid)) = (pid_str.parse::<u32>(), ppid_str.parse::<u32>()) else {
            continue;
        };
        let comm_path = comm.trim();
        let process_name = Path::new(comm_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(comm_path)
            .to_string();
        if !process_name.is_empty() {
            map.insert(
                pid,
                ProcessEntry {
                    parent_pid,
                    process_name,
                },
            );
        }
    }
    map
}

#[cfg(target_os = "macos")]
pub fn query_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let out = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Walk up parent PIDs (up to 4 hops) to find the host GUI process that spawned a proxy core,
/// stopping immediately before unrelated launchers/desktop organizers (e.g. Arke, Explorer, Listary).
fn find_host_process_with_lookup<F>(
    listening_pid: u32,
    listening_name: &str,
    listening_exe_path: Option<String>,
    processes: &HashMap<u32, ProcessEntry>,
    mut lookup_exe: F,
) -> (u32, String, Option<String>)
where
    F: FnMut(u32) -> Option<String>,
{
    let mut best_pid = listening_pid;
    let mut best_name = listening_name.to_string();
    let mut best_exe = listening_exe_path;

    let mut curr_pid = listening_pid;
    let mut visited = HashSet::new();
    visited.insert(curr_pid);

    for _ in 0..4 {
        let Some(entry) = processes.get(&curr_pid) else {
            break;
        };
        let parent_pid = entry.parent_pid;
        if parent_pid == 0 || parent_pid == 4 || !visited.insert(parent_pid) {
            break;
        }
        let Some(parent_entry) = processes.get(&parent_pid) else {
            break;
        };
        if is_non_vpn_parent_process(&parent_entry.process_name) {
            break;
        }
        let Some(parent_exe) = lookup_exe(parent_pid) else {
            break;
        };

        let same_app_tree = best_exe
            .as_deref()
            .is_some_and(|b_exe| paths_share_app_root(b_exe, &parent_exe));
        let curr_is_core = is_core_or_helper_process(&best_name);
        let related_to_core = curr_is_core
            && (processes_share_brand_token(&best_name, &parent_entry.process_name)
                || is_known_vpn_gui_name(&parent_entry.process_name));

        if !same_app_tree && !related_to_core {
            break;
        }

        best_pid = parent_pid;
        best_name = parent_entry.process_name.clone();
        best_exe = Some(parent_exe);
        curr_pid = parent_pid;
    }

    // Sibling GUI fallback when core is detached or launched via Windows service
    if best_pid == listening_pid && is_core_or_helper_process(&best_name) {
        if let Some(ref core_exe) = best_exe {
            let mut candidate_pids: Vec<u32> = processes.keys().copied().collect();
            candidate_pids.sort_unstable();
            for cand_pid in candidate_pids {
                if cand_pid == listening_pid || cand_pid == 0 || cand_pid == 4 {
                    continue;
                }
                let Some(cand_entry) = processes.get(&cand_pid) else {
                    continue;
                };
                if is_non_vpn_parent_process(&cand_entry.process_name)
                    || is_core_or_helper_process(&cand_entry.process_name)
                {
                    continue;
                }
                if let Some(cand_exe) = lookup_exe(cand_pid) {
                    if paths_share_app_root(core_exe, &cand_exe) {
                        best_pid = cand_pid;
                        best_name = cand_entry.process_name.clone();
                        best_exe = Some(cand_exe);
                        break;
                    }
                }
            }
        }
    }

    (best_pid, best_name, best_exe)
}

pub(super) fn find_host_process(
    listening_pid: u32,
    listening_name: &str,
    listening_exe_path: Option<String>,
    processes: &HashMap<u32, ProcessEntry>,
) -> (u32, String, Option<String>) {
    find_host_process_with_lookup(
        listening_pid,
        listening_name,
        listening_exe_path,
        processes,
        query_process_exe_path,
    )
}

#[cfg(test)]
#[path = "process_tree_tests.rs"]
mod tests;
