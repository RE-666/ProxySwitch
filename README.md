# ProxySwitch

[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Linux-0ea5e9.svg)](#)
[![Tauri](https://img.shields.io/badge/Tauri-2.0-24C8DB.svg)](https://v2.tauri.app/)
[![React](https://img.shields.io/badge/React-19-61DAFB.svg)](https://react.dev/)
[![Version](https://img.shields.io/badge/Version-0.4.0-10b981.svg)](CHANGELOG.md)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

面向 **Windows / macOS / Linux** 的轻量级系统代理与 VPN 端口快切工具，采用 **Cargo Workspace 共享核心（`crates/proxyswitch-core`）+ 双桌面壳 + 共享 React 19 / TypeScript / Vite 前端**：

- **`ProxySwitch-Lite`（低内存双进程版，Windows 首期完整交付）**：单 exe 双角色（纯 Rust 托盘常驻 + 点击按需拉起 `--ui-window` `tao`+`wry` 子进程渲染内嵌 React+CSS，关窗即退出进程回收全部 WebView2 内存，零 TCP 端口占用）。
- **`ProxySwitch`（高内存常驻 Tauri 2 版，全平台保留）**：关窗仅隐藏窗口实现秒开，覆盖 Windows / macOS / Linux 三端安装包。

两版共用同一套 `config.json`（版本 `1`）、跨版本单实例互斥锁与开机自启项。

在同时使用多种代理客户端（或命令行工具 / IDE）时，操作系统代理设置与 `HTTP_PROXY` / `HTTPS_PROXY` 环境变量经常不同步，多个使用相同内核（如 `FlClashCore` / `mihomo`）的客户端也容易相互混淆。`ProxySwitch` 通过自动巡检、环境变量联动与软件级进程身份识别，解决这一整套切换与识别问题。

---

## 核心特性

- **双界面模式**
  - **简易模式（默认守护）**：后台周期性探测本机运行中的代理/VPN 客户端，启动即自动切入、多客户端一键切换、全部退出后自动切回直连，避免残留代理导致断网。
  - **标准模式（完整管理）**：支持直连、手动统一代理、手动分协议代理（HTTP / HTTPS / SOCKS）与 PAC 模式切换，支持系统代理捕获、端口扫描与 JSON 导入导出。
- **跨平台系统代理与环境变量自动联动**
  - **Windows**：写入 `Internet Settings` 注册表并通知 WinINet，同步 `HKCU\Environment` 环境变量并清理 `ALL_PROXY` / 小写重复项。
  - **macOS**：通过 `networksetup` 同步活跃网络服务代理；托管 `~/.config/proxyswitch/proxy.env`（自动挂接 `~/.zshrc` / `~/.bash_profile` / `~/.bashrc`）并联动 `launchctl setenv`。
  - **Linux**：支持 GNOME（`gsettings`）与 KDE（`kioslaverc`）系统代理；托管 `~/.config/proxyswitch/proxy.env`（自动挂接 Shell 启动脚本）。
- **同内核软件级身份识别**
  - 基于端口监听 PID（Windows `GetExtendedTcpTable`、macOS `lsof`、Linux `/proc/net/tcp*`）回溯进程树宿主 GUI，结合 PE / `.app` `Info.plist` / 安装路径精准区分共享同一内核的不同客户端。
  - 同端口被其他软件占用时明确提示 `occupiedByOther`，不会误判为目标客户端在线。
- **GitHub Releases 自动更新与校验**
  - 启动 5 秒后及每 6 小时自动检查正式版更新（自动跟随实时系统代理，支持在设置中配置可选的下载镜像前缀），后台流式下载并强制校验 `SHA256SUMS.txt` 后提醒用户点击确认。
  - Windows 便携版 / Linux AppImage 支持原地备份替换并重启；Windows NSIS 自动拉起安装程序；macOS / Linux `.deb` 校验后打开安装包或下载目录。
- **真实图标与系统集成**
  - Windows 从 `.exe` 实时提取并有界缓存真实图标（不写入配置文件）；macOS / Linux 优雅回退为首字母徽章。
  - 提供动态状态托盘图标、托盘右键快速切换菜单、关闭最小化到托盘与三端原生开机静默自启动（`--minimized`）。

---

## 下载与使用（终端用户）

前往本仓库 **Releases** 页面下载对应系统成品（无需安装 Node.js）：

- **Windows (x64)**：`ProxySwitch_setup.exe`（NSIS 安装包）或免安装独立版 `ProxySwitch.exe`（依赖系统 Edge WebView2 Runtime，Win11 默认自带）。
- **macOS**：Apple Silicon 选 `ProxySwitch_<version>_aarch64.dmg`，Intel 选 `ProxySwitch_<version>_x64.dmg`。由于本版未配置 Apple Developer 商业签名，首次打开若提示“无法验证开发者”，可执行一次：
  ```bash
  xattr -cr /Applications/ProxySwitch.app
  ```
- **Linux (x64)**：Debian/Ubuntu 选 `ProxySwitch_<version>_amd64.deb`（`sudo apt install ./ProxySwitch_*.deb`），通用发行版可选 `ProxySwitch_<version>_amd64.AppImage`（`chmod +x` 后运行）。

### 配置文件路径

统一使用应用标识 `com.proxyswitch.desktop`（Windows 旧版 `com.proxyswitch.app\config.json` 会在首次启动时自动迁移并保留原文件备份）：

- **Windows**：`%APPDATA%\com.proxyswitch.desktop\config.json`
- **macOS**：`~/Library/Application Support/com.proxyswitch.desktop/config.json`
- **Linux**：`$XDG_CONFIG_HOME/com.proxyswitch.desktop/config.json`（默认 `~/.config/com.proxyswitch.desktop/config.json`）

> 注意：若刚发生环境变量同步或清空，Windows 已打开的终端/IDE 需重启窗口，macOS/Linux 新开终端或执行 `source ~/.config/proxyswitch/proxy.env` 后生效。

---

## 本地开发与构建

### 前置条件

- **全平台**：Node.js 20+、Rust Stable
- **Windows**：Visual Studio Build Tools（`vcvars64.bat`）
- **macOS**：Xcode Command Line Tools（`xcode-select --install`）
- **Linux (Ubuntu/Debian)**：`libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev pkg-config`

### 常用命令 & 云端多平台打包

```bat
:: 1. 安装前端依赖
npm ci

:: 2. 校验所有版本清单与更新日志一致性
npm run check:version

:: 3. 运行 Rust Workspace 单元测试（Windows 需先加载 vcvars64.bat）
cargo test --workspace --locked --lib --bins

:: 4. 构建前端与运行 UI 静态检查
npm run build
npm run test:ui

:: 5. Windows 打包双进程低内存版 ProxySwitch-Lite（输出至 releases\v<version>\）
npm run build:lite

:: 6. Windows 打包高内存常驻版 ProxySwitch（输出至 releases\v<version>\；如需 MSI 请传 -IncludeMsi）
npm run build:installer

:: 7. 隔离环境对比两版内存占用
pwsh -NoProfile -File scripts/bench-memory.ps1
```

> - 推送 `main`、推送 `v*` 标签或手动触发 GitHub Actions [release.yml](.github/workflows/release.yml) 会自动在云端同时构建 **macOS (`aarch64` / `x64` `.dmg`)**、**Linux (`x64` `.deb` / `.AppImage`)** 与 **Windows (`x64` NSIS / `.exe`)**。
> - PowerShell 7 (pwsh) 若限制 `npm.ps1` 执行，请改用 `npm.cmd`。

---

## 文档索引

- **开发与架构文档**：[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)（架构图、模块职责、23 个 IPC 命令契约、进程识别与缓存机制、二次开发指南）
- **AI / 快速导航**：[AGENTS.md](AGENTS.md)
- **更新记录**：[CHANGELOG.md](CHANGELOG.md)
- **版本管理规范**：[VERSIONING.md](VERSIONING.md)
- **开源协议**：[LICENSE](LICENSE)
