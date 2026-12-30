# ProxySwitch 项目导航

Windows / macOS / Linux · Cargo Workspace 共享核心（`crates/proxyswitch-core`）+ **双桌面壳**（低内存双进程版 `src-lite/`：`ProxySwitch-Lite`；高内存常驻 Tauri 2 版 `src-tauri/`：`ProxySwitch`）+ 共享 React 19 / TypeScript / Vite 前端（`src/`）。项目概览见 [README.md](README.md)，版本规范见 [VERSIONING.md](VERSIONING.md)，更新记录见 [CHANGELOG.md](CHANGELOG.md)。

## 目录与修改位置

| 目录 | 说明 |
| --- | --- |
| `crates/proxyswitch-core/src/` | 共享纯 Rust 业务逻辑（零 Tauri/WebView 依赖）：`models.rs`、`config_store.rs`、`paths.rs`、`edition.rs`、`single_instance.rs`、`controller.rs`、`tray_model.rs`、`state.rs`、`simple_mode.rs`、`autostart.rs`、`proxy_win.rs`、`env_win.rs`、`port_check.rs`、`app_identity/*`、`vpn_scanner/*`、`updater/*` |
| `src-lite/src/` | 低内存双进程壳（单 exe 双角色）：`main.rs`（参数分流）、`daemon.rs`（纯 Rust 托盘常驻，Windows 原生 Win32 消息窗口）、`ui_host.rs`（子进程与管道调度）、`ui_window.rs`（`--ui-window` `tao` + `wry` 内嵌 `dist/`）、`ipc.rs`（`\x1ePSIPC1:` 帧前缀 JSON-RPC）、`tray.rs` |
| `src-tauri/src/` | 现行高内存常驻 Tauri 2 壳：`lib.rs`、`tray.rs`、`main.rs`（关窗 `hide` 秒开，保留完整 23 个 IPC 命令） |
| `src/` | 共享 React 19 + TypeScript + CSS 前端；`src/api.ts` 自动在 `window.__psLiteBridge` 与 `@tauri-apps/api` 之间路由 |
| `installer/proxyswitch-lite.nsi` | `ProxySwitch-Lite` Windows NSIS 安装脚本 |
| `scripts/` | `check-version.mjs`、`test-ui.mjs`、`build-lite.ps1`、`build-installer.ps1`、`bench-memory.ps1` |

## 运行约束

- 两版共用 `config.json`（`version: 1`）、兼容 `tauri-plugin-single-instance` 的单实例互斥锁与 `HKCU\...\Run\ProxySwitch` 自启项。
- 隔离对比与基准测试使用 `PROXYSWITCH_CONFIG_DIR`（`uiMode: "standard"`, `syncEnvVars: false`, `autoUpdate: false`）与独立 `PROXYSWITCH_INSTANCE_KEY`。
- `vpn_scanner` 主动探测前必须经过 `should_probe_listener` 两阶段门禁，防止击毁本地 OAuth 回调服务（如 Gemini / Codex）。
- 禁止在用户桌面创建或同步 `ProxySwitch` 文件夹，产物仅归档至 `releases/vX.Y.Z/`。

## 构建与验证

```powershell
npm run build
npm run test:ui
cargo test --workspace --locked --lib --bins
npm run check:version
npm run build:lite       # 产出 releases/vX.Y.Z/ProxySwitch-Lite.exe 与 _setup.exe
npm run build:installer  # 产出 releases/vX.Y.Z/ProxySwitch.exe 与 _setup.exe
```
