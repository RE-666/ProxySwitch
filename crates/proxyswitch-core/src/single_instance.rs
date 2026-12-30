use crate::paths::{instance_key_override, APP_IDENTIFIER};

fn sanitize_key(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn instance_id_base() -> String {
    match instance_key_override() {
        Some(key) => format!("{}-{}", APP_IDENTIFIER, sanitize_key(&key)),
        None => APP_IDENTIFIER.to_string(),
    }
}

pub enum InstanceOutcome<G> {
    Primary(G),
    SecondarySignaled,
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, RegisterClassW,
        SendMessageTimeoutW, SendMessageW, SMTO_ABORTIFHUNG, WM_COPYDATA, WNDCLASSW,
    };

    const WDA_WAKE_TOKEN: &str = "proxyswitch:wake";

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    static WAKE_CB: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

    unsafe extern "system" fn wake_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_COPYDATA {
            if let Some(cb) = WAKE_CB.get() {
                cb();
            }
            return 1;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub struct SingleInstanceGuard {
        mutex: HANDLE,
        wake_hwnd: HWND,
    }

    unsafe impl Send for SingleInstanceGuard {}

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.wake_hwnd.is_null() {
                    DestroyWindow(self.wake_hwnd);
                    self.wake_hwnd = std::ptr::null_mut();
                }
                if !self.mutex.is_null() {
                    CloseHandle(self.mutex);
                    self.mutex = std::ptr::null_mut();
                }
            }
        }
    }

    pub fn try_acquire<F>(on_wake: F) -> InstanceOutcome<SingleInstanceGuard>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let base = instance_id_base();
        let mutex_name = to_wide(&format!("{}-sim", base));
        let class_name = to_wide(&format!("{}-sic", base));
        let window_title = to_wide(&format!("{}-siw", base));

        unsafe {
            let mutex = CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr());
            let already_exists = GetLastError() == ERROR_ALREADY_EXISTS;
            if already_exists {
                let target = FindWindowW(class_name.as_ptr(), window_title.as_ptr());
                if !target.is_null() {
                    let payload = WDA_WAKE_TOKEN.as_bytes();
                    let cds = COPYDATASTRUCT {
                        dwData: 1,
                        cbData: payload.len() as u32,
                        lpData: payload.as_ptr() as *mut _,
                    };
                    let mut result: usize = 0;
                    let ok = SendMessageTimeoutW(
                        target,
                        WM_COPYDATA,
                        0,
                        &cds as *const COPYDATASTRUCT as LPARAM,
                        SMTO_ABORTIFHUNG,
                        1500,
                        &mut result,
                    );
                    if ok == 0 {
                        let _ = SendMessageW(
                            target,
                            WM_COPYDATA,
                            0,
                            &cds as *const COPYDATASTRUCT as LPARAM,
                        );
                    }
                }
                if !mutex.is_null() {
                    CloseHandle(mutex);
                }
                return InstanceOutcome::SecondarySignaled;
            }

            let _ = WAKE_CB.set(Box::new(on_wake));
            let hinstance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wake_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            let _ = RegisterClassW(&wc);
            let wake_hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );

            InstanceOutcome::Primary(SingleInstanceGuard { mutex, wake_hwnd })
        }
    }

    pub fn notify_existing_instance() -> bool {
        let base = instance_id_base();
        let class_name = to_wide(&format!("{}-sic", base));
        let window_title = to_wide(&format!("{}-siw", base));
        unsafe {
            let target = FindWindowW(class_name.as_ptr(), window_title.as_ptr());
            if target.is_null() {
                return false;
            }
            let payload = WDA_WAKE_TOKEN.as_bytes();
            let cds = COPYDATASTRUCT {
                dwData: 1,
                cbData: payload.len() as u32,
                lpData: payload.as_ptr() as *mut _,
            };
            let mut result: usize = 0;
            SendMessageTimeoutW(
                target,
                WM_COPYDATA,
                0,
                &cds as *const COPYDATASTRUCT as LPARAM,
                SMTO_ABORTIFHUNG,
                1500,
                &mut result,
            ) != 0
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    fn socket_path() -> PathBuf {
        let name = instance_id_base().replace(['.', '-'], "_");
        PathBuf::from(format!("/tmp/{}_si.sock", name))
    }

    pub struct SingleInstanceGuard {
        path: PathBuf,
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    pub fn try_acquire<F>(on_wake: F) -> InstanceOutcome<SingleInstanceGuard>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let path = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&path) {
            let _ = stream.write_all(b"wake");
            return InstanceOutcome::SecondarySignaled;
        }
        let _ = std::fs::remove_file(&path);
        if let Ok(listener) = UnixListener::bind(&path) {
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut s = stream;
                    let mut buf = [0u8; 16];
                    let _ = s.read(&mut buf);
                    on_wake();
                }
            });
        }
        InstanceOutcome::Primary(SingleInstanceGuard { path })
    }

    pub fn notify_existing_instance() -> bool {
        let path = socket_path();
        if let Ok(mut stream) = UnixStream::connect(&path) {
            let _ = stream.write_all(b"wake");
            return true;
        }
        false
    }
}

pub use platform::{notify_existing_instance, try_acquire, SingleInstanceGuard};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_id_base_respects_override_key() {
        let prev = std::env::var_os("PROXYSWITCH_INSTANCE_KEY");
        std::env::set_var("PROXYSWITCH_INSTANCE_KEY", "bench-a.1");
        let keyed = instance_id_base();
        std::env::remove_var("PROXYSWITCH_INSTANCE_KEY");
        let default = instance_id_base();
        if let Some(v) = prev {
            std::env::set_var("PROXYSWITCH_INSTANCE_KEY", v);
        }
        assert_eq!(default, APP_IDENTIFIER);
        assert_eq!(keyed, format!("{}-bench-a_1", APP_IDENTIFIER));
    }
}
