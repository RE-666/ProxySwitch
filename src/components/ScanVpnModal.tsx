import { protocolLabel } from "../types";
import { useCallback, useEffect, useState } from "react";
import { CheckSquare, Radar, RefreshCw, Square, X } from "lucide-react";
import { api } from "../api";
import type {
  DiscoveredVpn,
  ProxyProfile,
  ScanReport,
} from "../types";
import { formatProfileEndpoint } from "../types";
import { AppIconBadge } from "./AppIconBadge";

interface ScanVpnModalProps {
  onClose: () => void;
  onImported: (profiles: ProxyProfile[]) => Promise<void>;
}

function sourceLabel(item: DiscoveredVpn): string {
  if (item.source === "both") return `运行中 + 配置 (${item.detail})`;
  if (item.source === "running") return item.detail;
  return item.detail;
}

export function ScanVpnModal({ onClose, onImported }: ScanVpnModalProps) {
  const [scanning, setScanning] = useState(true);
  const [importing, setImporting] = useState(false);
  const [report, setReport] = useState<ScanReport | null>(null);
  const [selectedIds, setSelectedIds] = useState<Record<string, boolean>>({});
  const [editedNames, setEditedNames] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);

  const runScan = useCallback(async () => {
    setScanning(true);
    setError(null);
    try {
      const res = await api.scanVpns(true);
      setReport(res);
      const nextSel: Record<string, boolean> = {};
      const nextNames: Record<string, string> = {};
      for (const item of res.items) {
        nextSel[item.scanId] = !item.alreadyExists;
        nextNames[item.scanId] = item.name;
      }
      setSelectedIds(nextSel);
      setEditedNames(nextNames);
    } catch (err) {
      setError(String(err));
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    void runScan();
  }, [runScan]);

  const toggleItem = (item: DiscoveredVpn) => {
    if (item.alreadyExists) return;
    setSelectedIds((prev) => ({
      ...prev,
      [item.scanId]: !prev[item.scanId],
    }));
  };

  const selectAllNew = () => {
    if (!report) return;
    const next: Record<string, boolean> = {};
    for (const item of report.items) {
      next[item.scanId] = !item.alreadyExists;
    }
    setSelectedIds(next);
  };

  const selectedItems =
    report?.items.filter((it) => !it.alreadyExists && selectedIds[it.scanId]) ?? [];

  const handleImport = async () => {
    if (selectedItems.length === 0) return;
    setImporting(true);
    setError(null);
    try {
      const profiles = selectedItems.map((item) => ({
        ...item.suggestedProfile,
        name: (editedNames[item.scanId] ?? item.name).trim() || item.name,
      }));
      await onImported(profiles);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-panel"
        style={{ maxWidth: 640 }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Radar size={18} style={{ color: "var(--primary)" }} />
            自动扫描本机 VPN 与代理端口
          </div>
          <button className="btn btn-ghost btn-icon" onClick={onClose}>
            <X size={18} />
          </button>
        </div>

        <div className="modal-body">
          {error && (
            <div className="alert-banner warning">
              <span>{error}</span>
            </div>
          )}

          <div className="scan-summary">
            <span className="scan-summary-text">
              {scanning
                ? "正在枚举本地监听端口并读取常见 VPN 客户端配置..."
                : report
                ? `已探测 ${report.scannedListeningPorts} 个本地监听端口、${report.scannedConfigFiles} 个客户端配置文件，共发现 ${report.items.length} 个代理入口`
                : "准备扫描"}
            </span>
            <button
              className="btn"
              style={{ padding: "5px 10px", fontSize: 12.5 }}
              onClick={() => void runScan()}
              disabled={scanning || importing}
            >
              <RefreshCw size={13} className={scanning ? "spin" : ""} />
              重新扫描
            </button>
          </div>

          {scanning ? (
            <div className="scan-empty">
              <RefreshCw size={22} className="spin" style={{ color: "var(--primary)" }} />
              <div>正在执行 SOCKS5 / HTTP 代理协议探测，请稍候...</div>
            </div>
          ) : report && report.items.length === 0 ? (
            <div className="scan-empty">
              <div>未在本机检测到可用的 VPN / 代理端口。</div>
              <div style={{ fontSize: 12, color: "var(--text-muted)" }}>
                请先启动你的 VPN 客户端，或点击主界面“新建预设”手动录入端口。
              </div>
            </div>
          ) : (
            <div className="scan-list">
              {report?.items.map((item) => {
                const checked = Boolean(selectedIds[item.scanId]);
                return (
                  <div
                    key={item.scanId}
                    className={`scan-item ${item.alreadyExists ? "exists" : ""} ${
                      checked ? "selected" : ""
                    }`}
                    onClick={() => toggleItem(item)}
                  >
                    <div className="scan-check">
                      {item.alreadyExists ? (
                        <CheckSquare size={17} style={{ color: "var(--text-muted)", opacity: 0.45 }} />
                      ) : checked ? (
                        <CheckSquare size={17} style={{ color: "var(--primary)" }} />
                      ) : (
                        <Square size={17} style={{ color: "var(--text-muted)" }} />
                      )}
                    </div>

                    <div className="scan-content">
                      <div className="scan-top">
                        <div className="scan-name-wrap">
                          <AppIconBadge
                            iconDataUrl={item.iconDataUrl}
                            name={item.appName || item.name}
                            color={item.suggestedProfile.color || "#0ea5e9"}
                            size={28}
                            title={item.exePath ?? item.detail}
                          />
                          {item.alreadyExists ? (
                            <span className="scan-name">{item.name}</span>
                          ) : (
                            <input
                              className="scan-name-input"
                              value={editedNames[item.scanId] ?? item.name}
                              onClick={(e) => e.stopPropagation()}
                              onChange={(e) =>
                                setEditedNames((prev) => ({
                                  ...prev,
                                  [item.scanId]: e.target.value,
                                }))
                              }
                              title="可自定义导入后的预设名称"
                            />
                          )}
                        </div>

                        <div className="badges-row">
                          <span
                            className={`badge ${
                              item.running ? "badge-emerald" : "badge-slate"
                            }`}
                          >
                            <span
                              className={`dot ${item.running ? "online" : "offline"}`}
                            />
                            {item.running ? "运行中" : "配置 · 未运行"}
                          </span>
                          <span className="badge badge-primary">
                            {protocolLabel(item.protocol, "scan")}
                          </span>
                          {item.alreadyExists && (
                            <span className="badge badge-amber">
                              已在预设中: {item.existingProfileName}
                            </span>
                          )}
                        </div>
                      </div>

                      <div className="scan-meta">
                        <span className="mono scan-endpoint">
                          {formatProfileEndpoint(item.suggestedProfile)}
                        </span>
                        <span
                          className="scan-source mono"
                          title={item.exePath ?? undefined}
                        >
                          {sourceLabel(item)}
                        </span>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="modal-footer" style={{ justifyContent: "space-between" }}>
          <button
            type="button"
            className="btn btn-ghost"
            onClick={selectAllNew}
            disabled={scanning || importing || !report?.items.some((i) => !i.alreadyExists)}
          >
            全选新增项
          </button>

          <div style={{ display: "flex", gap: 8 }}>
            <button type="button" className="btn" onClick={onClose}>
              取消
            </button>
            <button
              type="button"
              className="btn btn-primary"
              disabled={scanning || importing || selectedItems.length === 0}
              onClick={() => void handleImport()}
            >
              {importing ? "导入中..." : `导入已选 (${selectedItems.length})`}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
