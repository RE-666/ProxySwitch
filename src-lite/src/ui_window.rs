use std::io::{BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

use http::Response;
use proxyswitch_core::paths::app_cache_dir;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon as WindowIcon, WindowBuilder};
use wry::{WebContext, WebViewBuilder};

use crate::ipc::{decode_frame, encode_frame, DaemonToUi, UiToDaemon};

mod embedded_dist {
    include!(concat!(env!("OUT_DIR"), "/embedded_dist.rs"));
}

enum UiEvent {
    DaemonMessage(DaemonToUi),
    DaemonDisconnected,
}

const BRIDGE_INIT_SCRIPT: &str = r#"
(function () {
  if (window.__psLiteBridge) return;
  let nextId = 1;
  const pending = new Map();
  const listeners = new Map();

  function post(msg) {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(JSON.stringify(msg));
    }
  }

  window.__psLiteReceive = function (msg) {
    if (!msg || typeof msg !== "object") return;
    if (msg.type === "response") {
      const entry = pending.get(msg.id);
      if (!entry) return;
      pending.delete(msg.id);
      if (msg.ok) {
        entry.resolve(msg.data);
      } else {
        entry.reject(new Error(msg.error || "操作失败"));
      }
      return;
    }
    if (msg.type === "event") {
      const set = listeners.get(msg.event);
      if (!set) return;
      const evt = { payload: msg.payload };
      set.forEach((cb) => {
        try { cb(evt); } catch (_err) {}
      });
    }
  };

  window.__psLiteBridge = {
    invoke: function (method, params) {
      return new Promise(function (resolve, reject) {
        const id = nextId++;
        pending.set(id, { resolve, reject });
        post({ type: "request", id, method, params: params || {} });
      });
    },
    listen: function (eventName, cb) {
      let set = listeners.get(eventName);
      if (!set) {
        set = new Set();
        listeners.set(eventName, set);
      }
      set.add(cb);
      return Promise.resolve(function () {
        set.delete(cb);
      });
    },
  };
})();
"#;

fn load_window_icon() -> Option<WindowIcon> {
    const ICON_PNG: &[u8] = include_bytes!("../../src-tauri/icons/32x32.png");
    let decoder = png::Decoder::new(std::io::Cursor::new(ICON_PNG));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];
    WindowIcon::from_rgba(bytes.to_vec(), info.width, info.height).ok()
}

fn send_to_daemon(stdout: &Arc<Mutex<std::io::Stdout>>, msg: &UiToDaemon) {
    if let Ok(frame) = encode_frame(msg) {
        if let Ok(mut out) = stdout.lock() {
            let _ = out.write_all(frame.as_bytes());
            let _ = out.flush();
        }
    }
}

