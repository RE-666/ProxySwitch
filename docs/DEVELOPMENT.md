# ProxySwitch 开发文档

本文档面向参与 `ProxySwitch` 二次开发、架构理解与构建发版的开发者，内容基于当前代码库（`v0.3.1`，支持 **Windows / macOS / Linux**）实际实现编写。日常快速定位文件与 AI 协作约定另见 [AGENTS.md](../AGENTS.md)。

---

## 1. 开发环境与前置依赖

- **支持平台**：Windows 10/11 (x64)、macOS (Apple Silicon `aarch64` & Intel `x86_64`)、Linux (x64)
- **Node.js**：20 LTS 或更高版本（PowerShell 7 (pwsh) 若默认禁止脚本策略，请使用 `npm.cmd` 或 `cmd.exe` 执行命令）
- **Rust 工具链**：Stable（项目含 `Cargo.lock`，建议使用 `--locked` 构建和测试）
- **平台系统依赖**：
  - **Windows**：Visual Studio Build Tools（`vcvars64.bat`）+ Microsoft Edge WebView2 Runtime
  - **macOS**：Xcode Command Line Tools
  - **Linux (Debian/Ubuntu)**：`libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev pkg-config`

---

## 2. 架构总览与核心数据流

### 2.1 分层架构

```mermaid
flowchart TD
    UI["React 19 UI (App.tsx, Topbar, StatusHero, SimpleModeView, Modals)"]
    Hooks["Hooks (useProxySwitch.ts / useProxyActions.ts)"]
    API["IPC Client (src/api.ts & src/types.ts)"]
    Tauri["Tauri Core & Commands (lib.rs, commands.rs, settings_commands.rs, import_export.rs)"]
    State["Runtime State & Snapshot (state.rs, runtime.rs, simple_mode.rs, poller.rs)"]
    WinSys["Win32 系统层 (proxy_win.rs, env_win.rs, autostart.rs, tray.rs, config_store.rs)"]
    Identity["进程识别与探测 (app_identity/*, vpn_scanner/*, port_check.rs)"]

    UI --> Hooks --> API
    API -- "23 个 invoke 命令" --> Tauri
    Tauri --> State
    State --> WinSys
    State --> Identity
    State -- "publish_snapshot (state-updated + rebuild_tray)" --> API
```

### 2.2 统一快照与状态广播

前端界面与系统托盘共享同一份快照数据结构 `AppSnapshot`：

1. **状态采集与汇总（`runtime.rs`）**：
   - `proxy_win::read_system_proxy` 读取 Windows 系统代理状态 `SystemProxyState`。
   - `env_win::read_env_proxy` 读取用户级代理环境变量状态 `EnvProxyState` 并计算与系统代理的一致性（`inSync`）。
   - `vpn_scanner::snapshot_local_port_owners` 枚举本机端口监听并解析软件归属 `activeProxyOwner`。
   - `port_check::probe_all_profiles_with_owners` 复用同轮端口归属映射，探测全部预设的监听与占用状态 `ProfileStatus[]`。
2. **统一发布（`publish_snapshot`）**：
   - 状态变更后，在主线程通过 `publish_snapshot(app, snapshot)` 先核对 `last_snapshot` 是否仍是最新快照（防止后台旧巡检覆盖新状态），随后同步调用 `tray::rebuild_tray` 刷新托盘图标与右键菜单，并向前端广播 `state-updated` 事件。

---

## 3. 仓库目录与模块职责

### 3.1 Rust 后端（`src-tauri/src/`）

