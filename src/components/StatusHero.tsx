import {
  AlertTriangle,
  Download,
  ShieldCheck,
  ShieldOff,
} from "lucide-react";
import type { AppSnapshot } from "../types";
import { formatProfileEndpoint } from "../types";
import { AppIconBadge } from "./AppIconBadge";
import { EnvStatusStrip } from "./EnvStatusStrip";

interface StatusHeroProps {
  snapshot: AppSnapshot;
  busy: boolean;
  onCaptureSystem: () => void;
  onQuickDirect: () => void;
  onToggleEnvSync: (enabled: boolean) => void;
  onSyncEnvNow: () => void;
  onClearEnvVars: () => void;
}

export function StatusHero({
  snapshot,
  busy,
  onCaptureSystem,
  onQuickDirect,
  onToggleEnvSync,
  onSyncEnvNow,
  onClearEnvVars,
}: StatusHeroProps) {
  const {
    systemState,
    envState,
    matchedProfileId,
    externalModified,
    portStatuses,
    activeProxyOwner,
  } = snapshot;
  const { syncEnvVars } = snapshot.config.settings;
  const activeProfile = matchedProfileId
    ? snapshot.config.profiles.find((p) => p.id === matchedProfileId) ?? null
    : null;

  const activePortStatus = activeProfile
    ? portStatuses.find((s) => s.profileId === activeProfile.id)
    : undefined;

  const isPortOffline =
    activeProfile?.mode === "manual" &&
    (activePortStatus?.portStatus === "offline" ||
      activePortStatus?.portStatus === "partial");
  const isPortOccupiedByOther =
    activeProfile?.mode === "manual" &&
    activePortStatus?.portStatus === "occupiedByOther";

  let indicatorClass = "direct";
  let titleText = "直连（未开启系统代理）";
  let endpointText = "所有网络请求直接连接，不经过本地代理端口";

  if (externalModified) {
    if (activeProxyOwner) {
      indicatorClass = "online";
      titleText = `当前流量：${activeProxyOwner.appName}（未收录预设）`;
      endpointText = `ProxyServer: ${systemState.proxyServer}`;
    } else {
      indicatorClass = "warning";
      titleText = "外部程序修改了系统代理";
      endpointText =
        systemState.effectiveMode === "pac"
          ? `PAC: ${systemState.autoConfigUrl}`
          : `ProxyServer: ${systemState.proxyServer}`;
    }
  } else if (activeProfile) {
    if (activeProfile.mode === "direct") {
      indicatorClass = "direct";
      titleText = activeProfile.name;
      endpointText = activeProfile.description || "Windows 系统代理当前已关闭";
    } else if (isPortOffline || isPortOccupiedByOther) {
      indicatorClass = "warning";
      titleText = activeProfile.name;
      endpointText = formatProfileEndpoint(activeProfile);
    } else {
      indicatorClass = "online";
      titleText = activeProfile.name;
      endpointText = formatProfileEndpoint(activeProfile);
    }
  }

  const showOwnerIcon =
    systemState.effectiveMode === "manual" && activeProxyOwner !== null;
  const heroIconStatusDot =
    indicatorClass === "warning" ? "warning" : indicatorClass === "online" ? "online" : null;

  return (
      <div className="hero-card">
        <div className="hero-main">
          <div className="hero-left">
            {showOwnerIcon && activeProxyOwner ? (
              <AppIconBadge
                iconDataUrl={activeProxyOwner.iconDataUrl}
                name={activeProxyOwner.appName}
                color={activeProfile?.color ?? "#0ea5e9"}
                size={44}
                title={activeProxyOwner.exePath ?? activeProxyOwner.appName}
                statusDot={heroIconStatusDot}
              />
            ) : (
              <div className={`hero-indicator ${indicatorClass}`}>
                {indicatorClass === "online" ? (
                  <ShieldCheck size={22} />
                ) : indicatorClass === "warning" ? (
                  <AlertTriangle size={22} />
                ) : (
                  <ShieldOff size={22} />
                )}
              </div>
            )}
            <div style={{ minWidth: 0 }}>
              <div className="hero-kicker">
                <span>当前 Windows 系统代理状态</span>
                {activeProxyOwner && (
                  <span
                    className="badge badge-primary"
                    title={activeProxyOwner.exePath ?? undefined}
                  >
                    当前流量：{activeProxyOwner.appName}
                  </span>
                )}
                {activeProxyOwner?.coreName && (
                  <span
                    className="badge badge-slate mono"
                    title={activeProxyOwner.exePath ?? undefined}
                  >
                    {activeProxyOwner.coreName}
                  </span>
                )}
                {activeProfile?.mode === "manual" && activePortStatus && (
                  <span
                    className={`badge ${
                      activePortStatus.portStatus === "online"
                        ? "badge-emerald"
                        : "badge-amber"
                    }`}
                  >
                    <span
                      className={`dot ${
                        activePortStatus.portStatus === "online" ? "online" : "partial"
                      }`}
                    />
                    {activePortStatus.portStatus === "online"
                      ? "目标端口监听中"
                      : activePortStatus.portStatus === "occupiedByOther"
                      ? `端口正由 ${activePortStatus.occupiedByName || "其他软件"} 占用`
                      : activePortStatus.portStatus === "partial"
                      ? "部分端口未监听"
                      : "目标端口未监听"}
                  </span>
                )}
                {externalModified && !activeProxyOwner && (
                  <span className="badge badge-amber">外部已接管</span>
                )}
                {!envState.inSync ? (
                  <span className="badge badge-amber">环境变量不一致</span>
                ) : syncEnvVars ? (
                  <span className="badge badge-emerald">
                    {systemState.effectiveMode === "manual" ? "环境变量已同步" : "环境变量已清空"}
                  </span>
                ) : (
                  <span className="badge badge-slate">环境变量未自动同步</span>
                )}
              </div>
              <div className="hero-title">{titleText}</div>
              <div className="hero-endpoint mono">{endpointText}</div>
            </div>
          </div>

          <div className="hero-actions">
            {externalModified && (
              <button className="btn btn-amber" onClick={onCaptureSystem} disabled={busy}>
                <Download size={14} />
                保存为预设
              </button>
            )}
            {systemState.effectiveMode !== "direct" && (
              <button className="btn" onClick={onQuickDirect} disabled={busy}>
                <ShieldOff size={14} />
                关闭系统代理
              </button>
            )}
          </div>
        </div>

        {isPortOccupiedByOther && (
          <div className="alert-banner warning">
            <div className="alert-text">
              <AlertTriangle size={16} style={{ flexShrink: 0 }} />
              <span>
                端口 <span className="mono">{formatProfileEndpoint(activeProfile!)}</span> 当前正由{" "}
                <strong>{activePortStatus?.occupiedByName || "其他软件"}</strong> 占用，并非「
                {activeProfile?.name}」。如需切换软件，请先关闭占用软件并启动目标客户端。
              </span>
            </div>
            <button className="btn" onClick={onQuickDirect} disabled={busy}>
              切回直连
            </button>
          </div>
        )}

        {isPortOffline && (
          <div className="alert-banner warning">
            <div className="alert-text">
              <AlertTriangle size={16} style={{ flexShrink: 0 }} />
              <span>
                检测到当前代理端口未在监听（
                <span className="mono">{formatProfileEndpoint(activeProfile!)}</span>
                ），请确认对应的 VPN 客户端已启动，否则浏览器可能无法联网。
              </span>
            </div>
            <button className="btn" onClick={onQuickDirect} disabled={busy}>
              切回直连
            </button>
          </div>
        )}

        <EnvStatusStrip
          snapshot={snapshot}
          busy={busy}
          onToggleEnvSync={onToggleEnvSync}
          onSyncEnvNow={onSyncEnvNow}
          onClearEnvVars={onClearEnvVars}
        />
      </div>
  );
}