pub fn run_ui_window() -> Result<(), String> {
    let event_loop = EventLoopBuilder::<UiEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut win_builder = WindowBuilder::new()
        .with_title("ProxySwitch - 系统代理快切")
        .with_inner_size(LogicalSize::new(880.0, 640.0))
        .with_min_inner_size(LogicalSize::new(720.0, 520.0))
        .with_resizable(true);
    if let Some(icon) = load_window_icon() {
        win_builder = win_builder.with_window_icon(Some(icon));
    }
    let window = win_builder
        .build(&event_loop)
        .map_err(|e| format!("创建 UI 窗口失败: {}", e))?;

    let cache_dir = app_cache_dir()?.join("WebView2Lite");
    let _ = std::fs::create_dir_all(&cache_dir);
    let mut web_context = WebContext::new(Some(cache_dir));

    let stdout = Arc::new(Mutex::new(std::io::stdout()));
    let stdout_ipc = Arc::clone(&stdout);
    let minimize_to_tray = Arc::new(Mutex::new(true));
    let minimize_flag_ipc = Arc::clone(&minimize_to_tray);

    #[cfg(target_os = "windows")]
    let app_url = "http://proxyswitch.localhost/index.html";
    #[cfg(not(target_os = "windows"))]
    let app_url = "proxyswitch://localhost/index.html";

    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_custom_protocol("proxyswitch".into(), move |_id, request| {
            let raw_path = request.uri().path();
            let decoded_path = raw_path.trim_start_matches('/');
            let lookup = if decoded_path.is_empty() {
                "index.html"
            } else {
                decoded_path
            };
            let asset = embedded_dist::get_asset(lookup)
                .or_else(|| embedded_dist::get_asset("index.html"));
            match asset {
                Some((bytes, mime)) => Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Cache-Control", "no-store")
                    .body(std::borrow::Cow::Borrowed(bytes))
                    .unwrap(),
                None => Response::builder()
                    .status(404)
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .body(std::borrow::Cow::Borrowed(b"Asset not found".as_slice()))
                    .unwrap(),
            }
        })
        .with_initialization_script(BRIDGE_INIT_SCRIPT)
        .with_ipc_handler(move |request| {
            if let Ok(msg) = serde_json::from_str::<UiToDaemon>(request.body()) {
                send_to_daemon(&stdout_ipc, &msg);
            }
        })
        .with_url(app_url)
        .build(&window)
        .map_err(|e| format!("创建 WebView 失败: {}", e))?;

    // Background stdin reader forwarding daemon responses/events onto the UI event loop.
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let reader = BufReader::new(stdin.lock());
        for line_res in reader.lines() {
            let Ok(line) = line_res else {
                break;
            };
            if let Some(msg) = decode_frame::<DaemonToUi>(&line) {
                let _ = proxy.send_event(UiEvent::DaemonMessage(msg));
            }
        }
        let _ = proxy.send_event(UiEvent::DaemonDisconnected);
    });

    send_to_daemon(&stdout, &UiToDaemon::Ready);

    let mut webview_opt = Some(webview);
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(UiEvent::DaemonMessage(msg)) => match msg {
                DaemonToUi::Control { action } => match action.as_str() {
                    "focus" => {
                        window.set_minimized(false);
                        window.set_visible(true);
                        window.set_focus();
                    }
                    "close" => {
                        drop(webview_opt.take());
                        *control_flow = ControlFlow::Exit;
                        std::process::exit(0);
                    }
                    _ => {}
                },
                other => {
                    // Cache minimize_to_tray whenever snapshot updates arrive.
                    if let DaemonToUi::Response {
                        ok: true,
                        data: Some(ref val),
                        ..
                    } = other
                    {
                        if let Some(m) = val
                            .get("config")
                            .and_then(|c| c.get("settings"))
                            .and_then(|s| s.get("minimizeToTray"))
                            .and_then(|b| b.as_bool())
                        {
                            if let Ok(mut g) = minimize_flag_ipc.lock() {
                                *g = m;
                            }
                        }
                    } else if let DaemonToUi::Event {
                        ref event,
                        ref payload,
                    } = other
                    {
                        if event == "state-updated" {
                            if let Some(m) = payload
                                .get("config")
                                .and_then(|c| c.get("settings"))
                                .and_then(|s| s.get("minimizeToTray"))
                                .and_then(|b| b.as_bool())
                            {
                                if let Ok(mut g) = minimize_flag_ipc.lock() {
                                    *g = m;
                                }
                            }
                        }
                    }
                    if let Ok(json) = serde_json::to_string(&other) {
                        if let Some(wv) = webview_opt.as_ref() {
                            let script = format!(
                                "window.__psLiteReceive && window.__psLiteReceive({});",
                                json
                            );
                            let _ = wv.evaluate_script(&script);
                        }
                    }
                }
            },
            Event::UserEvent(UiEvent::DaemonDisconnected) => {
                drop(webview_opt.take());
                std::process::exit(0);
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let min_to_tray = minimize_to_tray.lock().map(|g| *g).unwrap_or(true);
                if min_to_tray {
                    send_to_daemon(&stdout, &UiToDaemon::WindowClosed);
                } else {
                    send_to_daemon(
                        &stdout,
                        &UiToDaemon::Request {
                            id: 0,
                            method: "quit_app".to_string(),
                            params: serde_json::Value::Null,
                        },
                    );
                }
                drop(webview_opt.take());
                std::process::exit(0);
            }
            _ => {}
        }
    });
}
