import { AlertTriangle, Terminal, Trash2 } from "lucide-react";
import type { AppSnapshot, UiMode } from "../types";

interface ModeSwitcherProps {
  uiMode: UiMode;
  busy: boolean;
  onSwitch: (mode: UiMode) => void;
}

export function ModeSwitcher({ uiMode, busy, onSwitch }: ModeSwitcherProps) {
  return (
    <div className="segmented mode-switcher" role="group" aria-label="界面模式切换">
      <button
        type="button"
        disabled={busy}
        className={`segmented-btn ${uiMode === "simple" ? "active" : ""}`}
        onClick={() => {
          if (uiMode !== "simple") onSwitch("simple");
        }}
        title="自动检测运行中的 VPN 并同步系统代理与环境变量"
      >
        简易模式
      </button>
      <button
        type="button"
        disabled={busy}
        className={`segmented-btn ${uiMode === "standard" ? "active" : ""}`}
        onClick={() => {
          if (uiMode !== "standard") onSwitch("standard");
        }}
        title="手动管理全部预设、PAC 脚本与高级代理规则"
      >
        标准模式
      </button>
    </div>
  );
}

interface EnvStatusStripProps {
  snapshot: AppSnapshot;
  busy: boolean;
  onToggleEnvSync: (enabled: boolean) => void;
  onSyncEnvNow: () => void;
  onClearEnvVars: () => void;
}

export function EnvStatusStrip({
  snapshot,
  busy,
  onToggleEnvSync,
  onSyncEnvNow,
  onClearEnvVars,
}: EnvStatusStripProps) {
  const { envState } = snapshot;
  const { syncEnvVars } = snapshot.config.settings;

  let envSummary = "未设置代理环境变量";
  if (envState.httpProxy || envState.httpsProxy) {
    if (envState.httpProxy && envState.httpsProxy && envState.httpProxy === envState.httpsProxy) {
      envSummary = `用户环境变量：${envState.httpProxy}`;
    } else {
      const parts: string[] = [];
      if (envState.httpProxy) parts.push(`HTTP=${envState.httpProxy}`);
      if (envState.httpsProxy) parts.push(`HTTPS=${envState.httpsProxy}`);
      envSummary = `用户环境变量：${parts.join(" · ")}`;
    }
  } else if (envState.allProxy) {
    envSummary = `用户环境变量仅残留 ALL_PROXY=${envState.allProxy}`;
  } else if (envState.noProxy) {
    envSummary = "用户环境变量仅残留 NO_PROXY";
  }

  const envMismatchDetail = (() => {
    const items: string[] = [];
    if (envState.httpProxy) items.push(`HTTP_PROXY=${envState.httpProxy}`);
    if (envState.httpsProxy && envState.httpsProxy !== envState.httpProxy) {
      items.push(`HTTPS_PROXY=${envState.httpsProxy}`);
    }
    if (envState.allProxy) items.push(`ALL_PROXY=${envState.allProxy}`);
    if (envState.hasLowercaseDuplicates) items.push("含小写重复变量");
    return items.length > 0 ? items.join("，") : "当前为空";
  })();

  return (
    <>
      <div className="env-strip">
        <div className="env-strip-left">
          <Terminal size={14} style={{ flexShrink: 0, color: "var(--text-muted)" }} />
          <span className="mono" style={{ overflow: "hidden", textOverflow: "ellipsis" }}>
            {envSummary}
          </span>
          {envState.allProxy && (envState.httpProxy || envState.httpsProxy) && (
            <span className="badge badge-amber">含残留 ALL_PROXY</span>
          )}
        </div>
        <div className="env-strip-actions">
          <label
            className="env-toggle-pill"
            title="开启后自动同步 HTTP_PROXY / HTTPS_PROXY / NO_PROXY，并自动清理 ALL_PROXY"
          >
            <input
              type="checkbox"
              checked={syncEnvVars}
              disabled={busy}
              onChange={(e) => onToggleEnvSync(e.target.checked)}
            />
            <span>自动同步环境变量</span>
          </label>
          {envState.hasAnyProxyVar && (
            <button
              className="btn btn-ghost"
              style={{ padding: "4px 8px", fontSize: 12 }}
              onClick={onClearEnvVars}
              disabled={busy}
              title="清空用户级 HTTP_PROXY / HTTPS_PROXY / ALL_PROXY / NO_PROXY"
            >
              <Trash2 size={13} />
              清空环境变量
            </button>
          )}
        </div>
      </div>

      {!envState.inSync && (
        <div className="alert-banner warning">
          <div className="alert-text">
            <AlertTriangle size={16} style={{ flexShrink: 0 }} />
            <span>
              检测到 Windows 用户环境变量（<span className="mono">{envMismatchDetail}</span>
              ）与当前系统代理不一致，CLI / Antigravity 等工具可能连错端口。
            </span>
          </div>
          <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
            <button className="btn btn-amber" onClick={onSyncEnvNow} disabled={busy}>
              立即同步
            </button>
            {envState.hasAnyProxyVar && (
              <button className="btn" onClick={onClearEnvVars} disabled={busy}>
                清空
              </button>
            )}
          </div>
        </div>
      )}
    </>
  );
}
