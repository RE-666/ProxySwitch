import { useState } from "react";
import { Activity, X } from "lucide-react";
import { api } from "../api";
import type {
  AppIdentity,
  ManualProxyConfig,
  ProfileStatus,
  ProxyMode,
  ProxyProfile,
} from "../types";
import { DEFAULT_BYPASS_LIST, PRESET_COLORS } from "../types";

interface ProfileModalProps {
  initialProfile: ProxyProfile | null;
  onClose: () => void;
  onSave: (profile: ProxyProfile) => Promise<void>;
}

function createEmptyManual(): ManualProxyConfig {
  return {
    perProtocol: false,
    host: "127.0.0.1",
    port: 7890,
    httpHost: "127.0.0.1",
    httpPort: 7890,
    httpsHost: "127.0.0.1",
    httpsPort: 7890,
    socksHost: "127.0.0.1",
    socksPort: 7891,
    bypassList: DEFAULT_BYPASS_LIST,
    bypassLocal: true,
  };
}

export function ProfileModal({
  initialProfile,
  onClose,
  onSave,
}: ProfileModalProps) {
  const isEditing = Boolean(initialProfile);
  const isBuiltinDirect = Boolean(initialProfile?.builtinDirect);

  const [name, setName] = useState(initialProfile?.name ?? "");
  const [description, setDescription] = useState(initialProfile?.description ?? "");
  const [color, setColor] = useState(initialProfile?.color ?? PRESET_COLORS[0]);
  const [mode, setMode] = useState<ProxyMode>(initialProfile?.mode ?? "manual");

  const initManual = initialProfile?.manual ?? createEmptyManual();
  const [perProtocol, setPerProtocol] = useState(initManual.perProtocol);
  const [host, setHost] = useState(initManual.host || "127.0.0.1");
  const [port, setPort] = useState(String(initManual.port || 7890));
  const [httpHost, setHttpHost] = useState(initManual.httpHost || "");
  const [httpPort, setHttpPort] = useState(
    initManual.httpPort ? String(initManual.httpPort) : ""
  );
  const [httpsHost, setHttpsHost] = useState(initManual.httpsHost || "");
  const [httpsPort, setHttpsPort] = useState(
    initManual.httpsPort ? String(initManual.httpsPort) : ""
  );
  const [socksHost, setSocksHost] = useState(initManual.socksHost || "");
  const [socksPort, setSocksPort] = useState(
    initManual.socksPort ? String(initManual.socksPort) : ""
  );
  const [bypassList, setBypassList] = useState(
    initManual.bypassList || DEFAULT_BYPASS_LIST
  );
  const [bypassLocal, setBypassLocal] = useState(initManual.bypassLocal);
  const [pacUrl, setPacUrl] = useState(initialProfile?.pac?.url ?? "");
  const [appIdentity, setAppIdentity] = useState<AppIdentity | null>(
    initialProfile?.appIdentity ?? null
  );

  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [probeResult, setProbeResult] = useState<ProfileStatus | null>(null);

  const parseOptionalPort = (raw: string): number | null => {
    const t = raw.trim();
    if (!t) return null;
    const n = Number(t);
    if (!Number.isInteger(n) || n < 1 || n > 65535) return 0;
    return n;
  };

  const buildDraftProfile = (): ProxyProfile => {
    const parsedPort = Number(port.trim());
    return {
      id: initialProfile?.id ?? "",
      name: name.trim(),
      description: description.trim(),
      color,
      mode: isBuiltinDirect ? "direct" : mode,
      builtinDirect: isBuiltinDirect,
      appIdentity: isBuiltinDirect ? null : appIdentity,
      manual:
        !isBuiltinDirect && mode === "manual"
          ? {
              perProtocol,
              host: host.trim(),
              port: Number.isInteger(parsedPort) ? parsedPort : 0,
              httpHost: httpHost.trim(),
              httpPort: parseOptionalPort(httpPort),
              httpsHost: httpsHost.trim(),
              httpsPort: parseOptionalPort(httpsPort),
              socksHost: socksHost.trim(),
              socksPort: parseOptionalPort(socksPort),
              bypassList,
              bypassLocal,
            }
          : null,
      pac:
        !isBuiltinDirect && mode === "pac"
          ? { url: pacUrl.trim() }
          : null,
    };
  };

  const handleTestPorts = async () => {
    setError(null);
    setTesting(true);
    try {
      const draft = buildDraftProfile();
      const status = await api.testProfilePorts(draft);
      setProbeResult(status);
    } catch (err) {
      setError(String(err));
    } finally {
      setTesting(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    const draft = buildDraftProfile();
    if (!draft.name) {
      setError("请输入预设名称");
      return;
    }
    setSaving(true);
    try {
      await onSave(draft);
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-panel" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div className="modal-title">
            {isEditing ? "编辑代理预设" : "新建代理预设"}
          </div>
          <button className="btn btn-ghost btn-icon" onClick={onClose}>
            <X size={18} />
          </button>
        </div>

        <form onSubmit={handleSubmit} style={{ display: "flex", flexDirection: "column", overflow: "hidden" }}>
          <div className="modal-body">
            {error && (
              <div className="alert-banner warning">
                <span>{error}</span>
              </div>
            )}

            <div className="field">
              <label className="field-label">预设名称</label>
              <input
                className="input"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="例如：Clash 7890 / 公司代理 / v2rayN"
                autoFocus
              />
            </div>

            <div className="field">
              <label className="field-label">备注说明（可选）</label>
              <input
                className="input"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="例如：主力梯子本地混合端口"
              />
            </div>

            {appIdentity && (
              <div className="bound-app-box">
                <div style={{ minWidth: 0 }}>
                  <div className="bound-app-title">
                    绑定软件：{appIdentity.appName}
                    {appIdentity.coreName ? ` · 内核 ${appIdentity.coreName}` : ""}
                  </div>
                  {appIdentity.exePath && (
                    <div className="bound-app-path mono" title={appIdentity.exePath}>
                      {appIdentity.exePath}
                    </div>
                  )}
                </div>
                <button
                  type="button"
                  className="btn btn-ghost"
                  style={{ padding: "4px 8px", fontSize: 12, flexShrink: 0 }}
                  onClick={() => setAppIdentity(null)}
                >
                  解除绑定
                </button>
              </div>
            )}

            <div className="field">
              <label className="field-label">卡片标识色</label>
              <div className="color-swatches">
                {PRESET_COLORS.map((c) => (
                  <button
                    key={c}
                    type="button"
                    className={`swatch ${color === c ? "selected" : ""}`}
                    style={{ backgroundColor: c }}
                    onClick={() => setColor(c)}
                  />
                ))}
              </div>
            </div>

            {!isBuiltinDirect && (
              <>
                <div className="field">
                  <label className="field-label">代理模式</label>
                  <div className="segmented">
                    <button
                      type="button"
                      className={`segmented-btn ${mode === "manual" ? "active" : ""}`}
                      onClick={() => setMode("manual")}
                    >
                      手动代理 (IP:端口)
                    </button>
                    <button
                      type="button"
                      className={`segmented-btn ${mode === "pac" ? "active" : ""}`}
                      onClick={() => setMode("pac")}
                    >
                      PAC 自动脚本
                    </button>
                  </div>
                </div>

                {mode === "manual" ? (
                  <>
                    <label className="checkbox-row">
                      <input
                        type="checkbox"
                        checked={perProtocol}
                        onChange={(e) => setPerProtocol(e.target.checked)}
                      />
                      分协议独立设置端口（HTTP / HTTPS / SOCKS）
                    </label>

                    {!perProtocol ? (
                      <div className="field-row">
                        <div className="field">
                          <label className="field-label">代理服务器 IP / 域名</label>
                          <input
                            className="input mono"
                            value={host}
                            onChange={(e) => setHost(e.target.value)}
                            placeholder="127.0.0.1"
                          />
                        </div>
                        <div className="field">
                          <label className="field-label">端口</label>
                          <input
                            className="input mono"
                            type="number"
                            min={1}
                            max={65535}
                            value={port}
                            onChange={(e) => setPort(e.target.value)}
                            placeholder="7890"
                          />
                        </div>
                      </div>
                    ) : (
                      <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                        <div className="field-row">
                          <div className="field">
                            <label className="field-label">HTTP 服务器</label>
                            <input
                              className="input mono"
                              value={httpHost}
                              onChange={(e) => setHttpHost(e.target.value)}
                              placeholder="127.0.0.1（留空则不设置）"
                            />
                          </div>
                          <div className="field">
                            <label className="field-label">HTTP 端口</label>
                            <input
                              className="input mono"
                              type="number"
                              min={1}
                              max={65535}
                              value={httpPort}
                              onChange={(e) => setHttpPort(e.target.value)}
                              placeholder="7890"
                            />
                          </div>
                        </div>

                        <div className="field-row">
                          <div className="field">
                            <label className="field-label">HTTPS 服务器</label>
                            <input
                              className="input mono"
                              value={httpsHost}
                              onChange={(e) => setHttpsHost(e.target.value)}
                              placeholder="127.0.0.1（留空则不设置）"
                            />
                          </div>
                          <div className="field">
                            <label className="field-label">HTTPS 端口</label>
                            <input
                              className="input mono"
                              type="number"
                              min={1}
                              max={65535}
                              value={httpsPort}
                              onChange={(e) => setHttpsPort(e.target.value)}
                              placeholder="7890"
                            />
                          </div>
                        </div>

                        <div className="field-row">
                          <div className="field">
                            <label className="field-label">SOCKS 服务器</label>
                            <input
                              className="input mono"
                              value={socksHost}
                              onChange={(e) => setSocksHost(e.target.value)}
                              placeholder="127.0.0.1（留空则不设置）"
                            />
                          </div>
                          <div className="field">
                            <label className="field-label">SOCKS 端口</label>
                            <input
                              className="input mono"
                              type="number"
                              min={1}
                              max={65535}
                              value={socksPort}
                              onChange={(e) => setSocksPort(e.target.value)}
                              placeholder="7891"
                            />
                          </div>
                        </div>
                      </div>
                    )}

                    <div className="field">
                      <div className="field-label">
                        <span>绕过列表（不走代理的地址，分号分隔）</span>
                        <button
                          type="button"
                          className="btn btn-ghost"
                          style={{ padding: "2px 6px", fontSize: 12 }}
                          onClick={() => setBypassList(DEFAULT_BYPASS_LIST)}
                        >
                          恢复默认规则
                        </button>
                      </div>
                      <textarea
                        className="textarea mono"
                        value={bypassList}
                        onChange={(e) => setBypassList(e.target.value)}
                        placeholder="localhost;127.*;192.168.*"
                      />
                    </div>

                    <label className="checkbox-row">
                      <input
                        type="checkbox"
                        checked={bypassLocal}
                        onChange={(e) => setBypassLocal(e.target.checked)}
                      />
                      请勿将代理服务器用于本地 (Intranet) 地址（&lt;local&gt;）
                    </label>

                    <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                      <button
                        type="button"
                        className="btn"
                        onClick={handleTestPorts}
                        disabled={testing}
                      >
                        <Activity size={14} />
                        {testing ? "检测中..." : "测试端口连通性"}
                      </button>

                      {probeResult && (
                        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                          {probeResult.checkedEndpoints.map((ep) => (
                            <span
                              key={`${ep.host}:${ep.port}`}
                              className={`badge ${
                                ep.listening ? "badge-emerald" : "badge-amber"
                              }`}
                            >
                              <span
                                className={`dot ${ep.listening ? "online" : "partial"}`}
                              />
                              <span className="mono">
                                {ep.host}:{ep.port}
                              </span>
                              {ep.listening ? " 已监听" : " 未响应"}
                            </span>
                          ))}
                        </div>
                      )}
                    </div>
                  </>
                ) : (
                  <div className="field">
                    <label className="field-label">PAC 脚本 URL</label>
                    <input
                      className="input mono"
                      value={pacUrl}
                      onChange={(e) => setPacUrl(e.target.value)}
                      placeholder="http://127.0.0.1:7890/proxy.pac"
                    />
                  </div>
                )}
              </>
            )}
          </div>

          <div className="modal-footer">
            <button type="button" className="btn" onClick={onClose}>
              取消
            </button>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              {saving ? "保存中..." : "保存预设"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
