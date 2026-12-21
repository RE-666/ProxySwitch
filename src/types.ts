export type ProxyMode = "direct" | "manual" | "pac";

export type UiMode = "simple" | "standard";

export type PortProbeStatus = "online" | "partial" | "offline" | "occupiedByOther" | "na";

export interface AppIdentity {
  appKey: string;
  appName: string;
  coreName: string;
  exePath?: string | null;
}

export interface ManualProxyConfig {
  perProtocol: boolean;
  host: string;
  port: number;
  httpHost: string;
  httpPort: number | null;
  httpsHost: string;
  httpsPort: number | null;
  socksHost: string;
  socksPort: number | null;
  bypassList: string;
  bypassLocal: boolean;
}

export interface PacProxyConfig {
  url: string;
}

export interface ProxyProfile {
  id: string;
  name: string;
  description: string;
  color: string;
  mode: ProxyMode;
  manual: ManualProxyConfig | null;
  pac: PacProxyConfig | null;
  builtinDirect: boolean;
  appIdentity?: AppIdentity | null;
}

export interface AppSettings {
  theme: "system" | "light" | "dark";
  minimizeToTray: boolean;
  autoStart: boolean;
  startMinimized: boolean;
  pollIntervalSecs: number;
  syncEnvVars: boolean;
  uiMode: UiMode;
  autoUpdate?: boolean;
  updateMirrorUrl?: string;
  skippedUpdateVersion?: string | null;
}

export type UpdatePhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "available"
  | "downloading"
  | "ready"
  | "applying"
  | "error";

export type InstallKind =
  | "windowsPortable"
  | "windowsNsis"
  | "macosDmg"
  | "linuxAppImage"
  | "linuxDeb"
  | "manualOnly";

export interface UpdateState {
  phase: UpdatePhase;
  currentVersion: string;
  latestVersion?: string | null;
  releaseUrl?: string | null;
  releaseNotes?: string | null;
  publishedAt?: string | null;
  assetName?: string | null;
  installKind: InstallKind;
  downloadedBytes: number;
  totalBytes?: number | null;
  downloadedPath?: string | null;
  sha256Verified: boolean;
  sha256?: string | null;
  sha256FromMirror: boolean;
  usedMirror: boolean;
  skipped: boolean;
  lastCheckedAt?: number | null;
  error?: string | null;
  actionHint?: string | null;
}

export interface AppConfig {
  version: number;
  lastAppliedProfileId: string | null;
  profiles: ProxyProfile[];
  settings: AppSettings;
}

export interface SystemProxyState {
  proxyEnable: boolean;
  proxyServer: string;
  proxyOverride: string;
  autoConfigUrl: string;
  effectiveMode: ProxyMode;
}

export interface EndpointProbe {
  host: string;
  port: number;
  listening: boolean;
}

export interface ProfileStatus {
  profileId: string;
  portStatus: PortProbeStatus;
  checkedEndpoints: EndpointProbe[];
  occupiedByName?: string | null;
  liveOwnerName?: string | null;
  liveOwnerCore?: string | null;
  appIconDataUrl?: string | null;
}

export interface EnvProxyState {
  httpProxy: string | null;
  httpsProxy: string | null;
  allProxy: string | null;
  noProxy: string | null;
  hasLowercaseDuplicates: boolean;
  inSync: boolean;
  hasAnyProxyVar: boolean;
}

export interface ActiveProxyOwner {
  appKey: string;
  appName: string;
  coreName: string;
  exePath?: string | null;
  iconDataUrl?: string | null;
  pid: number;
  ports: number[];
}

export interface RunningVpnInfo {
  profileId: string;
  name: string;
  detail: string;
  endpoint: string;
  protocol: ProxyProtocolKind;
  ports: number[];
  active: boolean;
  appKey: string;
  appName: string;
  coreName: string;
  exePath?: string | null;
  iconDataUrl?: string | null;
}

export interface AppSnapshot {
  config: AppConfig;
  systemState: SystemProxyState;
  envState: EnvProxyState;
  matchedProfileId: string | null;
  externalModified: boolean;
  portStatuses: ProfileStatus[];
  runningVpns: RunningVpnInfo[];
  activeProxyOwner: ActiveProxyOwner | null;
}

export interface ApplyResult {
  snapshot: AppSnapshot;
  portOfflineWarning: boolean;
  portOccupiedBy?: string | null;
  envSynced: boolean;
  envChanged: boolean;
}

export interface ImportResult {
  addedCount: number;
  updatedCount: number;
  snapshot: AppSnapshot;
}

export type ScanSource = "running" | "config" | "both";

export type ProxyProtocolKind = "mixed" | "httpAndSocks" | "http" | "socks5";

export interface DiscoveredVpn {
  scanId: string;
  name: string;
  detail: string;
  source: ScanSource;
  running: boolean;
  protocol: ProxyProtocolKind;
  ports: number[];
  suggestedProfile: ProxyProfile;
  alreadyExists: boolean;
  existingProfileName: string | null;
  appKey: string;
  appName: string;
  coreName: string;
  exePath?: string | null;
  iconDataUrl?: string | null;
}

export interface ScanReport {
  items: DiscoveredVpn[];
  scannedListeningPorts: number;
  scannedConfigFiles: number;
}

export interface ToastItem {
  id: string;
  kind: "success" | "warning" | "error" | "info";
  title: string;
  detail?: string;
}

export const DEFAULT_BYPASS_LIST =
  "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*";

export const PRESET_COLORS = [
  "#0ea5e9",
  "#6366f1",
  "#10b981",
  "#f59e0b",
  "#ec4899",
  "#64748b",
];

export function formatProfileEndpoint(profile: ProxyProfile): string {
  if (profile.mode === "direct") {
    return "直连（不使用代理）";
  }
  if (profile.mode === "pac") {
    return profile.pac?.url || "未配置 PAC 地址";
  }
  const m = profile.manual;
  if (!m) return "未配置";
  if (!m.perProtocol) {
    return `${m.host}:${m.port}`;
  }
  const parts: string[] = [];
  if (m.httpHost && m.httpPort) parts.push(`HTTP ${m.httpHost}:${m.httpPort}`);
  if (m.httpsHost && m.httpsPort) parts.push(`HTTPS ${m.httpsHost}:${m.httpsPort}`);
  if (m.socksHost && m.socksPort) parts.push(`SOCKS ${m.socksHost}:${m.socksPort}`);
  return parts.length > 0 ? parts.join(" · ") : "分协议未配置";
}

export function protocolLabel(kind: ProxyProtocolKind, view: "simple" | "scan" = "simple"): string {
  const scan = view === "scan";
  switch (kind) {
    case "mixed": return scan ? "混合代理" : "混合端口";
    case "httpAndSocks": return scan ? "HTTP + SOCKS5" : "HTTP + SOCKS";
    case "http": return scan ? "HTTP" : "HTTP 代理";
    case "socks5": return "SOCKS5";
  }
}
