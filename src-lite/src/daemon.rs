use std::sync::Arc;

use proxyswitch_core::paths::{app_cache_dir, app_data_dir};
use proxyswitch_core::single_instance::{self, InstanceOutcome};
use proxyswitch_core::{AppEdition, CoreController, CoreEvent, EventSink};
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

use crate::tray::{create_tray, update_tray};
use crate::ui_host::{trim_process_memory, UiHost};

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::collections::VecDeque;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, MSG, WM_APP, WNDCLASSW,
    };

    const WM_REBUILD_TRAY: u32 = WM_APP + 1;
    const WM_SHOW_UI: u32 = WM_APP + 2;
    const WM_OPEN_UPDATE_UI: u32 = WM_APP + 3;
    const WM_QUIT_DAEMON: u32 = WM_APP + 4;
    const WM_TRAY_ICON_EVENT: u32 = WM_APP + 5;
    const WM_TRAY_MENU_EVENT: u32 = WM_APP + 6;

    static MSG_HWND: AtomicIsize = AtomicIsize::new(0);

    fn post(msg: u32) {
        let raw = MSG_HWND.load(Ordering::Acquire);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(raw as HWND, msg, 0, 0);
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn daemon_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn create_hidden_message_window() -> Result<HWND, String> {
        unsafe {
            let class_name = to_wide("ProxySwitchLiteDaemonMsgWnd");
            let hinstance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(daemon_wnd_proc),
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
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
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
            if hwnd.is_null() {
                return Err("创建守护进程消息窗口失败".to_string());
            }
            Ok(hwnd)
        }
    }

    pub fn run_daemon(start_minimized: bool) -> Result<(), String> {
        let _instance_guard = match single_instance::try_acquire(|| {
            post(WM_SHOW_UI);
        }) {
            InstanceOutcome::Primary(guard) => guard,
            InstanceOutcome::SecondarySignaled => return Ok(()),
        };

        let hwnd = create_hidden_message_window()?;
        MSG_HWND.store(hwnd as isize, Ordering::Release);

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("初始化异步运行时失败: {}", e))?;

        let data_dir = app_data_dir()?;
        let cache_dir = app_cache_dir()?;
        let ui_host = UiHost::new();

        let ui_host_for_sink = Arc::clone(&ui_host);
        let sink: EventSink = Arc::new(move |event| match event {
            CoreEvent::SnapshotUpdated(snap) => {
                post(WM_REBUILD_TRAY);
                if let Ok(payload) = serde_json::to_value(&snap) {
                    ui_host_for_sink.broadcast_event("state-updated", payload);
                }
            }
            CoreEvent::UpdateStateChanged(state) => {
                post(WM_REBUILD_TRAY);
                if let Ok(payload) = serde_json::to_value(&state) {
                    ui_host_for_sink.broadcast_event("update-state-changed", payload);
                }
            }
            CoreEvent::OpenUpdateModal => {
                post(WM_OPEN_UPDATE_UI);
            }
            CoreEvent::ShowMainWindow => {
                post(WM_SHOW_UI);
            }
            CoreEvent::RequestExit => {
                post(WM_QUIT_DAEMON);
            }
        });

        let (controller, initial_snapshot) = CoreController::bootstrap(
            AppEdition::Lite,
            data_dir,
            cache_dir,
            sink,
            rt.handle().clone(),
        )?;
        let init_update = controller.get_update_state();
        let tray = create_tray(&initial_snapshot, Some(&init_update))?;

        let tray_queue: Arc<Mutex<VecDeque<TrayIconEvent>>> = Arc::new(Mutex::new(VecDeque::new()));
        let menu_queue: Arc<Mutex<VecDeque<MenuEvent>>> = Arc::new(Mutex::new(VecDeque::new()));

        let tray_queue_cb = Arc::clone(&tray_queue);
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let Ok(mut q) = tray_queue_cb.lock() {
                q.push_back(event);
            }
            post(WM_TRAY_ICON_EVENT);
        }));
        let menu_queue_cb = Arc::clone(&menu_queue);
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            if let Ok(mut q) = menu_queue_cb.lock() {
                q.push_back(event);
            }
            post(WM_TRAY_MENU_EVENT);
        })));

        controller.spawn_background_poller();
        controller.spawn_update_scheduler();

        if !start_minimized {
            let _ = ui_host.open_or_focus(&controller, false);
        }
        trim_process_memory();

        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                match msg.message {
                    WM_REBUILD_TRAY => {
                        if let Some(snap) = controller.last_snapshot() {
                            let u = controller.get_update_state();
                            let _ = update_tray(&tray, &snap, Some(&u));
                        }
                    }
                    WM_SHOW_UI => {
                        let _ = ui_host.open_or_focus(&controller, false);
                    }
                    WM_OPEN_UPDATE_UI => {
                        let _ = ui_host.open_or_focus(&controller, true);
                    }
                    WM_TRAY_ICON_EVENT => {
                        let events: Vec<TrayIconEvent> = tray_queue
                            .lock()
                            .map(|mut q| q.drain(..).collect())
                            .unwrap_or_default();
                        for event in events {
                            if matches!(
                                event,
                                TrayIconEvent::Click {
                                    button: MouseButton::Left,
                                    button_state: MouseButtonState::Up,
                                    ..
                                }
                            ) {
                                let _ = ui_host.open_or_focus(&controller, false);
                            }
                        }
                    }
                    WM_TRAY_MENU_EVENT => {
                        let events: Vec<MenuEvent> = menu_queue
                            .lock()
                            .map(|mut q| q.drain(..).collect())
                            .unwrap_or_default();
                        for event in events {
                            controller.handle_tray_action(event.id().as_ref());
                        }
                    }
                    WM_QUIT_DAEMON => {
                        ui_host.close_and_wait();
                        PostQuitMessage(0);
                    }
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            MSG_HWND.store(0, Ordering::Release);
            let _ = DestroyWindow(hwnd);
        }

        drop(tray);
        ui_host.close_and_wait();
        drop(_instance_guard);
        rt.shutdown_background();
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;
    use tao::event::Event;
    use tao::event_loop::{ControlFlow, EventLoopBuilder};

    enum DaemonEvent {
        RebuildTray,
        ShowUi,
        OpenUpdateUi,
        TrayClick(TrayIconEvent),
        MenuClick(MenuEvent),
        Quit,
    }

    pub fn run_daemon(start_minimized: bool) -> Result<(), String> {
        let event_loop = EventLoopBuilder::<DaemonEvent>::with_user_event().build();
        let proxy_wake = event_loop.create_proxy();

        let _instance_guard = match single_instance::try_acquire(move || {
            let _ = proxy_wake.send_event(DaemonEvent::ShowUi);
        }) {
            InstanceOutcome::Primary(guard) => guard,
            InstanceOutcome::SecondarySignaled => return Ok(()),
        };

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| format!("初始化异步运行时失败: {}", e))?;

        let data_dir = app_data_dir()?;
        let cache_dir = app_cache_dir()?;
        let ui_host = UiHost::new();

        let ui_host_for_sink = Arc::clone(&ui_host);
        let proxy_sink = event_loop.create_proxy();
        let sink: EventSink = Arc::new(move |event| match event {
            CoreEvent::SnapshotUpdated(snap) => {
                let _ = proxy_sink.send_event(DaemonEvent::RebuildTray);
                if let Ok(payload) = serde_json::to_value(&snap) {
                    ui_host_for_sink.broadcast_event("state-updated", payload);
                }
            }
            CoreEvent::UpdateStateChanged(state) => {
                let _ = proxy_sink.send_event(DaemonEvent::RebuildTray);
                if let Ok(payload) = serde_json::to_value(&state) {
                    ui_host_for_sink.broadcast_event("update-state-changed", payload);
                }
            }
            CoreEvent::OpenUpdateModal => {
                let _ = proxy_sink.send_event(DaemonEvent::OpenUpdateUi);
            }
            CoreEvent::ShowMainWindow => {
                let _ = proxy_sink.send_event(DaemonEvent::ShowUi);
            }
            CoreEvent::RequestExit => {
                let _ = proxy_sink.send_event(DaemonEvent::Quit);
            }
        });

        let (controller, initial_snapshot) = CoreController::bootstrap(
            AppEdition::Lite,
            data_dir,
            cache_dir,
            sink,
            rt.handle().clone(),
        )?;
        let init_update = controller.get_update_state();
        let tray = create_tray(&initial_snapshot, Some(&init_update))?;

        let proxy_tray = event_loop.create_proxy();
        TrayIconEvent::set_event_handler(Some(move |e| {
            let _ = proxy_tray.send_event(DaemonEvent::TrayClick(e));
        }));
        let proxy_menu = event_loop.create_proxy();
        MenuEvent::set_event_handler(Some(Arc::new(move |e| {
            let _ = proxy_menu.send_event(DaemonEvent::MenuClick(e));
        })));

        controller.spawn_background_poller();
        controller.spawn_update_scheduler();

        if !start_minimized {
            let _ = ui_host.open_or_focus(&controller, false);
        }

        event_loop.run(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            if let Event::UserEvent(ev) = event {
                match ev {
                    DaemonEvent::RebuildTray => {
                        if let Some(snap) = controller.last_snapshot() {
                            let u = controller.get_update_state();
                            let _ = update_tray(&tray, &snap, Some(&u));
                        }
                    }
                    DaemonEvent::ShowUi => {
                        let _ = ui_host.open_or_focus(&controller, false);
                    }
                    DaemonEvent::OpenUpdateUi => {
                        let _ = ui_host.open_or_focus(&controller, true);
                    }
                    DaemonEvent::TrayClick(e) => {
                        if matches!(
                            e,
                            TrayIconEvent::Click {
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            }
                        ) {
                            let _ = ui_host.open_or_focus(&controller, false);
                        }
                    }
                    DaemonEvent::MenuClick(e) => {
                        controller.handle_tray_action(e.id().as_ref());
                    }
                    DaemonEvent::Quit => {
                        ui_host.close_and_wait();
                        *control_flow = ControlFlow::Exit;
                    }
                }
            }
        });
    }
}

pub use platform::run_daemon;
