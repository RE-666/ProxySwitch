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
  assert.equal(commands.length, 17);
  console.log("OK: settings, simple mode, standard mode, protocol labels, 17 IPC bindings");
} finally {
  await ui.close();
}
