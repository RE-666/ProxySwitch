import { version } from "../../package.json";
import { useEffect, useState } from "react";
import {
  ArrowUpCircle,
  ChevronDown,
  ChevronUp,
  Download,
  Power,
  RefreshCw,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import type { AppSettings, AppSnapshot, UpdateState } from "../types";

interface SettingsModalProps {
  snapshot: AppSnapshot;
  updateState?: UpdateState | null;
  onClose: () => void;
  onUpdateSettings: (settings: AppSettings) => Promise<void>;
  onSyncEnvNow: () => Promise<void>;
  onClearEnvVars: () => Promise<void>;
  onExport: () => Promise<void>;
  onImport: () => Promise<void>;
  onCheckForUpdate?: () => Promise<void>;
  onOpenUpdateModal?: () => void;
  onClearSkippedUpdate?: () => Promise<void>;
  onQuit: () => Promise<void>;
}

export function SettingsModal({
  snapshot,
  updateState,
  onClose,
  onUpdateSettings,
  onSyncEnvNow,
  onClearEnvVars,
  onExport,
  onImport,
  onCheckForUpdate,
  onOpenUpdateModal,
  onClearSkippedUpdate,
  onQuit,
}: SettingsModalProps) {
  const { settings } = snapshot.config;
  const { systemState, envState } = snapshot;
  const [busy, setBusy] = useState(false);
  const [showRaw, setShowRaw] = useState(false);
  const [mirrorDraft, setMirrorDraft] = useState(settings.updateMirrorUrl ?? "");

  useEffect(() => {
    setMirrorDraft(settings.updateMirrorUrl ?? "");
  }, [settings.updateMirrorUrl]);

  const updateStatusText = (() => {
    if (!updateState) return `当前版本 v${version}`;
    switch (updateState.phase) {
      case "checking":
        return "正在检查 GitHub 最新版本...";
      case "upToDate":
        return `已是最新版本 v${updateState.currentVersion}`;
      case "available":
        return updateState.skipped
          ? `已跳过 v${updateState.latestVersion ?? ""}`
          : `发现新版本 v${updateState.latestVersion ?? ""}`;
      case "downloading": {
        const pct =
          updateState.totalBytes && updateState.totalBytes > 0
            ? Math.round((updateState.downloadedBytes / updateState.totalBytes) * 100)
            : null;
        return pct !== null
          ? `正在下载 v${updateState.latestVersion ?? ""}（${pct}%）`
          : `正在下载 v${updateState.latestVersion ?? ""}...`;
      }
      case "ready":
        return updateState.skipped
          ? `已跳过 v${updateState.latestVersion ?? ""}（包已就绪）`
          : `v${updateState.latestVersion ?? ""} 已下载并校验通过`;
      case "applying":
        return "正在应用更新...";
      case "error":
        return updateState.error ? `检查/下载失败：${updateState.error}` : "检查更新失败";
      case "idle":
      default:
        return `当前版本 v${updateState.currentVersion}`;
    }
  })();

  const hasActionableUpdate =
    !!updateState &&
    (updateState.phase === "ready" ||
      updateState.phase === "downloading" ||
      updateState.phase === "available");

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
            <label className="field-label">软件更新（GitHub Releases）</label>
            <div className="settings-row">
              <div>
                <div className="settings-label">自动检查并后台下载更新</div>
                <div className="settings-hint">
                  启动 5 秒后及每 6 小时检查一次正式版，校验 SHA-256 后提示重启更新
                </div>
              </div>
              <input
                type="checkbox"
                checked={settings.autoUpdate ?? true}
                disabled={busy}
                onChange={(e) => patch({ autoUpdate: e.target.checked })}
              />
            </div>

            <div className="settings-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 8 }}>
              <div>
                <div className="settings-label">自定义 GitHub 下载镜像前缀（可选）</div>
                <div className="settings-hint">
                  默认留空直连官方（自动跟随当前系统代理）；填写后会前置到下载链接并优先从官方校验哈希
                </div>
              </div>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="input mono"
                  style={{ flex: 1, fontSize: 12.5 }}
                  value={mirrorDraft}
                  placeholder="例如：https://ghproxy.example.com/"
                  disabled={busy}
                  onChange={(e) => setMirrorDraft(e.target.value)}
                />
                <button
                  type="button"
                  className="btn"
                  disabled={busy || mirrorDraft.trim() === (settings.updateMirrorUrl ?? "").trim()}
                  onClick={() => patch({ updateMirrorUrl: mirrorDraft })}
                >
                  保存镜像
                </button>
              </div>
            </div>

            <div className="settings-row" style={{ flexWrap: "wrap", gap: 10 }}>
              <div className="settings-hint" style={{ flex: 1, minWidth: 180, marginTop: 0 }}>
                {updateStatusText}
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button
                  type="button"
                  className="btn"
                  disabled={busy || updateState?.phase === "checking" || updateState?.phase === "downloading"}
                  onClick={() => (onCheckForUpdate ? runAction(onCheckForUpdate) : undefined)}
                >
                  <RefreshCw size={14} className={updateState?.phase === "checking" ? "spin" : ""} />
                  立即检查更新
                </button>
                {hasActionableUpdate && onOpenUpdateModal && (
                  <button
                    type="button"
                    className="btn btn-primary"
                    disabled={busy}
                    onClick={() => {
                      onClose();
                      onOpenUpdateModal();
                    }}
                  >
                    <ArrowUpCircle size={14} />
                    查看并更新
                  </button>
                )}
                {settings.skippedUpdateVersion && onClearSkippedUpdate && (
                  <button
                    type="button"
                    className="btn btn-ghost"
                    disabled={busy}
                    onClick={() => runAction(onClearSkippedUpdate)}
                  >
                    取消跳过
                  </button>
                )}
              </div>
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
