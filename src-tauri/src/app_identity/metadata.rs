#[cfg(target_os = "windows")]
use super::*;

#[cfg(target_os = "windows")]
unsafe fn query_ver_string(block: *const c_void, sub_block: &str) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::VerQueryValueW;

    let wide = to_wide_null(sub_block);
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len: u32 = 0;
    if VerQueryValueW(block, wide.as_ptr(), &mut ptr, &mut len) == 0 || ptr.is_null() || len == 0 {
        return None;
    }
    let slice = std::slice::from_raw_parts(ptr as *const u16, len as usize);
    let nul_pos = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    let text = String::from_utf16_lossy(&slice[..nul_pos])
        .trim()
        .to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(target_os = "windows")]
pub fn read_pe_version_strings(exe_path: &str) -> (Option<String>, Option<String>) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };

    static CACHE: OnceLock<FileCache<(Option<String>, Option<String>)>> = OnceLock::new();
    CACHE.get_or_init(FileCache::new).get(
        exe_path,
        || {
            let wide_path = to_wide_null(exe_path);
            let mut handle: u32 = 0;
            let size = unsafe { GetFileVersionInfoSizeW(wide_path.as_ptr(), &mut handle) };
            if size == 0 {
                return (None, None);
            }

            let mut data = vec![0u8; size as usize];
            let ok = unsafe {
                GetFileVersionInfoW(wide_path.as_ptr(), 0, size, data.as_mut_ptr().cast())
            };
            if ok == 0 {
                return (None, None);
            }

            let block = data.as_ptr().cast::<c_void>();
            let mut codepages: Vec<String> = Vec::new();

            unsafe {
                let trans_sub = to_wide_null(r"\VarFileInfo\Translation");
                let mut trans_ptr: *mut c_void = std::ptr::null_mut();
                let mut trans_len: u32 = 0;
                if VerQueryValueW(block, trans_sub.as_ptr(), &mut trans_ptr, &mut trans_len) != 0
                    && !trans_ptr.is_null()
                    && trans_len >= 4
                {
                    let count = (trans_len as usize) / 4;
                    let pairs = std::slice::from_raw_parts(trans_ptr as *const [u16; 2], count);
                    for [lang, cp] in pairs.iter().take(4) {
                        codepages.push(format!("{:04x}{:04x}", lang, cp));
                    }
                }
            }

            for fallback in ["040904b0", "040904e4", "080404b0"] {
                if !codepages.iter().any(|c| c.eq_ignore_ascii_case(fallback)) {
                    codepages.push(fallback.to_string());
                }
            }

            let mut product_name = None;
            let mut file_desc = None;

            for cp in &codepages {
                if product_name.is_none() {
                    product_name = unsafe {
                        query_ver_string(block, &format!(r"\StringFileInfo\{}\ProductName", cp))
                    };
                }
                if file_desc.is_none() {
                    file_desc = unsafe {
                        query_ver_string(block, &format!(r"\StringFileInfo\{}\FileDescription", cp))
                    };
                }
                if product_name.is_some() && file_desc.is_some() {
                    break;
                }
            }

            (product_name, file_desc)
        },
        |(product, description)| product.is_some() || description.is_some(),
    )
}

#[cfg(target_os = "windows")]
fn is_ignored_window_title(title: &str) -> bool {
    let lower = title.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower == "default ime"
        || lower == "msctfime ui"
        || lower.starts_with("gdi+ window")
        || lower.starts_with("dde server window")
        || lower.starts_with("cicerouiwndframe")
        || lower == ".net-broadcasteventwindow"
}

#[cfg(target_os = "windows")]
pub fn find_window_title_for_pid(target_pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    };

    if target_pid == 0 || target_pid == 4 {
        return None;
    }

    struct SearchState {
        target_pid: u32,
        titles: Vec<String>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam as *mut SearchState);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != state.target_pid {
            return 1;
        }
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 || len > 128 {
            return 1;
        }
        let mut buf = vec![0u16; (len as usize) + 2];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if copied > 0 {
            let text = String::from_utf16_lossy(&buf[..copied as usize])
                .trim()
                .to_string();
            if !is_ignored_window_title(&text) {
                state.titles.push(text);
            }
        }
        1
    }

    let mut state = SearchState {
        target_pid,
        titles: Vec::new(),
    };
    unsafe {
        EnumWindows(Some(enum_proc), (&mut state as *mut SearchState) as LPARAM);
    }

    // Prefer concise, non-status-looking window titles
    state.titles.into_iter().find(|t| t.chars().count() <= 40)
}

#[cfg(target_os = "macos")]
pub fn read_pe_version_strings(exe_path: &str) -> (Option<String>, Option<String>) {
    use super::FileCache;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::OnceLock;

    fn find_app_plist(exe_path: &str) -> Option<PathBuf> {
        let mut curr = Some(Path::new(exe_path));
        while let Some(p) = curr {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name.ends_with(".app") {
                    let plist = p.join("Contents").join("Info.plist");
                    if plist.is_file() {
                        return Some(plist);
                    }
                }
            }
            curr = p.parent();
        }
        None
    }

    let Some(plist) = find_app_plist(exe_path) else {
        return (None, None);
    };
    let plist_str = plist.to_string_lossy().to_string();

    static CACHE: OnceLock<FileCache<(Option<String>, Option<String>)>> = OnceLock::new();
    CACHE.get_or_init(FileCache::new).get(
        &plist_str,
        || {
            let Ok(out) = Command::new("/usr/bin/plutil")
                .args(["-convert", "json", "-o", "-", &plist_str])
                .output()
            else {
                return (None, None);
            };
            if !out.status.success() {
                return (None, None);
            }
            let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
                return (None, None);
            };
            let display = json
                .get("CFBundleDisplayName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            let bundle = json
                .get("CFBundleName")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            (display.or_else(|| bundle.clone()), bundle)
        },
        |(product, description)| product.is_some() || description.is_some(),
    )
}

#[cfg(target_os = "macos")]
pub fn find_window_title_for_pid(_target_pid: u32) -> Option<String> {
    None
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn read_pe_version_strings(_exe_path: &str) -> (Option<String>, Option<String>) {
    (None, None)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn find_window_title_for_pid(_target_pid: u32) -> Option<String> {
    None
}
