interface AppIconBadgeProps {
  iconDataUrl?: string | null;
  name: string;
  color?: string;
  size?: number;
  title?: string;
  statusDot?: "online" | "warning" | "offline" | null;
}

function getInitials(name: string): string {
  const clean = name.trim();
  if (!clean) return "?";
  const words = clean.split(/[\s\-_]+/).filter(Boolean);
  if (words.length >= 2) {
    return `${words[0][0] ?? ""}${words[1][0] ?? ""}`.toUpperCase();
  }
  return clean.slice(0, 2).toUpperCase();
}

export function AppIconBadge({
  iconDataUrl,
  name,
  color = "#0ea5e9",
  size = 28,
  title,
  statusDot = null,
}: AppIconBadgeProps) {
  const fontSize = Math.max(10, Math.round(size * 0.38));

  return (
    <span
      className="app-icon-badge"
      style={{ width: size, height: size }}
      title={title || name}
    >
      {iconDataUrl ? (
        <img
          src={iconDataUrl}
          alt={name}
          className="app-icon-img"
          draggable={false}
        />
      ) : (
        <span
          className="app-icon-fallback"
          style={{
            backgroundColor: color,
            fontSize,
          }}
        >
          {getInitials(name)}
        </span>
      )}
      {statusDot && <span className={`app-icon-status-dot ${statusDot}`} />}
    </span>
  );
}
