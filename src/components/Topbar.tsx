import { Globe, RefreshCw, Settings } from "lucide-react";
import type { UiMode } from "../types";
import { ModeSwitcher } from "./EnvStatusStrip";

interface TopbarProps {
  uiMode: UiMode;
  busy: boolean;
  onSwitchUiMode: (mode: UiMode) => void;
  onRefreshOrReconcile: () => void;
  onOpenSettings: () => void;
}

export function Topbar({
  uiMode,
  busy,
  onSwitchUiMode,
  onRefreshOrReconcile,
  onOpenSettings,
}: TopbarProps) {
  const isSimple = uiMode === "simple";

  return (
    <div className="topbar">
      <div className="brand">
        <div className="brand-logo">
          <Globe size={18} />
        </div>
        <div className="brand-text">
          <div className="brand-title">ProxySwitch</div>
          <div className="brand-sub">
            {isSimple
              ? "傻瓜模式 · 自动识别 VPN 并同步环境变量"
              : "Windows 系统代理与 VPN 端口快切"}
          </div>
        </div>
      </div>

      <div className="topbar-center">
        <ModeSwitcher uiMode={uiMode} busy={busy} onSwitch={onSwitchUiMode} />
      </div>

      <div className="toolbar-actions">
        {isSimple ? (
          <button
            className="btn btn-primary"
            onClick={onRefreshOrReconcile}
            disabled={busy}
            title="立即扫描本机运行中的 VPN 并同步系统代理与环境变量"
          >
            <RefreshCw size={15} className={busy ? "spin" : ""} />
            立即检测
          </button>
        ) : (
          <button
            className="btn"
            onClick={onRefreshOrReconcile}
            disabled={busy}
            title="刷新系统状态与端口监听"
          >
            <RefreshCw size={15} className={busy ? "spin" : ""} />
            刷新
          </button>
        )}
        <button className="btn" onClick={onOpenSettings} title="设置与备份">
          <Settings size={15} />
          设置
        </button>
      </div>
    </div>
  );
}