| 模块路径 | 核心职责 |
| --- | --- |
| `main.rs` / `lib.rs` | 二进制入口、单实例插件、启动初始化（支持 `--minimized`）、托盘创建、关窗最小化拦截及 23 个 IPC 命令注册 |
| `state.rs` | `AppRuntimeState` 内存状态、配置路径、手动变更使旧巡检失效的 `revision` 票据机制（`invalidate_scans` / `begin_scan` / `check_scan`） |
| `runtime.rs` | 快照构建（`build_snapshot` / `build_snapshot_with_owners`）、统一广播 `publish_snapshot`、预设应用流水线与环境变量联动 |
| `poller.rs` | 后台巡检线程 `spawn_background_poller`（按 `poll_interval_secs` 1–30s 休眠轮询，简易模式触发自动适配，标准模式同步环境变量与状态） |
| `simple_mode.rs` / `simple_mode_tests.rs` | 简易模式自动选择目标算法、单轮扫描协调、历史启动器误绑定预设的原地自动修复 |
| `commands.rs` | 预设 CRUD、获取快照、系统配置捕获、手动端口探测、退出软件 |
| `settings_commands.rs` | 设置更新（含开机自启动）、UI 模式切换、简易模式立即检测、环境变量立即同步与清空 |
| `import_export.rs` | JSON 预设导入/导出文件对话框、`scan_vpns` 扫描、导入已发现 VPN |
| `models.rs` | 前后端共享模型定义（`AppConfig`、`ProxyProfile`、`AppSnapshot`、`ActiveProxyOwner`、`RunningVpnInfo` 等）与端点显示格式化 |
| `config_store.rs` | 配置文件读取/初始化/原子写入、旧标识 `com.proxyswitch.app` 自动迁移、`ExportBundle` 导入合并 |
| `proxy_win.rs` | 跨平台系统代理读写（Windows 注册表 + WinINet、macOS `networksetup`、Linux GNOME `gsettings` / KDE `kioslaverc`）、回环判定与预设匹配 |
| `env_win.rs` | 跨平台环境变量同步（Windows `HKCU\Environment` + `WM_SETTINGCHANGE`；macOS/Linux `~/.config/proxyswitch/proxy.env` + Shell hook + macOS `launchctl`） |
| `autostart.rs` | 跨平台开机自启动（Windows `HKCU\Run`、macOS `LaunchAgents` plist、Linux XDG `.desktop`） |
| `port_check.rs` | 本地端口并发连通性与软件占用判定（区分 `online` / `partial` / `offline` / `occupiedByOther` / `na`） |
| `tray.rs` / `tray_actions.rs` | 动态 RGBA 托盘图标绘制、上下文菜单构建与菜单点击/切换处理 |
| `app_identity/` | `mod.rs`（统一入口与 `app_key` 匹配）、`process_tree.rs` / `process_rules.rs`（Windows Toolhelp / macOS `ps` / Linux `/proc` 进程树回溯与启动器拦截）、`metadata.rs` / `brand.rs`（Windows PE / macOS `Info.plist` / 安装目录品牌识别）、`icon.rs` / `cache.rs`（Windows GDI 真实图标提取与有界缓存，macOS/Linux 优雅回退 `None`） |
| `vpn_scanner/` | `mod.rs`（单轮扫描入口与端口归属缓存）、`listeners.rs`（Windows `GetExtendedTcpTable` / macOS `lsof` / Linux `/proc/net/tcp*` 监听枚举）、`probe.rs`（HTTP/SOCKS5 协议握手探测）、`config_files.rs`（三端常见客户端配置文件端口解析）、`assemble.rs` / `profiles.rs`（结果归并、去重与生成预设） |
| `updater/` | `mod.rs`（调度与 6 个更新命令）、`version.rs`（严格语义版本、SHA-256 清单与镜像 URL 校验）、`network.rs`（实时系统代理、GitHub API 与跳转回退、流式下载校验）、`install.rs`（跨平台安装形态检测与替换/拉起） |

### 3.2 React 前端（`src/`）

