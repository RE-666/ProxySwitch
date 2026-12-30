# ProxySwitch 更新记录

## [0.4.0] 2026-12-30

- **新增双进程低内存架构 `ProxySwitch-Lite`（保留现有高内存常驻 Tauri 版 `ProxySwitch`）**：
  - 工程重构为 Cargo Workspace：抽离共享核心库 `crates/proxyswitch-core`（零 Tauri/WebView 依赖），同时驱动 `src-lite/`（`ProxySwitch-Lite.exe`）与 `src-tauri/`（`ProxySwitch.exe`），共用同一套 React 19 + CSS 前端（`src/`）、配置文件（`config.json` 版本 `1`）、跨版本单实例互斥锁与开机自启项。
  - `ProxySwitch-Lite.exe` 采用**单 exe 双角色**设计：默认以纯 Rust 托盘守护进程运行（Windows 下使用原生 Win32 消息窗口，不初始化 `tao`/`wry`/WebView2）；点击托盘或二次启动时通过 `stdin`/`stdout` 带帧前缀 JSON-RPC 管道拉起自身 `--ui-window` 子进程渲染内嵌 `dist/`（零 TCP 端口占用、零外部攻击面）；关闭窗口（最小化到托盘）时立即退出 `--ui-window` 子进程并由操作系统 100% 回收 WebView2 进程树与内存。
  - 自动更新器支持按形态标识（`AppEdition::Classic` / `AppEdition::Lite`）在同一 GitHub Release 中分别匹配 `ProxySwitch` 与 `ProxySwitch-Lite` 产物。
- **同步合入后台扫描防本地 OAuth 回调误杀修复**（两版共同生效）：
  - 引入两阶段精准扫描门禁（`should_probe_listener`），保留只读端口归属识别，主动探测前排除已知非代理桌面/AI/CLI/浏览器/IDE 进程（如 `Gemini`、`codex`、`claude`、`antigravity` 等）并要求正向代理特征。
  - 收紧 HTTP 代理探测判定（拒绝 OAuth / `state param` / 重定向 / Web 响应，且在非 SOCKS5 非已知 HTTP 代理工具场景下要求 `GET /` 返回有效非 Web 响应）。
  - 启动加载 `config.json` 时自动清理未激活且绑定到已知非代理应用的误判预设，不影响真实 VPN 与用户手动预设。
- **隔离对比基准支持**：新增 `PROXYSWITCH_CONFIG_DIR` 与 `PROXYSWITCH_INSTANCE_KEY` 环境变量覆盖，并新增 `scripts/bench-memory.ps1` 用于同机隔离内存对比测试。

## [0.3.1] 2026-12-21

- 将界面、系统托盘菜单、错误提示、测试断言及文档中的「傻瓜模式」统一更名为「简易模式」。
- 内部枚举与字段（`UiMode::Simple` / `"simple"` / `SimpleModeView`）及配置结构版本 1 保持不变，完全兼容旧版配置与 IPC 契约。

## [0.3.0] 2026-12-21

- 新增自研跨平台 GitHub Releases 自动更新系统（`src-tauri/src/updater/`），免签名密钥，自动检查正式稳定版（忽略草稿与预发布版）：启动 5 秒后检查一次，之后每 6 小时自动复查，并在后台下载、校验 `SHA256SUMS.txt` 后提示用户确认更新。
- 实时读取系统代理（忽略启动时的旧环境变量），支持 GitHub API 限流/不可达时自动回退至 `/releases/latest` 跳转解析；设置中新增可选的「自定义 GitHub 下载镜像前缀」（默认留空直连官方），哈希清单仍优先从官方 GitHub 拉取。启动直连检查失败后，首次切入代理会自动补查一次。
- 按平台与安装形态智能应用更新：Windows 便携版原地备份（`.bak`）替换并自动重启（失败自动回滚）、NSIS 安装版校验后拉起安装程序；Linux AppImage 原地替换并重启、`.deb` 保存至下载目录并提示 `sudo apt install`；macOS 校验后打开 `.dmg` 并提示无签名解锁命令。
- 界面与托盘集成：设置弹窗新增「软件更新（GitHub Releases）」专区（自动更新开关、镜像前缀、手动检查与取消跳过）；顶栏右侧与系统托盘按需显示更新入口（不改变居中模式切换器位置）；新增 `UpdateModal` 展示版本差异、下载进度、SHA-256 校验结果、更新日志与跳过操作。
- 兼容配置结构版本 1：新增 `autoUpdate`（默认 `true`）、`updateMirrorUrl`（默认空）、`skippedUpdateVersion`（可选）均使用 `serde(default)`，旧版配置无感加载并保留回退兼容性。
- 三端 CI（`.github/workflows/release.yml`）Linux 构建依赖补充 `libssl-dev pkg-config`；Rust 依赖新增 `reqwest`（`native-tls` + `json` + `socks`）与 `sha2`。

## [0.2.1] 2026-12-18

- 提取共享三段式顶栏（`Topbar`），将「傻瓜模式 / 标准模式」切换按钮固定在顶栏水平与垂直正中，消除模式切换与窗口缩放时的按钮位移与换行。
- 将标准模式中的「扫描 VPN」「捕获当前配置」「新建预设」整合至「网络预设方案」操作栏，顶栏右侧统一保留「立即检测 / 刷新」与「设置」。
- 调整默认打包策略：默认不再打包 MSI 安装包（仅在显式指定 `-IncludeMsi` 时构建 MSI）；本次本地交付仅构建独立版 `ProxySwitch.exe`，配置结构沿用版本 1。

## [0.2.0] 2026-12-18

本次优化由 OpenAI ChatGPT（Codex）完成，基于原有 ProxySwitch 0.1.0。保留原软件的发布者、应用标识和配置格式。

- 修复退出傻瓜模式后旧巡检可能覆盖直连选择的问题。托盘操作、切换预设和设置变更会使旧巡检失效。
- 合并同轮监听、进程和预设端口检测，复用端口归属与预设状态。保留同内核不同软件的区分、占用提示和旧预设修复。
- 按文件修改时间和大小刷新图标与 PE 信息。失败后十秒可重试，每个缓存最多 256 项。
- 拆分 Rust 模块、React 状态与操作、样式表。统一刷新、软件身份判断、回环判断和端点标签。
- 增加项目导航、发版检查和可选清理命令。配置结构仍为版本 1，安装目录与用户配置路径沿用旧版。

## [0.1.0] 原始基线

从原始工程清单确定版本号。baseline-0.1.0 是本次建立的本地源码快照，不推断历史发布日期或作者。
