# ProxySwitch

[![Platform](https://img.shields.io/badge/Platform-Windows%20x64-0ea5e9.svg)](#)
[![Tauri](https://img.shields.io/badge/Tauri-2.0-24C8DB.svg)](https://v2.tauri.app/)
[![React](https://img.shields.io/badge/React-19-61DAFB.svg)](https://react.dev/)
[![Version](https://img.shields.io/badge/Version-0.2.1-10b981.svg)](CHANGELOG.md)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

面向 Windows 10/11 (x64) 的轻量级系统代理与 VPN 端口快切工具，基于 **Tauri 2 (Rust) + React 19 + TypeScript + Vite** 构建。

在同时使用多种代理客户端（或命令行工具 / IDE）时，Windows 系统代理设置与 `HTTP_PROXY` / `HTTPS_PROXY` 用户环境变量经常不同步，多个使用相同内核（如 `FlClashCore.exe`）的客户端也容易相互混淆。`ProxySwitch` 通过自动巡检、环境变量联动与软件级进程身份识别，解决这一整套切换与识别问题。

---

## 核心特性

- **双界面模式**
  - **傻瓜模式（默认守护）**：后台周期性探测本机运行中的代理/VPN 客户端，启动即自动切入、多客户端一键切换、全部退出后自动切回直连，避免残留代理导致断网。
  - **标准模式（完整管理）**：支持直连、手动统一代理、手动分协议代理（HTTP / HTTPS / SOCKS）与 PAC 模式切换，支持系统代理捕获、端口扫描与 JSON 导入导出。
- **用户环境变量自动联动**
  - 自动同步 `HKCU\Environment` 下的 `HTTP_PROXY` / `HTTPS_PROXY` / `NO_PROXY`，并清理残留 `ALL_PROXY` 及小写重复变量。
  - 外部程序修改系统代理时自动跟随对齐，切回直连、PAC 或纯 SOCKS5 时自动清空，并广播 `WM_SETTINGCHANGE`。
- **同内核软件级身份识别**
  - 基于端口监听 PID 回溯进程树宿主 GUI，结合 PE 版本信息、窗口标题与安装路径精准区分共享同一内核的不同客户端（并阻断桌面启动器/文件夹工具误识别）。
  - 同端口被其他软件占用时明确提示 `occupiedByOther`，不会误判为目标客户端在线。
- **真实图标与系统集成**
  - 从客户端 `.exe` 实时提取并有界缓存真实图标（不写入配置文件）。
  - 提供动态状态托盘图标、托盘右键快速切换菜单、关闭最小化到托盘与开机静默自启动（`--minimized`）。

---

## 下载与使用（终端用户）

1. 前往本仓库 **Releases** 页面下载最新版本的独立程序 `ProxySwitch.exe`（或 `ProxySwitch_setup.exe` 安装包）。
2. 确保系统已安装 **Microsoft Edge WebView2 Runtime**（Windows 11 默认自带，Windows 10 若缺少可从微软官网安装）。
3. 双击运行即可在右下角系统托盘与主窗口中使用。
4. 用户配置自动保存在 `%APPDATA%\com.proxyswitch.app\config.json`（若需切换至或备份配置，请先退出托盘程序）。

> 注意：若刚发生环境变量同步或清空，已打开的终端或 IDE 需重启窗口后才会重新继承最新用户环境变量。

---

## 本地开发与构建

### 前置条件

- Windows 10/11 (x64)
- Node.js 20+
- Rust Stable (MSVC) + Visual Studio Build Tools（`vcvars64.bat`）

### 常用命令

```bat
:: 1. 安装前端依赖
npm ci

:: 2. 校验所有版本清单与更新日志一致性
npm run check:version

:: 3. 运行 Rust 单元测试（需先加载 MSVC x64 环境，如 vcvars64.bat）
cargo test --locked --manifest-path src-tauri/Cargo.toml

:: 4. 构建前端与运行 UI 静态检查
npm run build
npm run test:ui

:: 5. 仅构建独立版 ProxySwitch.exe
node_modules\.bin\tauri.cmd build --no-bundle

:: 6. 构建独立版 + NSIS 安装包（默认跳过 MSI；如需额外生成 MSI 请传 -IncludeMsi）
npm run build:installer -- -SkipDesktop
```

> Windows PowerShell 若限制 `npm.ps1` 执行，请改用 `npm.cmd`（例如 `npm.cmd ci`、`npm.cmd run build`）。

---

## 文档索引

- **开发与架构文档**：[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)（架构图、模块职责、17 个 IPC 命令契约、进程识别与缓存机制、二次开发指南）
- **AI / 快速导航**：[AGENTS.md](AGENTS.md)
- **更新记录**：[CHANGELOG.md](CHANGELOG.md)
- **版本管理规范**：[VERSIONING.md](VERSIONING.md)
- **开源协议**：[LICENSE](LICENSE)