| 路径 | 核心职责 |
| --- | --- |
| `main.tsx` / `App.tsx` | 应用挂载与主布局（共享顶栏、模式视图切换、发现横幅、预设搜索与操作栏、弹窗管理） |
| `hooks/useProxySwitch.ts` | 快照订阅（`state-updated`）、主题切换（`system` / `light` / `dark`）、预设搜索过滤、未收录 VPN 后台静默发现、Toast 提示队列 |
| `hooks/useProxyActions.ts` | 封装全部后端 IPC 调用与结果反馈提示 |
| `api.ts` / `types.ts` | 类型安全的 Tauri `invoke` / `listen` 封装、`formatProfileEndpoint` 与 `protocolLabel` |
| `components/Topbar.tsx` | 共享三段式 Grid 顶栏（左品牌 · 正中固定 `ModeSwitcher` · 右侧检测/刷新与设置） |
| `components/EnvStatusStrip.tsx` | `ModeSwitcher` 按钮组、环境变量摘要条与不一致警告条 |
| `components/StatusHero.tsx` | 标准模式顶部状态卡（当前流量归属、端口监听/占用警告、快速切回直连） |
| `components/SimpleModeView.tsx` | 简易模式主视图（自动守护状态卡、运行中 VPN 列表与一键切换） |
| `components/ProfileCard.tsx` | 标准模式预设卡片（显示真实图标、内核标识、监听状态与操作按钮） |
| `components/ProfileModal.tsx` | 新建/编辑预设弹窗（直连/手动统一/手动分协议/PAC 与绕过列表） |
| `components/ScanVpnModal.tsx` | 扫描本机运行中 VPN 与本地配置文件端口弹窗 |
| `components/SettingsModal.tsx` | 主题、托盘最小化、开机自启动、环境变量管理、软件更新、导入导出与注册表底层状态面板 |
| `components/UpdateModal.tsx` | 更新详情确认框（版本差异、下载进度条、SHA-256 校验状态、更新日志、平台提示与跳过） |
| `components/AppIconBadge.tsx` / `Toast.tsx` | 应用图标徽章（含状态圆点与首字母回退）及通知气泡栈 |
| `styles.css` / `styles/*.css` | 按 `tokens.css` → `layout.css` → `modals.css` → `feedback-scan.css` → `simple-mode.css` 顺序导入的模块化样式表 |

---

## 4. 前后端 IPC 契约

### 4.1 命令列表（23 个 `#[tauri::command]`）

| 命令名 | 入参 | 返回值 | 所属模块 | 说明 |
| --- | --- | --- | --- | --- |
| `get_snapshot` | 无 | `AppSnapshot` | `commands.rs` | 读取系统代理、环境变量、端口监听与当前状态快照 |
| `apply_profile` | `profileId: string` | `ApplyResult` | `commands.rs` | 应用指定预设、同步环境变量并检测端口是否被其他软件占用 |
| `save_profile` | `profile: ProxyProfile` | `AppSnapshot` | `commands.rs` | 新增或更新预设（含参数校验） |
| `delete_profile` | `profileId: string` | `AppSnapshot` | `commands.rs` | 删除预设（内置直连预设不可删除） |
| `duplicate_profile` | `profileId: string` | `AppSnapshot` | `commands.rs` | 复制现有预设 |
| `import_from_system` | `name?: string \| null` | `AppSnapshot` | `commands.rs` | 捕获当前 Windows 系统代理另存为预设 |
| `test_profile_ports` | `profile: ProxyProfile` | `ProfileStatus` | `commands.rs` | 立即探测指定预设的端口监听与归属状态 |
| `update_settings` | `settings: AppSettings` | `AppSnapshot` | `settings_commands.rs` | 保存应用设置并同步开机自启动注册表项 |
| `set_ui_mode` | `mode: UiMode` | `AppSnapshot` | `settings_commands.rs` | 在 `simple`（简易模式）与 `standard`（标准模式）间切换 |
| `reconcile_simple_now` | 无 | `AppSnapshot` | `settings_commands.rs` | 简易模式下立即执行一次扫描并自动对齐系统代理 |
| `sync_env_now` | 无 | `AppSnapshot` | `settings_commands.rs` | 立即按当前系统代理同步用户级环境变量 |
| `clear_env_vars` | 无 | `AppSnapshot` | `settings_commands.rs` | 清空用户级代理环境变量（含残留 `ALL_PROXY` 与小写项） |
| `export_profiles_dialog` | 无 | `string \| null` | `import_export.rs` | 弹出保存对话框并导出预设 JSON |
| `import_profiles_dialog` | 无 | `ImportResult \| null` | `import_export.rs` | 弹出文件选择框导入并合并预设 |
| `scan_vpns` | `includeConfigs: boolean` | `ScanReport` | `import_export.rs` | 扫描本地运行中代理端口（可选扫描客户端配置文件） |
| `import_discovered_profiles` | `profiles: ProxyProfile[]` | `ImportResult` | `import_export.rs` | 批量导入扫描到的 VPN 预设 |
| `quit_app` | 无 | `void` | `commands.rs` | 退出应用程序 |
| `get_update_state` | 无 | `UpdateState` | `updater/mod.rs` | 读取当前更新状态、进度与安装形态 |
| `check_for_update` | `manual: boolean` | `UpdateState` | `updater/mod.rs` | 检查 GitHub 最新正式版并在允许时后台下载校验 |
| `download_update_now` | 无 | `UpdateState` | `updater/mod.rs` | 手动下载并校验已发现的新版本安装包 |
| `install_downloaded_update` | 无 | `UpdateState` | `updater/mod.rs` | 复核 SHA-256 后按当前安装形态替换重启或打开安装包 |
| `skip_update_version` | `version: string \| null` | `UpdateState` | `updater/mod.rs` | 跳过或取消跳过指定版本提示 |
| `open_update_release_page` | `url?: string \| null` | `void` | `updater/mod.rs` | 使用默认浏览器打开受校验的本项目 GitHub Release 页面 |

