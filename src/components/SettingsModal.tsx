import { version } from "../../package.json";
import { useState } from "react";
import { ChevronDown, ChevronUp, Download, Power, RefreshCw, Trash2, Upload, X } from "lucide-react";
import type { AppSettings, AppSnapshot } from "../types";

interface SettingsModalProps {
  snapshot: AppSnapshot;
  onClose: () => void;
  onUpdateSettings: (settings: AppSettings) => Promise<void>;
  onSyncEnvNow: () => Promise<void>;
  onClearEnvVars: () => Promise<void>;
  onExport: () => Promise<void>;
  onImport: () => Promise<void>;
  onQuit: () => Promise<void>;
}

export function SettingsModal({
  snapshot,
  onClose,
  onUpdateSettings,
  onSyncEnvNow,
  onClearEnvVars,
  onExport,
  onImport,
  onQuit,
}: SettingsModalProps) {
  const { settings } = snapshot.config;
  const { systemState, envState } = snapshot;
  const [busy, setBusy] = useState(false);
  const [showRaw, setShowRaw] = useState(false);

  const patch = async (partial: Partial<AppSettings>) => {
    setBusy(true);
    try {
      await onUpdateSettings({ ...settings, ...partial });
    } finally {
      setBusy(false);
    }
  };

  const runAction = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-panel" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title">设置与配置备份</div>
          <button className="btn btn-ghost btn-icon" onClick={onClose}>
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">
          <div className="field">
            <label className="field-label">界面主题</label>
            <div className="segmented">
              {[
                { key: "system", label: "跟随系统" },
                { key: "light", label: "浅色模式" },
                { key: "dark", label: "深色模式" },
              ].map((opt) => (
                <button
                  key={opt.key}
                  type="button"
                  disabled={busy}
                  className={`segmented-btn ${
                    settings.theme === opt.key ? "active" : ""
                  }`}
                  onClick={() =>
                    patch({ theme: opt.key as AppSettings["theme"] })
                  }
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          <div className="settings-row">
            <div>
              <div className="settings-label">关闭主窗口时最小化到系统托盘</div>
              <div className="settings-hint">
                开启后点击右上角 × 会隐藏到托盘继续运行，方便随时右键快速切换
              </div>
            </div>
            <input
              type="checkbox"
              checked={settings.minimizeToTray}
              disabled={busy}
              onChange={(e) => patch({ minimizeToTray: e.target.checked })}
            />
          </div>

          <div className="settings-row">
            <div>
              <div className="settings-label">随 Windows 开机自启动</div>
              <div className="settings-hint">
                开机后自动静默启动并驻留系统托盘（不弹出主窗口）
              </div>
            </div>
            <input
              type="checkbox"
              checked={settings.autoStart}
              disabled={busy}
              onChange={(e) => patch({ autoStart: e.target.checked })}
            />
          </div>

          <div className="settings-row">
            <div>
              <div className="settings-label">自动同步 Windows 用户环境变量</div>
              <div className="settings-hint">
                同步 HTTP_PROXY / HTTPS_PROXY / NO_PROXY（自动清理残留 ALL_PROXY 与小写重复项）；外部 VPN 修改系统代理时自动跟随对齐，切回直连或 PAC 时自动清空。已打开的终端或 IDE（如 Antigravity）需重启后生效。
              </div>
            </div>
            <input
              type="checkbox"
              checked={settings.syncEnvVars}
              disabled={busy}
              onChange={(e) => patch({ syncEnvVars: e.target.checked })}
            />
          </div>

          <div className="field">
            <label className="field-label">用户环境变量快捷操作</label>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button
                className="btn"
                onClick={() => runAction(onSyncEnvNow)}
                disabled={busy}
              >
                <RefreshCw size={14} />
                立即同步到当前系统代理
              </button>
              <button
                className="btn btn-danger"
                onClick={() => runAction(onClearEnvVars)}
                disabled={busy || !envState.hasAnyProxyVar}
              >
                <Trash2 size={14} />
                一键清空代理环境变量
              </button>
            </div>
          </div>

          <div className="field">
            <label className="field-label">预设配置导入 / 导出 (JSON)</label>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button className="btn" onClick={onExport} disabled={busy}>
                <Upload size={14} />
                导出预设到文件
              </button>
              <button className="btn" onClick={onImport} disabled={busy}>
                <Download size={14} />
                从 JSON 文件导入
              </button>
            </div>
          </div>

          <div className="field">
            <button
              type="button"
              className="btn btn-ghost"
              style={{ justifyContent: "space-between", padding: "6px 8px" }}
              onClick={() => setShowRaw((v) => !v)}
            >
              <span>当前 Windows 注册表底层状态</span>
              {showRaw ? <ChevronUp size={15} /> : <ChevronDown size={15} />}
            </button>

            {showRaw && (
              <div className="raw-box mono">
                <div>ProxyEnable: {systemState.proxyEnable ? "1 (启用)" : "0 (关闭)"}</div>
                <div>ProxyServer: {systemState.proxyServer || "(空)"}</div>
                <div>ProxyOverride: {systemState.proxyOverride || "(空)"}</div>
                <div>AutoConfigURL: {systemState.autoConfigUrl || "(空)"}</div>
                <div className="raw-divider" />
                <div>HKCU\Environment 同步状态: {envState.inSync ? "一致" : "不一致"}</div>
                <div>HTTP_PROXY: {envState.httpProxy || "(空)"}</div>
                <div>HTTPS_PROXY: {envState.httpsProxy || "(空)"}</div>
                <div>ALL_PROXY: {envState.allProxy || "(空)"}</div>
                <div>NO_PROXY: {envState.noProxy || "(空)"}</div>
              </div>
            )}
          </div>
        </div>

        <div className="modal-footer" style={{ justifyContent: "space-between" }}>
          <button className="btn btn-danger" onClick={onQuit}>
            <Power size={14} />
            彻底退出软件
          </button>
          <span style={{ color: "var(--text-muted)", fontSize: 12, textAlign: "center" }}>
            ProxySwitch v{version} · {version === "0.2.0" ? "本版" : "v0.2.0"}优化由 ChatGPT 完成
          </span>
          <button className="btn btn-primary" onClick={onClose}>
            完成
          </button>
        </div>
      </div>
    </div>
  );
}
