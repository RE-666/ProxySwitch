import { CheckCircle2, Copy, Pencil, Trash2 } from "lucide-react";
import type { ProfileStatus, ProxyProfile } from "../types";
import { formatProfileEndpoint } from "../types";
import { AppIconBadge } from "./AppIconBadge";

interface ProfileCardProps {
  profile: ProxyProfile;
  isActive: boolean;
  status?: ProfileStatus;
  onSelect: (profile: ProxyProfile) => void;
  onEdit: (profile: ProxyProfile) => void;
  onDuplicate: (profile: ProxyProfile) => void;
  onDelete: (profile: ProxyProfile) => void;
}

export function ProfileCard({
  profile,
  isActive,
  status,
  onSelect,
  onEdit,
  onDuplicate,
  onDelete,
}: ProfileCardProps) {
  const modeLabel =
    profile.mode === "direct"
      ? "直连"
      : profile.mode === "pac"
      ? "PAC 脚本"
      : profile.manual?.perProtocol
      ? "分协议"
      : "手动代理";

  const portStatus = status?.portStatus ?? "na";
  const showAppIcon = Boolean(profile.appIdentity || status?.appIconDataUrl);
  const coreLabel = profile.appIdentity?.coreName || status?.liveOwnerCore || "";
  const iconTitle =
    profile.appIdentity?.exePath ??
    (profile.appIdentity
      ? `${profile.appIdentity.appName} (${profile.appIdentity.coreName})`
      : profile.name);

  return (
    <div
      className={`profile-card ${isActive ? "active" : ""}`}
      onClick={() => onSelect(profile)}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect(profile);
        }
      }}
    >
      <div
        className="profile-accent"
        style={{ backgroundColor: profile.color || "#0ea5e9" }}
      />

      <div className="profile-top">
        <div className="profile-title-row">
          {showAppIcon && (
            <AppIconBadge
              iconDataUrl={status?.appIconDataUrl}
              name={profile.appIdentity?.appName || status?.liveOwnerName || profile.name}
              color={profile.color || "#0ea5e9"}
              size={28}
              title={iconTitle}
            />
          )}
          <div style={{ minWidth: 0 }}>
            <div className="profile-name">{profile.name}</div>
            {profile.description && (
              <div className="profile-desc">{profile.description}</div>
            )}
          </div>
        </div>
        {isActive && (
          <CheckCircle2
            size={18}
            style={{ color: "var(--primary)", flexShrink: 0 }}
          />
        )}
      </div>

      <div className="profile-endpoint mono" title={formatProfileEndpoint(profile)}>
        {formatProfileEndpoint(profile)}
      </div>

      <div className="profile-footer">
        <div className="badges-row">
          <span
            className={`badge ${
              profile.mode === "direct" ? "badge-slate" : "badge-primary"
            }`}
          >
            {modeLabel}
          </span>

          {coreLabel && (
            <span className="core-chip mono" title={iconTitle}>
              内核 {coreLabel}
            </span>
          )}

          {profile.mode === "manual" && portStatus !== "na" && (
            <span
              className={`badge ${
                portStatus === "online"
                  ? "badge-emerald"
                  : portStatus === "partial" || portStatus === "occupiedByOther"
                  ? "badge-amber"
                  : "badge-slate"
              }`}
            >
              <span
                className={`dot ${
                  portStatus === "occupiedByOther" ? "partial" : portStatus
                }`}
              />
              {portStatus === "online"
                ? !profile.appIdentity &&
                  status?.liveOwnerName &&
                  !status.liveOwnerName.toLowerCase().includes(profile.name.toLowerCase())
                  ? `监听中 · ${status.liveOwnerName}`
                  : "监听中"
                : portStatus === "occupiedByOther"
                ? `端口正由 ${status?.occupiedByName || "其他软件"} 占用`
                : portStatus === "partial"
                ? "部分在线"
                : "未监听"}
            </span>
          )}
        </div>

        <div
          className="card-actions"
          onClick={(e) => e.stopPropagation()}
        >
          <button
            className="btn btn-ghost btn-icon"
            title="编辑预设"
            onClick={() => onEdit(profile)}
          >
            <Pencil size={14} />
          </button>
          {!profile.builtinDirect && (
            <>
              <button
                className="btn btn-ghost btn-icon"
                title="复制预设"
                onClick={() => onDuplicate(profile)}
              >
                <Copy size={14} />
              </button>
              <button
                className="btn btn-ghost btn-icon"
                title="删除预设"
                onClick={() => onDelete(profile)}
              >
                <Trash2 size={14} />
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