### 4.2 后端主动推送事件

- `state-updated`（Payload：`AppSnapshot`）：后台巡检发现状态变化或托盘菜单触发切换后，通过 `publish_snapshot` 推送给前端刷新界面。
- `update-state-changed`（Payload：`UpdateState`）：更新检查、下载进度、校验完成、跳过状态变更或出错时实时推送给前端。
- `open-update-modal`（无 Payload）：点击系统托盘「发现新版本」菜单项时唤起主窗口并打开更新详情框。

---

## 5. 核心技术实现细节

### 5.1 并发锁与巡检防覆盖（`revision` 机制）

- 端口探测与进程枚举耗时较长，因此 `simple_mode.rs` 在**锁外**基于配置副本执行扫描，避免阻塞 UI 响应与托盘事件。
- 每次自动扫描开始前调用 `begin_scan()` 获取递增的 `revision` 票据；提交结果前持锁调用 `check_scan(ticket)` 核对当前仍处于 `UiMode::Simple` 且 `revision` 未失效。
- 任何用户手动操作（切换预设、改配置、切出简易模式、托盘操作）都会先调用 `invalidate_scans()` 递增 `revision`，确保在途的旧自动扫描结果被安全丢弃。

### 5.2 同内核软件级身份识别与图标缓存（`app_identity/`）

1. **进程树宿主回溯**：通过 `GetExtendedTcpTable` 获取监听端口对应的内核 PID 后，使用 Toolhelp 进程快照向上追溯父进程，找到真正的桌面客户端宿主（如共享 `FlClashCore.exe` 的不同客户端），同时阻断 `Arke`、`Listary` 等桌面启动器或文件夹管理工具防止误归属。
2. **多源品牌判定**：结合 PE 版本信息（`FileDescription` / `ProductName` / `CompanyName`）、宿主窗口标题以及跳过通用子目录后的安装目录名解析软件显示名与规范化 `appKey`。
3. **统一兼容匹配**：`identities_match` 以规范化路径 `appKey` 优先，同时兼容早期配置中的 `name:` 前缀标识；并在巡检时自动修复旧版误绑定的启动器预设。
4. **有界自刷新图标缓存（`cache.rs`）**：通过 `ExtractIconExW` / `SHGetFileInfoW` 提取真彩色图标并编码为 PNG Data URL（**绝不写入 `config.json`**）。缓存键绑定文件修改时间与大小（`(SystemTime, len)`），单表上限 **256 项**；文件不存在或提取失败仅缓存 **10 秒** 以便客户端安装/更新后自动重试恢复。

### 5.3 单轮扫描复用与端口占用判定

- 简易模式单轮巡检通过 `vpn_scanner::scan_vpns_with_owners` 在同一轮内完成「本地监听枚举 + 进程快照归属 + 预设批量探测」，同 PID 多端口不重复解析进程信息。
- 当预设已绑定 `appIdentity` 时，若目标端口被同端口的另一款软件进程占用，状态会被标记为 `occupiedByOther` 并附带 `occupiedByName`，在界面上给出明确的切换/关闭占用提示，而不是错误当作目标软件在线。

