# ProxySwitch 项目导航

Windows / macOS / Linux · Tauri 2 / Rust · React 19 / TypeScript / Vite（云端多平台打包见 `.github/workflows/release.yml`）。项目概览见 [README.md](README.md)，完整开发与架构文档见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)，版本规范见 [VERSIONING.md](VERSIONING.md)，更新记录见 [CHANGELOG.md](CHANGELOG.md)，发版验证记录归档在 `releases/vX.Y.Z/VERIFICATION.md`（例如 `releases/v0.2.0/VERIFICATION.md`）。先按任务定位文件，再读取相关测试。

## 修改位置

下列 Rust 路径相对于 src-tauri/src/。

| 需求 | 主要入口 |
| --- | --- |
| 启动、单实例、关窗行为、23 个命令注册 | main.rs、lib.rs |
| 内存配置、巡检失效、模式确认 | state.rs |
| 构建快照、手动切换、发布托盘与 UI 更新 | runtime.rs |
| 巡检定时与唤醒后读取模式 | poller.rs |
| 自动选择、端口复用、修复旧启动器绑定 | simple_mode.rs、simple_mode_tests.rs |
| CRUD、系统捕获、手动端口检查 | commands.rs |
| 模式、环境变量与偏好设置 | settings_commands.rs |
| 导入、导出、手动发现 VPN | import_export.rs |
| 系统代理及 PAC、分协议解析、回环判定 | proxy_win.rs |
| 用户环境变量与广播、自启动 | env_win.rs、autostart.rs |
| 配置读写、校验与导入合并 | config_store.rs |
| 数据类型、端点显示 | models.rs |
| 端口连接、占用与软件归属 | port_check.rs |
| 托盘图标和菜单、点击处理 | tray.rs、tray_actions.rs |
| 软件键、旧 name: 兼容匹配、识别流程 | app_identity/mod.rs |
| 进程快照、父进程查找、启动器排除 | app_identity/process_tree.rs、process_rules.rs、process_tree_tests.rs |
| PE 版本、窗口标题、品牌判断 | app_identity/metadata.rs、brand.rs |
| 图标、缓存过期与失败重试 | app_identity/icon.rs、cache.rs |
| 同轮监听端口和 PID 归属 | vpn_scanner/mod.rs、listeners.rs |
| 协议探测与配置扫描 | vpn_scanner/probe.rs、config_files.rs |
| 结果合并、去重、生成预设 | vpn_scanner/assemble.rs、profiles.rs |
| GitHub Releases 自动更新、SHA-256 校验、镜像与平台应用 | updater/mod.rs、version.rs、network.rs、install.rs |

前端以 src/ 为起点。

- App.tsx 管布局和弹窗。components/Topbar.tsx 管共享三段式顶栏与居中的模式切换器。hooks/useProxySwitch.ts 管订阅、主题、搜索、发现和提示队列。hooks/useProxyActions.ts 管命令调用和反馈。
- api.ts 与 types.ts 对应后端命令和数据结构。协议名称由 protocolLabel 给出。
- components/StatusHero.tsx、SimpleModeView.tsx 和 EnvStatusStrip.tsx 展示两种模式与环境变量状态。
- ProfileCard.tsx、ProfileModal.tsx、ScanVpnModal.tsx 管预设和发现。SettingsModal.tsx 显示版本与更新设置，UpdateModal.tsx 管更新确认与进度，AppIconBadge.tsx 和 Toast.tsx 显示图标与提示。
- styles.css 按原顺序导入 styles/ 下 tokens、layout、modals、feedback-scan、simple-mode 五个样式表，调整层叠顺序前复测主题。

## 运行约束

- SystemProxyState、EnvProxyState 和 ActiveProxyOwner 汇入 AppSnapshot。状态变更调用 publish_snapshot，托盘和 React 接收同一份快照。
- 耗时扫描在锁外操作配置副本。提交前锁内核对模式和 revision，持锁完成系统写入。新增手动写入路径先调用 invalidate_scans。
- 同轮只枚举一次监听和进程，只对最终预设批量探测一次。端口号或内核名相同不能视为同一个软件。图标不写入 config.json。
- 保留直连、手动、分协议和 PAC。修改设置后核查环境变量同步开关及新启动终端的继承行为。
- 自动模式启动时可能改写系统代理。常规验证使用测试与构建命令。真实切换在隔离环境验证。

## 构建

在 Visual Studio x64 开发者命令提示符中进入工程根目录。普通 cmd 可先执行下方第一行。已安装依赖时可以跳过 npm ci。

```bat
call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
npm ci
npm run check:version
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
npm run test:ui
npm run build:installer
```

- 受限环境若 rustdoc 无法生成临时文件，用 cargo test --locked --lib --bins --manifest-path src-tauri/Cargo.toml 单独验证单元测试，并在记录中注明文档测试状态。
- 打包配置见 src-tauri/tauri.conf.json、src-tauri/installer/nsis-hooks.nsh、scripts/build-installer.ps1。默认直接输出至 releases/vX.Y.Z/ProxySwitch.exe 与 releases/vX.Y.Z/ProxySwitch_setup.exe（NSIS，版本号读取自 package.json）；默认不打包 MSI，仅在显式传入 -IncludeMsi 时额外构建。
- 禁止在用户桌面创建或同步 ProxySwitch 文件夹（无论是本地打包还是拉取 GitHub Release 同步本机）：产物仅归档至 releases/vX.Y.Z/，本机升级时仅更新桌面快捷方式 ProxySwitch.lnk 与开机自启指向，不再向桌面复制任何安装包文件夹。
- npm run clean:rust 仅在确认不再需要当前副本编译缓存时执行。上一版本 releases/vX.Y.Z 目录应保留到升级验证完成。
