import { protocolLabel } from "../types";
import {
  AlertTriangle,
  CheckCircle2,
  Info,
  Radar,
  ShieldCheck,
  ShieldOff,
  SlidersHorizontal,
} from "lucide-react";
import type { AppSnapshot, UiMode } from "../types";
import { formatProfileEndpoint } from "../types";
import { AppIconBadge } from "./AppIconBadge";
import { EnvStatusStrip } from "./EnvStatusStrip";

interface SimpleModeViewProps {
  snapshot: AppSnapshot;
  busy: boolean;
  onSwitchUiMode: (mode: UiMode) => void;
  onSelectProfileById: (profileId: string) => void;
  onToggleEnvSync: (enabled: boolean) => void;
  onSyncEnvNow: () => void;
  onClearEnvVars: () => void;
}

export function SimpleModeView({
  snapshot,
  busy,
  onSwitchUiMode,
  onSelectProfileById,
  onToggleEnvSync,
  onSyncEnvNow,
  onClearEnvVars,
}: SimpleModeViewProps) {
  const { systemState, envState, matchedProfileId, runningVpns, activeProxyOwner, config } =
    snapshot;
  const { syncEnvVars } = config.settings;

  const activeProfile = matchedProfileId
    ? config.profiles.find((p) => p.id === matchedProfileId) ?? null
    : null;

  const activeVpn = runningVpns.find((v) => v.active) ?? null;
  const hasRunning = runningVpns.length > 0;
  const isManualOnline =
    systemState.effectiveMode === "manual" &&
    (activeVpn !== null || activeProfile !== null || activeProxyOwner !== null);

  const heroAppName =
    activeVpn?.appName ?? activeProxyOwner?.appName ?? activeProfile?.name ?? "当前系统代理";
  const heroCoreName =
    activeVpn?.coreName ||
    activeProxyOwner?.coreName ||
    activeProfile?.appIdentity?.coreName ||
    "";
  const heroExePath =
    activeVpn?.exePath ??
    activeProxyOwner?.exePath ??
    activeProfile?.appIdentity?.exePath ??
    null;
  const heroIconUrl = activeVpn?.iconDataUrl ?? activeProxyOwner?.iconDataUrl ?? null;

  let indicatorClass = "direct";
  let titleText = "未检测到运行中的 VPN（已自动直连）";
  let endpointText = "系统代理与代理环境变量已自动清空，所有网络请求直接连接";

  if (isManualOnline && (activeVpn || activeProfile || activeProxyOwner)) {
    indicatorClass = "online";
    titleText = `已自动适配：${heroAppName}`;
    endpointText = activeProfile ? formatProfileEndpoint(activeProfile) : systemState.proxyServer;
  } else if (systemState.effectiveMode === "manual") {
    indicatorClass = "warning";
    titleText = activeProfile ? activeProfile.name : "当前系统代理";
    endpointText = systemState.proxyServer;
  } else if (systemState.effectiveMode === "pac") {
    indicatorClass = "warning";
    titleText = "当前为 PAC 模式";
    endpointText = systemState.autoConfigUrl;
  }

  return (
    <>
      <div className="hero-card">
        <div className="hero-main">
          <div className="hero-left">
            {isManualOnline && (heroIconUrl || activeVpn || activeProxyOwner) ? (
              <AppIconBadge
                iconDataUrl={heroIconUrl}
                name={heroAppName}
                color={activeProfile?.color ?? "#0ea5e9"}
                size={44}
                title={heroExePath ?? heroAppName}
                statusDot="online"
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
                <span className="badge badge-primary">简易模式 · 自动守护</span>
                {hasRunning ? (
                  <span className="badge badge-emerald">
                    <span className="dot online" />
                    检测到 {runningVpns.length} 个运行中 VPN
                  </span>
                ) : (
                  <span className="badge badge-slate">未检测到 VPN</span>
                )}
                {isManualOnline && heroCoreName && (
                  <span
                    className="badge badge-slate mono"
                    title={heroExePath ?? undefined}
                  >
                    {heroCoreName}
                  </span>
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
        </div>

        <EnvStatusStrip
          snapshot={snapshot}
          busy={busy}
          onToggleEnvSync={onToggleEnvSync}
          onSyncEnvNow={onSyncEnvNow}
          onClearEnvVars={onClearEnvVars}
        />
      </div>

      <div className="simple-body">
        <div className="section-header">
          <div className="section-title">
            <Radar size={15} />
            <span>当前运行中的 VPN 客户端</span>
            <span className="badge badge-slate">{runningVpns.length}</span>
          </div>
          {runningVpns.length > 1 && (
            <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
              检测到多个 VPN 同时运行，点击任意项即可立即切换
            </span>
          )}
        </div>

        {runningVpns.length > 0 ? (
          <div className="simple-vpn-list">
            {runningVpns.map((vpn) => (
              <button
                key={vpn.profileId}
                type="button"
                disabled={busy}
                className={`simple-vpn-item ${vpn.active ? "active" : ""}`}
                onClick={() => {
                  if (!vpn.active) onSelectProfileById(vpn.profileId);
                }}
              >
                <div className="simple-vpn-row-left">
                  <AppIconBadge
                    iconDataUrl={vpn.iconDataUrl}
                    name={vpn.appName || vpn.name}
                    size={34}
                    title={vpn.exePath ?? vpn.detail}
                  />
                  <div className="simple-vpn-left">
                    <div className="simple-vpn-title-row">
                      <span className="simple-vpn-name">{vpn.name}</span>
                      <span className="badge badge-slate">{protocolLabel(vpn.protocol)}</span>
                      <span
                        className="core-chip mono"
                        title={vpn.exePath ?? vpn.detail}
                      >
                        {vpn.detail}
                      </span>
                    </div>
                    <div className="simple-vpn-endpoint mono">{vpn.endpoint}</div>
                  </div>
                </div>
                <div className="simple-vpn-right">
                  {vpn.active ? (
                    <span className="badge badge-emerald">
                      <CheckCircle2 size={13} />
                      当前使用中
                    </span>
                  ) : (
                    <span className="btn" style={{ padding: "5px 10px", fontSize: 12.5 }}>
                      切换至此 VPN
                    </span>
                  )}
                </div>
              </button>
            ))}
          </div>
        ) : (
          <div className="simple-empty">
            <ShieldOff size={28} style={{ color: "var(--text-muted)" }} />
            <div style={{ fontWeight: 600, fontSize: 14.5 }}>当前未检测到正在运行的代理或 VPN 端口</div>
            <div style={{ fontSize: 12.5, color: "var(--text-muted)", maxWidth: 460 }}>
              ProxySwitch 每 {config.settings.pollIntervalSecs} 秒自动巡检一次：只要你启动了任意 VPN 客户端，就会自动切过去并同步环境变量；关闭 VPN 后自动切回直连，避免断网。
            </div>
            <button
              type="button"
              className="btn"
              onClick={() => onSwitchUiMode("standard")}
              disabled={busy}
            >
              <SlidersHorizontal size={14} />
              切到标准模式手动配置
            </button>
          </div>
        )}

        <div className="simple-tip">
          <Info size={14} style={{ flexShrink: 0, marginTop: 1 }} />
          <span>
            提示：新发现的 VPN 会自动收录到标准模式预设中。若环境变量刚发生切换，已打开的终端或 IDE（如 Antigravity）需重启后才能读取最新端口。
          </span>
        </div>
      </div>
    </>
  );
}