### 5.4 系统代理、环境变量与配置文件

- **系统代理（`proxy_win.rs`）**：Windows 写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 并调用 `InternetSetOptionW`；macOS 通过 `/usr/sbin/networksetup` 配置活跃网络服务的 Web/SecureWeb/SOCKS/AutoProxy 与旁路域；Linux 自动探测 GNOME `gsettings`（`org.gnome.system.proxy`）或 KDE `kioslaverc`（`kreadconfig6`/`kwriteconfig6` 与 `5` 版本）。
- **环境变量（`env_win.rs`）**：Windows 同步 `HKCU\Environment` 的 `HTTP_PROXY` / `HTTPS_PROXY` / `NO_PROXY`、清理 `ALL_PROXY` 及大小写重复变量并广播 `WM_SETTINGCHANGE`；macOS/Linux 生成 `~/.config/proxyswitch/proxy.env` 并向现有 Shell rc 文件幂等写入 `# >>> ProxySwitch >>>` source 块（macOS 同步调用 `launchctl setenv` / `unsetenv`）。
- **配置文件（`config_store.rs`）**：应用标识统一为 `com.proxyswitch.desktop`（首次启动若旧目录 `com.proxyswitch.app/config.json` 存在则自动复制迁移并保留原件备份），结构 `version` 当前为 `1`，使用临时文件写入后替换以保证原子性。

---

## 6. 本地开发、测试与打包

### 6.1 日常开发

```bat
npm install
npm run tauri dev
```

### 6.2 完整验证流水线

在已执行 `vcvars64.bat` 的命令行中运行：

```bat
npm run check:version
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
npm run test:ui
```

- `npm run check:version`：校验 `package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 与 `CHANGELOG.md` 顶部版本号完全一致。
- `cargo test --locked`：运行 Rust 后端 52 项单元测试（涵盖配置读写与旧配置默认字段兼容、环境变量映射、代理字符串解析、进程树/品牌识别、缓存重试、`revision` 并发状态机、模拟端口与协议探测、以及更新器版本/SHA-256/镜像/实时代理与资产映射等）。
- `npm run test:ui`：无头 SSR 渲染验证模式视图、`Topbar`、`SettingsModal` 与 `UpdateModal`，并断言前后端 23 个 IPC 命令名称一一对齐。

### 6.3 打包构建

- **仅构建独立版 `ProxySwitch.exe`**（不打包安装程序）：
  ```bat
  node_modules\.bin\tauri.cmd build --no-bundle
  ```
- **构建独立版 + NSIS 安装包**（默认已跳过 MSI）：
  ```bat
  npm run build:installer
  ```
  - 产物直接输出至 `releases/vX.Y.Z/`（`ProxySwitch.exe` 与 `ProxySwitch_setup.exe`，版本号读取自 `package.json`）。
  - 禁止在桌面创建或同步 `ProxySwitch` 文件夹（本地打包与同步 GitHub Release 均仅写入 `releases/vX.Y.Z/`）；仅在显式需要 MSI 时额外传入 `-IncludeMsi`。

---

## 7. 二次开发与发版规范

- **新增或修改 IPC 命令**：
  1. 在 `src-tauri/src/` 对应命令模块添加 `#[tauri::command]` 函数，并在状态写入前按需调用 `invalidate_scans()`。
  2. 在 `src-tauri/src/lib.rs` 的 `tauri::generate_handler![]` 中注册命令。
  3. 在 `src/api.ts` 与 `src/types.ts` 同步更新签名与类型。
  4. 更新 `scripts/test-ui.mjs` 中的命令数量或渲染断言并跑通验证。
- **修改样式层叠**：`src/styles.css` 严格按 `tokens.css` → `layout.css` → `modals.css` → `feedback-scan.css` → `simple-mode.css` 顺序导入，调整前请验证亮/暗主题显示。
- **版本发版**：遵循 [VERSIONING.md](../VERSIONING.md) 的三段式版本规范与 [CHANGELOG.md](../CHANGELOG.md) 记录格式。
