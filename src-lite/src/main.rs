#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod daemon;
mod ipc;
mod tray;
mod ui_host;
mod ui_window;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--ui-window") {
        if let Err(err) = ui_window::run_ui_window() {
            eprintln!("ProxySwitch-Lite UI error: {}", err);
            std::process::exit(1);
        }
        return;
    }

    let start_minimized = args.iter().any(|a| a == "--minimized");
    if let Err(err) = daemon::run_daemon(start_minimized) {
        eprintln!("ProxySwitch-Lite daemon error: {}", err);
        std::process::exit(1);
    }
}
