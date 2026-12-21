import { useState } from "react";
import { useProxySwitch } from "./hooks/useProxySwitch";
import type { ProxyProfile } from "./types";
import { Download, Plus, Radar, Search } from "lucide-react";
import { ProfileCard } from "./components/ProfileCard";
import { ProfileModal } from "./components/ProfileModal";
import { ScanVpnModal } from "./components/ScanVpnModal";
import { SettingsModal } from "./components/SettingsModal";
import { SimpleModeView } from "./components/SimpleModeView";
import { StatusHero } from "./components/StatusHero";
import { ToastStack } from "./components/Toast";
import { Topbar } from "./components/Topbar";
import { UpdateModal } from "./components/UpdateModal";
import { formatProfileEndpoint } from "./types";

export default function App() {
  const [editingProfile, setEditingProfile] = useState<ProxyProfile | null>(null);
  const [showProfileModal, setShowProfileModal] = useState(false);
  const [showScanModal, setShowScanModal] = useState(false);
  const [showSettingsModal, setShowSettingsModal] = useState(false);
  const {
    snapshot, busy, search, setSearch, refreshSnapshot, discoveredRunning,
    showDiscoveryBanner, dismissDiscovery, filteredProfiles, toasts, dismissToast, quitApp,
    handleSelectProfile, handleSelectProfileById, handleSwitchUiMode,
    handleReconcileSimpleNow, handleQuickDirect, handleSaveProfile,
    handleDuplicateProfile, handleDeleteProfile, handleCaptureSystem,
    handleUpdateSettings, handleToggleEnvSync, handleSyncEnvNow,
    handleClearEnvVars, handleExport, handleImport,
    handleImportDiscovered,
    updateState, showUpdateModal, setShowUpdateModal,
    handleCheckForUpdate, handleDownloadUpdate, handleInstallUpdate,
    handleSkipUpdate, handleClearSkippedUpdate, handleOpenReleasePage,
  } = useProxySwitch();

  if (!snapshot) {
    return (
      <div className="app-shell" style={{ justifyContent: "center", alignItems: "center" }}>
        <div style={{ color: "var(--text-muted)", fontSize: 14 }}>
          正在读取 Windows 系统代理状态...
        </div>
      </div>
    );
  }

  const isSimpleMode = snapshot.config.settings.uiMode === "simple";

  return (
    <div className="app-shell">
      <Topbar
        uiMode={snapshot.config.settings.uiMode}
        busy={busy}
        updateState={updateState}
        onSwitchUiMode={handleSwitchUiMode}
        onRefreshOrReconcile={isSimpleMode ? handleReconcileSimpleNow : refreshSnapshot}
        onOpenSettings={() => setShowSettingsModal(true)}
        onOpenUpdateModal={() => setShowUpdateModal(true)}
      />

      {isSimpleMode ? (
        <SimpleModeView
          snapshot={snapshot}
          busy={busy}
          onSwitchUiMode={handleSwitchUiMode}
          onSelectProfileById={handleSelectProfileById}
          onToggleEnvSync={handleToggleEnvSync}
          onSyncEnvNow={handleSyncEnvNow}
          onClearEnvVars={handleClearEnvVars}
        />
      ) : (
        <>
          <StatusHero
            snapshot={snapshot}
            busy={busy}
            onCaptureSystem={handleCaptureSystem}
            onQuickDirect={handleQuickDirect}
            onToggleEnvSync={handleToggleEnvSync}
            onSyncEnvNow={handleSyncEnvNow}
            onClearEnvVars={handleClearEnvVars}
          />

          {showDiscoveryBanner && (
            <div className="discovery-banner">
              <div className="alert-text">
                <Radar size={16} style={{ flexShrink: 0 }} />
                <span>
                  发现 {discoveredRunning.length} 个正在运行且尚未录入的 VPN 端口（例如：
                  {discoveredRunning[0].name}{" "}
                  <span className="mono">
                    {formatProfileEndpoint(discoveredRunning[0].suggestedProfile)}
                  </span>
                  ）
                </span>
              </div>
              <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                <button
                  className="btn btn-primary"
                  style={{ padding: "5px 10px", fontSize: 12.5 }}
                  onClick={() => setShowScanModal(true)}
                >
                  查看并导入
                </button>
                <button
                  className="btn btn-ghost"
                  style={{ padding: "5px 10px", fontSize: 12.5 }}
                  onClick={dismissDiscovery}
                >
                  忽略
                </button>
              </div>
            </div>
          )}

          <div className="section-header">
            <div className="section-title">
              <span>网络预设方案</span>
              <span className="badge badge-slate">{snapshot.config.profiles.length}</span>
            </div>

            <div className="section-actions">
              <div className="search-box">
                <Search size={14} />
                <input
                  className="search-input"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                  placeholder="搜索名称或端口号..."
                />
              </div>
              <button
                className="btn"
                onClick={() => setShowScanModal(true)}
                disabled={busy}
                title="自动扫描本机正在运行的 VPN 与常见客户端配置端口"
              >
                <Radar size={14} />
                扫描 VPN
              </button>
              {snapshot.systemState.effectiveMode !== "direct" && (
                <button
                  className="btn"
                  onClick={handleCaptureSystem}
                  disabled={busy}
                  title="将当前系统正在使用的代理配置另存为预设"
                >
                  <Download size={14} />
                  捕获当前配置
                </button>
              )}
              <button
                className="btn btn-primary"
                onClick={() => {
                  setEditingProfile(null);
                  setShowProfileModal(true);
                }}
                disabled={busy}
              >
                <Plus size={14} />
                新建预设
              </button>
            </div>
          </div>

          <div className="profiles-scroll">
            <div className="profiles-grid">
              {filteredProfiles.map((profile) => (
                <ProfileCard
                  key={profile.id}
                  profile={profile}
                  isActive={snapshot.matchedProfileId === profile.id}
                  status={snapshot.portStatuses.find((s) => s.profileId === profile.id)}
                  onSelect={handleSelectProfile}
                  onEdit={(p) => {
                    setEditingProfile(p);
                    setShowProfileModal(true);
                  }}
                  onDuplicate={handleDuplicateProfile}
                  onDelete={handleDeleteProfile}
                />
              ))}
            </div>
          </div>
        </>
      )}

      {showProfileModal && (
        <ProfileModal
          initialProfile={editingProfile}
          onClose={() => setShowProfileModal(false)}
          onSave={handleSaveProfile}
        />
      )}

      {showScanModal && (
        <ScanVpnModal
          onClose={() => setShowScanModal(false)}
          onImported={handleImportDiscovered}
        />
      )}

      {showSettingsModal && (
        <SettingsModal
          snapshot={snapshot}
          updateState={updateState}
          onClose={() => setShowSettingsModal(false)}
          onUpdateSettings={handleUpdateSettings}
          onSyncEnvNow={handleSyncEnvNow}
          onClearEnvVars={handleClearEnvVars}
          onExport={handleExport}
          onImport={handleImport}
          onCheckForUpdate={handleCheckForUpdate}
          onOpenUpdateModal={() => setShowUpdateModal(true)}
          onClearSkippedUpdate={handleClearSkippedUpdate}
          onQuit={() => quitApp()}
        />
      )}

      {showUpdateModal && updateState && (
        <UpdateModal
          updateState={updateState}
          onClose={() => setShowUpdateModal(false)}
          onCheckNow={handleCheckForUpdate}
          onDownloadNow={handleDownloadUpdate}
          onInstallNow={handleInstallUpdate}
          onSkipVersion={handleSkipUpdate}
          onClearSkip={handleClearSkippedUpdate}
          onOpenReleasePage={handleOpenReleasePage}
        />
      )}

      <ToastStack toasts={toasts} onDismiss={dismissToast} />
    </div>
  );
}
