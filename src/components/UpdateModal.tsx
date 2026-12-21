import { useState } from "react";
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  RefreshCw,
  ShieldCheck,
  X,
} from "lucide-react";
import type { InstallKind, UpdateState } from "../types";

interface UpdateModalProps {
  updateState: UpdateState;
  onClose: () => void;
  onCheckNow: () => Promise<void>;
  onDownloadNow: () => Promise<void>;
  onInstallNow: () => Promise<void>;
  onSkipVersion: (version: string) => Promise<void>;
  onClearSkip: () => Promise<void>;
  onOpenReleasePage: (url?: string) => Promise<void>;
}

function installKindLabel(kind: InstallKind): string {
  switch (kind) {
    case "windowsPortable":
      return "Windows 便携版（原地备份替换并重启）";
    case "windowsNsis":
      return "Windows 安装版（校验后拉起 NSIS 安装程序）";
    case "macosDmg":
      return "macOS 安装镜像（校验后打开 DMG）";
    case "linuxAppImage":
      return "Linux AppImage（原地替换并重启）";
    case "linuxDeb":
      return "Linux DEB 包（校验后保存至下载目录）";
    case "manualOnly":
      return "手动下载（请前往 GitHub Release）";
  }
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function formatPublishedAt(raw?: string | null): string | null {
  if (!raw) return null;
  const date = new Date(raw);
  if (Number.isNaN(date.getTime())) return raw;
  return date.toLocaleString("zh-CN", { hour12: false });
}

export function UpdateModal({
  updateState,
  onClose,
  onCheckNow,
  onDownloadNow,
  onInstallNow,
  onSkipVersion,
  onClearSkip,
  onOpenReleasePage,
}: UpdateModalProps) {
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
    } finally {
      setBusy(false);
    }
  };

  const handleCopyHint = async () => {
    if (!updateState.actionHint) return;
    try {
      await navigator.clipboard.writeText(updateState.actionHint);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Ignore clipboard failures in restricted environments
    }
  };

  const pct =
    updateState.totalBytes && updateState.totalBytes > 0
      ? Math.min(100, Math.round((updateState.downloadedBytes / updateState.totalBytes) * 100))
      : null;
  const isRestartInstall =
    updateState.installKind === "windowsPortable" ||
    updateState.installKind === "linuxAppImage";
  const publishedText = formatPublishedAt(updateState.publishedAt);
  const latest = updateState.latestVersion;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-panel" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title">
            {latest ? `发现新版本 v${latest}` : "软件更新"}
          </div>
          <button className="btn btn-ghost btn-icon" onClick={onClose} title="关闭">
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">
          <div className="update-summary-card">
            <div className="update-version-row">
              <span className="badge badge-slate mono">v{updateState.currentVersion}</span>
              <span className="update-arrow">→</span>
              <span className="badge badge-emerald mono">
                {latest ? `v${latest}` : "检查中"}
              </span>
              {updateState.skipped && (
                <span className="badge badge-amber">已跳过此版本</span>
              )}
            </div>
            <div className="settings-hint">
              安装形态：{installKindLabel(updateState.installKind)}
            </div>
            {publishedText && (
              <div className="settings-hint">发布时间：{publishedText}</div>
            )}
            {updateState.assetName && (
              <div className="settings-hint mono">目标包：{updateState.assetName}</div>
            )}
          </div>

          {updateState.phase === "downloading" && (
            <div className="update-status-box">
              <div className="update-progress-meta">
                <span>正在后台下载并计算 SHA-256...</span>
                <span className="mono">
                  {formatBytes(updateState.downloadedBytes)}
                  {updateState.totalBytes ? ` / ${formatBytes(updateState.totalBytes)}` : ""}
                  {pct !== null ? ` (${pct}%)` : ""}
                </span>
              </div>
              <div className="update-progress-track">
                <div
                  className="update-progress-fill"
                  style={{ width: `${pct ?? 18}%` }}
                />
              </div>
            </div>
          )}

          {updateState.phase === "ready" && updateState.sha256Verified && (
            <div className="update-verified-box">
              <ShieldCheck size={16} style={{ flexShrink: 0 }} />
              <div style={{ minWidth: 0 }}>
                <div style={{ fontWeight: 600 }}>
                  SHA-256 校验通过{updateState.usedMirror ? "（通过镜像下载）" : ""}
                </div>
                <div className="mono update-sha-text">
                  {updateState.sha256}
                  {updateState.sha256FromMirror ? "（校验清单来自镜像）" : ""}
                </div>
              </div>
            </div>
          )}

          {updateState.phase === "applying" && (
            <div className="update-status-box">
              <div className="update-progress-meta">
                <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                  <RefreshCw size={14} className="spin" />
                  正在应用更新并准备退出...
                </span>
              </div>
            </div>
          )}

          {updateState.phase === "upToDate" && (
            <div className="update-verified-box">
              <CheckCircle2 size={16} style={{ flexShrink: 0 }} />
              <span>当前已经是最新版本 v{updateState.currentVersion}。</span>
            </div>
          )}

          {updateState.phase === "error" && updateState.error && (
            <div className="alert-banner warning">
              <div className="alert-text">
                <AlertTriangle size={16} style={{ flexShrink: 0 }} />
                <span>{updateState.error}</span>
              </div>
            </div>
          )}

          {updateState.actionHint && (
            <div className="update-hint-box">
              <div className="update-hint-text">{updateState.actionHint}</div>
              <button
                type="button"
                className="btn"
                style={{ alignSelf: "flex-start", padding: "5px 10px", fontSize: 12 }}
                onClick={handleCopyHint}
              >
                {copied ? <Check size={13} /> : <Copy size={13} />}
                {copied ? "已复制提示命令" : "复制提示"}
              </button>
            </div>
          )}

          {updateState.releaseNotes && (
            <div className="field">
              <label className="field-label">更新内容</label>
              <div className="update-notes-box">{updateState.releaseNotes}</div>
            </div>
          )}
        </div>

        <div className="modal-footer" style={{ justifyContent: "space-between", flexWrap: "wrap" }}>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-ghost"
              disabled={busy}
              onClick={() => run(() => onOpenReleasePage(updateState.releaseUrl ?? undefined))}
            >
              <ExternalLink size={14} />
              前往 GitHub
            </button>
            {latest && !updateState.skipped && updateState.phase !== "upToDate" && (
              <button
                type="button"
                className="btn btn-ghost"
                disabled={busy}
                onClick={() => run(() => onSkipVersion(latest))}
              >
                跳过此版本
              </button>
            )}
            {updateState.skipped && (
              <button
                type="button"
                className="btn btn-ghost"
                disabled={busy}
                onClick={() => run(onClearSkip)}
              >
                取消跳过
              </button>
            )}
          </div>

          <div style={{ display: "flex", gap: 8 }}>
            <button type="button" className="btn" disabled={busy} onClick={onClose}>
              稍后
            </button>
            {updateState.phase === "ready" ? (
              <button
                type="button"
                className="btn btn-primary"
                disabled={busy}
                onClick={() => run(onInstallNow)}
              >
                <Download size={14} />
                {isRestartInstall ? "立即重启更新" : "打开安装包"}
              </button>
            ) : updateState.phase === "available" && updateState.installKind !== "manualOnly" ? (
              <button
                type="button"
                className="btn btn-primary"
                disabled={busy}
                onClick={() => run(onDownloadNow)}
              >
                <Download size={14} />
                立即下载更新
              </button>
            ) : updateState.phase === "error" || updateState.phase === "idle" || updateState.phase === "upToDate" ? (
              <button
                type="button"
                className="btn btn-primary"
                disabled={busy}
                onClick={() => run(onCheckNow)}
              >
                <RefreshCw size={14} />
                重新检查
              </button>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
}
