use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use proxyswitch_core::CoreController;
use serde_json::Value;

use crate::ipc::{decode_frame, encode_frame, DaemonToUi, UiToDaemon};

#[cfg(target_os = "windows")]
pub fn trim_process_memory() {
    extern "system" {
        fn SetProcessWorkingSetSize(
            h_process: isize,
            dw_minimum_working_set_size: usize,
            dw_maximum_working_set_size: usize,
        ) -> i32;
    }
    unsafe {
        // Passing (-1, -1) trims idle pages from the daemon working set.
        let _ = SetProcessWorkingSetSize(-1, usize::MAX, usize::MAX);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_process_memory() {}

struct ActiveUi {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    ready: bool,
    pending_open_update: bool,
}

#[derive(Default)]
struct UiHostInner {
    active: Option<ActiveUi>,
}

pub struct UiHost {
    inner: Mutex<UiHostInner>,
}

impl UiHost {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(UiHostInner::default()),
        })
    }

    pub fn open_or_focus(
        self: &Arc<Self>,
        controller: &Arc<CoreController>,
        open_update_modal: bool,
    ) -> Result<(), String> {
        let existing = {
            let mut guard = self.inner.lock().map_err(|_| "UI 宿主锁异常".to_string())?;
            if let Some(active) = guard.active.as_mut() {
                match active.child.try_wait() {
                    Ok(None) => {
                        let stdin = Arc::clone(&active.stdin);
                        let is_ready = active.ready;
                        if open_update_modal && !is_ready {
                            active.pending_open_update = true;
                        }
                        Some((stdin, is_ready))
                    }
                    _ => {
                        guard.active = None;
                        None
                    }
                }
            } else {
                None
            }
        };

        if let Some((stdin, is_ready)) = existing {
            let _ = write_msg(
                &stdin,
                &DaemonToUi::Control {
                    action: "focus".to_string(),
                },
            );
            if open_update_modal && is_ready {
                let _ = write_msg(
                    &stdin,
                    &DaemonToUi::Event {
                        event: "open-update-modal".to_string(),
                        payload: Value::Null,
                    },
                );
            }
            return Ok(());
        }

        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径: {}", e))?;
        let mut cmd = Command::new(exe);
        cmd.arg("--ui-window")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 UI 子进程失败: {}", e))?;
        let child_pid = child.id();
        let child_stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法打开 UI 子进程 stdin".to_string())?;
        let child_stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法打开 UI 子进程 stdout".to_string())?;

        let stdin_arc = Arc::new(Mutex::new(child_stdin));
        {
            let mut guard = self.inner.lock().map_err(|_| "UI 宿主锁异常".to_string())?;
            guard.active = Some(ActiveUi {
                child,
                stdin: Arc::clone(&stdin_arc),
                ready: false,
                pending_open_update: open_update_modal,
            });
        }

        let host_clone = Arc::clone(self);
        let ctrl_clone = Arc::clone(controller);
        let stdin_for_reader = Arc::clone(&stdin_arc);
        std::thread::spawn(move || {
            let reader = BufReader::new(child_stdout);
            for line_res in reader.lines() {
                let Ok(line) = line_res else {
                    break;
                };
                let Some(msg) = decode_frame::<UiToDaemon>(&line) else {
                    continue;
                };
                match msg {
                    UiToDaemon::Ready => {
                        let flush_update = if let Ok(mut guard) = host_clone.inner.lock() {
                            if let Some(active) = guard.active.as_mut() {
                                if active.child.id() == child_pid {
                                    active.ready = true;
                                    let pending = active.pending_open_update;
                                    active.pending_open_update = false;
                                    pending
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if flush_update {
                            let _ = write_msg(
                                &stdin_for_reader,
                                &DaemonToUi::Event {
                                    event: "open-update-modal".to_string(),
                                    payload: Value::Null,
                                },
                            );
                        }
                    }
                    UiToDaemon::Request { id, method, params } => {
                        let ctrl_req = Arc::clone(&ctrl_clone);
                        let stdin_reply = Arc::clone(&stdin_for_reader);
                        std::thread::spawn(move || {
                            let reply = match ctrl_req.dispatch_rpc(&method, params) {
                                Ok(data) => DaemonToUi::Response {
                                    id,
                                    ok: true,
                                    data: Some(data),
                                    error: None,
                                },
                                Err(err) => DaemonToUi::Response {
                                    id,
                                    ok: false,
                                    data: None,
                                    error: Some(err),
                                },
                            };
                            let _ = write_msg(&stdin_reply, &reply);
                        });
                    }
                    UiToDaemon::WindowClosed => {
                        break;
                    }
                }
            }

            // Ensure child is reaped and trim daemon memory back to tray baseline.
            let stale_child = if let Ok(mut guard) = host_clone.inner.lock() {
                let matches = guard
                    .active
                    .as_ref()
                    .is_some_and(|a| a.child.id() == child_pid);
                if matches {
                    guard.active.take().map(|a| a.child)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(mut child) = stale_child {
                for _ in 0..10 {
                    if let Ok(Some(_)) = child.try_wait() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            }
            trim_process_memory();
        });

        Ok(())
    }

    pub fn broadcast_event(&self, event: &str, payload: Value) {
        let stdin = {
            let Ok(guard) = self.inner.lock() else {
                return;
            };
            let Some(active) = guard.active.as_ref() else {
                return;
            };
            if !active.ready {
                return;
            }
            Arc::clone(&active.stdin)
        };
        let _ = write_msg(
            &stdin,
            &DaemonToUi::Event {
                event: event.to_string(),
                payload,
            },
        );
    }

    pub fn close_and_wait(&self) {
        let active = {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            guard.active.take()
        };
        if let Some(mut ui) = active {
            let _ = write_msg(
                &ui.stdin,
                &DaemonToUi::Control {
                    action: "close".to_string(),
                },
            );
            for _ in 0..10 {
                if let Ok(Some(_)) = ui.child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = ui.child.kill();
            let _ = ui.child.wait();
        }
    }
}

fn write_msg(stdin: &Arc<Mutex<ChildStdin>>, msg: &DaemonToUi) -> Result<(), String> {
    let frame = encode_frame(msg)?;
    let mut guard = stdin.lock().map_err(|_| "UI 管道锁异常".to_string())?;
    guard
        .write_all(frame.as_bytes())
        .and_then(|_| guard.flush())
        .map_err(|e| format!("写入 UI 管道失败: {}", e))
}
