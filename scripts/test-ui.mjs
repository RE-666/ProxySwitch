// Render fixtures only. No WebView, Windows registry, proxy or network changes.
import { strict as assert } from "node:assert";
import { readFileSync } from "node:fs";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";

const read = path => readFileSync(new URL("../" + path, import.meta.url), "utf8");
const ui = await createServer({
  configFile: false, appType: "custom", esbuild: { jsx: "automatic" },
  server: { middlewareMode: true, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
try {
  const settings = { uiMode: "simple", theme: "system", pollIntervalSecs: 3, syncEnvVars: true };
  const snapshot = {
    config: { settings, profiles: [] }, matchedProfileId: null, activeProxyOwner: null,
    systemState: { effectiveMode: "direct", proxyServer: "" },
    envState: { inSync: true }, portStatuses: [], runningVpns: [],
  };
  async function render(name) {
    const components = await ui.ssrLoadModule("/src/components/" + name + ".tsx");
    return renderToStaticMarkup(createElement(components[name], { snapshot, busy: false }));
  }
  const modal = await render("SettingsModal");
  assert(modal.includes("ProxySwitch v" + JSON.parse(read("package.json")).version));
  assert(modal.includes("ChatGPT"));
  assert(modal.includes("软件更新") && modal.includes("立即检查更新"));
  const { Topbar } = await ui.ssrLoadModule("/src/components/Topbar.tsx");
  const simpleTopbar = renderToStaticMarkup(createElement(Topbar, {
    uiMode: "simple", busy: false, onSwitchUiMode: () => {}, onRefreshOrReconcile: () => {}, onOpenSettings: () => {},
  }));
  assert(simpleTopbar.includes("topbar-center") && simpleTopbar.includes("mode-switcher"));
  assert(simpleTopbar.includes("傻瓜模式") && simpleTopbar.includes("标准模式"));
  assert(simpleTopbar.includes("立即检测") && simpleTopbar.includes("设置"));
  assert(!simpleTopbar.includes("新建预设"));
  const standardTopbar = renderToStaticMarkup(createElement(Topbar, {
    uiMode: "standard", busy: false, onSwitchUiMode: () => {}, onRefreshOrReconcile: () => {}, onOpenSettings: () => {},
  }));
  assert(standardTopbar.includes("topbar-center") && standardTopbar.includes("mode-switcher"));
  assert(standardTopbar.includes("傻瓜模式") && standardTopbar.includes("标准模式"));
  assert(standardTopbar.includes("刷新") && standardTopbar.includes("设置"));
  assert(!standardTopbar.includes("新建预设") && !standardTopbar.includes("扫描 VPN"));
  const readyUpdate = {
    phase: "ready",
    currentVersion: "0.2.1",
    latestVersion: "0.3.0",
    releaseUrl: "https://github.com/RE-666/ProxySwitch/releases/tag/v0.3.0",
    releaseNotes: "新增自动更新",
    assetName: "ProxySwitch.exe",
    installKind: "windowsPortable",
    downloadedBytes: 1024,
    totalBytes: 1024,
    downloadedPath: "C:/tmp/ProxySwitch.exe",
    sha256Verified: true,
    sha256: "a".repeat(64),
    sha256FromMirror: false,
    usedMirror: false,
    skipped: false,
  };
  const updateTopbar = renderToStaticMarkup(createElement(Topbar, {
    uiMode: "simple", busy: false, updateState: readyUpdate,
    onSwitchUiMode: () => {}, onRefreshOrReconcile: () => {}, onOpenSettings: () => {}, onOpenUpdateModal: () => {},
  }));
  assert(updateTopbar.includes("update-pill") && updateTopbar.includes("v0.3.0 可更新"));
  assert(updateTopbar.includes("topbar-center") && updateTopbar.includes("mode-switcher"));
  const { UpdateModal } = await ui.ssrLoadModule("/src/components/UpdateModal.tsx");
  const updateModal = renderToStaticMarkup(createElement(UpdateModal, {
    updateState: readyUpdate,
    onClose: () => {}, onCheckNow: async () => {}, onDownloadNow: async () => {},
    onInstallNow: async () => {}, onSkipVersion: async () => {}, onClearSkip: async () => {},
    onOpenReleasePage: async () => {},
  }));
  assert(updateModal.includes("v0.3.0") && updateModal.includes("立即重启更新") && updateModal.includes("SHA-256 校验通过"));
  assert((await render("SimpleModeView")).includes("已自动直连"));
  settings.uiMode = "standard";
  assert((await render("StatusHero")).includes("未开启系统代理"));
  const { protocolLabel } = await ui.ssrLoadModule("/src/types.ts");
  assert.equal(protocolLabel("httpAndSocks"), "HTTP + SOCKS");
  assert.equal(protocolLabel("httpAndSocks", "scan"), "HTTP + SOCKS5");
  const commands = [...read("src/api.ts").matchAll(/invoke\("(\w+)"/g)].map(m => m[1]).sort();
  const handlers = read("src-tauri/src/lib.rs").split("generate_handler![")[1].split("]")[0];
  const registered = [...handlers.matchAll(/::(\w+)/g)].map(m => m[1]).sort();
  assert.deepEqual(registered, commands);
  assert.equal(commands.length, 23);
  console.log("OK: settings, update UI, simple mode, standard mode, protocol labels, 23 IPC bindings");
} finally {
  await ui.close();
}
