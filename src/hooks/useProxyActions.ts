import { api } from "../api";
import type { AppSettings, AppSnapshot, ProxyProfile, ToastItem, UiMode } from "../types";

interface ActionContext {
  snapshot: AppSnapshot | null;
  setSnapshot: (next: AppSnapshot) => void;
  setBusy: (busy: boolean) => void;
  pushToast: (kind: ToastItem["kind"], title: string, detail?: string) => void;
  resetDiscovery: () => void;
}

export function useProxyActions({ snapshot, setSnapshot, setBusy, pushToast, resetDiscovery }: ActionContext) {
  const handleSelectProfile = async (profile: ProxyProfile) => {
    setBusy(true);
    try {
      const res = await api.applyProfile(profile.id);
      setSnapshot(res.snapshot);
      const envHint = res.envChanged
        ? profile.mode === "pac"
          ? "已同步清空旧代理环境变量（PAC 模式不写入环境变量）；已打开的应用需重启生效。"
          : profile.mode === "direct"
          ? "已同步清空用户环境变量；已打开的应用需重启生效。"
          : "已同步用户环境变量，已打开的终端/IDE（如 Antigravity）需重启后生效。"
        : undefined;
      if (res.portOccupiedBy) {
        pushToast(
          "warning",
          `端口正由「${res.portOccupiedBy}」占用`,
          `当前系统代理端口仍由「${res.portOccupiedBy}」承接流量，如需切换到「${profile.name}」请先关闭 ${res.portOccupiedBy} 并启动 ${profile.name}。`
        );
      } else if (res.portOfflineWarning) {
        pushToast(
          "warning",
          `已切换到「${profile.name}」，但端口未监听`,
          envHint
            ? `请确认对应的 VPN 客户端已启动。${envHint}`
            : "请确认对应的 VPN 客户端已启动，否则可能无法联网。"
        );
      } else {
        pushToast("success", `已切换到「${profile.name}」`, envHint);
      }
    } catch (err) {
      pushToast("error", "切换代理失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSelectProfileById = async (profileId: string) => {
    const profile = snapshot?.config.profiles.find((p) => p.id === profileId);
    if (profile) {
      await handleSelectProfile(profile);
    }
  };

  const handleSwitchUiMode = async (mode: UiMode) => {
    setBusy(true);
    try {
      const nextSnap = await api.setUiMode(mode);
      setSnapshot(nextSnap);
      pushToast(
        mode === "simple" ? "success" : "info",
        mode === "simple" ? "已切换到简易模式" : "已切换到标准模式",
        mode === "simple"
          ? "将自动检测运行中的 VPN 并同步系统代理与环境变量"
          : "已恢复完整预设管理界面"
      );
    } catch (err) {
      pushToast("error", "切换界面模式失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleReconcileSimpleNow = async () => {
    setBusy(true);
    try {
      const nextSnap = await api.reconcileSimpleNow();
      setSnapshot(nextSnap);
      if (nextSnap.runningVpns.length > 0) {
        const active = nextSnap.runningVpns.find((v) => v.active);
        pushToast(
          "success",
          active ? `已适配「${active.name}」` : `检测到 ${nextSnap.runningVpns.length} 个运行中的 VPN`,
          "系统代理与用户环境变量已保持对齐"
        );
      } else {
        pushToast("info", "未检测到运行中的 VPN", "已保持直连状态并清空代理环境变量");
      }
    } catch (err) {
      pushToast("error", "检测 VPN 状态失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleQuickDirect = async () => {
    setBusy(true);
    try {
      const res = await api.applyProfile("direct");
      setSnapshot(res.snapshot);
      pushToast(
        "info",
        "已关闭 Windows 系统代理（直连）",
        res.envChanged
          ? "已同步清空用户代理环境变量；已打开的软件需重启生效。"
          : undefined
      );
    } catch (err) {
      pushToast("error", "切回直连失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSaveProfile = async (profile: ProxyProfile) => {
    const nextSnap = await api.saveProfile(profile);
    setSnapshot(nextSnap);
    pushToast("success", `已保存预设「${profile.name}」`);
  };

  const handleDuplicateProfile = async (profile: ProxyProfile) => {
    setBusy(true);
    try {
      const nextSnap = await api.duplicateProfile(profile.id);
      setSnapshot(nextSnap);
      pushToast("success", `已复制预设「${profile.name}」`);
    } catch (err) {
      pushToast("error", "复制预设失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteProfile = async (profile: ProxyProfile) => {
    setBusy(true);
    try {
      const nextSnap = await api.deleteProfile(profile.id);
      setSnapshot(nextSnap);
      pushToast("info", `已删除预设「${profile.name}」`);
    } catch (err) {
      pushToast("error", "删除预设失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCaptureSystem = async () => {
    setBusy(true);
    try {
      const nextSnap = await api.importFromSystem();
      setSnapshot(nextSnap);
      pushToast("success", "已将当前系统代理捕获为新预设");
    } catch (err) {
      pushToast("warning", "无法捕获当前配置", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUpdateSettings = async (nextSettings: AppSettings) => {
    try {
      const prevSync = snapshot?.config.settings.syncEnvVars ?? true;
      const nextSnap = await api.updateSettings(nextSettings);
      setSnapshot(nextSnap);
      if (!prevSync && nextSettings.syncEnvVars) {
        pushToast(
          "success",
          "已开启环境变量自动同步并完成对齐",
          "已打开的终端或 IDE（如 Antigravity）需重启后生效"
        );
      }
    } catch (err) {
      pushToast("error", "更新设置失败", String(err));
    }
  };

  const handleToggleEnvSync = async (enabled: boolean) => {
    if (!snapshot) return;
    setBusy(true);
    try {
      const nextSnap = await api.updateSettings({
        ...snapshot.config.settings,
        syncEnvVars: enabled,
      });
      setSnapshot(nextSnap);
      if (enabled) {
        pushToast(
          "success",
          "已开启环境变量自动同步并完成对齐",
          "已打开的终端或 IDE（如 Antigravity）需重启后生效"
        );
      } else {
        pushToast("info", "已关闭环境变量自动同步");
      }
    } catch (err) {
      pushToast("error", "切换环境变量同步开关失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSyncEnvNow = async () => {
    setBusy(true);
    try {
      const nextSnap = await api.syncEnvNow();
      setSnapshot(nextSnap);
      pushToast(
        "success",
        "用户环境变量已同步到当前系统代理",
        "已打开的终端或 IDE（如 Antigravity）需重启后生效"
      );
    } catch (err) {
      pushToast("error", "同步环境变量失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleClearEnvVars = async () => {
    const willPauseSync =
      (snapshot?.config.settings.syncEnvVars ?? false) &&
      snapshot?.systemState.effectiveMode === "manual";
    setBusy(true);
    try {
      const nextSnap = await api.clearEnvVars();
      setSnapshot(nextSnap);
      pushToast(
        "info",
        "已清空代理环境变量",
        willPauseSync
          ? "已同步暂停自动同步（防止被重新写入），已打开的软件需重启生效"
          : "已清理 HTTP_PROXY / HTTPS_PROXY / ALL_PROXY / NO_PROXY，已打开的软件需重启生效"
      );
    } catch (err) {
      pushToast("error", "清空环境变量失败", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleExport = async () => {
    try {
      const savedPath = await api.exportProfilesDialog();
      if (savedPath) {
        pushToast("success", "预设配置已导出", savedPath);
      }
    } catch (err) {
      pushToast("error", "导出失败", String(err));
    }
  };

  const handleImport = async () => {
    try {
      const res = await api.importProfilesDialog();
      if (res) {
        setSnapshot(res.snapshot);
        pushToast(
          "success",
          "预设导入完成",
          `新增 ${res.addedCount} 个，更新 ${res.updatedCount} 个`
        );
      }
    } catch (err) {
      pushToast("error", "导入失败", String(err));
    }
  };

  const handleImportDiscovered = async (profiles: ProxyProfile[]) => {
    const res = await api.importDiscoveredProfiles(profiles);
    setSnapshot(res.snapshot);
    resetDiscovery();
    pushToast("success", `已导入 ${res.addedCount} 个 VPN 代理预设`);
  };

  return {
    handleSelectProfile,
    handleSelectProfileById,
    handleSwitchUiMode,
    handleReconcileSimpleNow,
    handleQuickDirect,
    handleSaveProfile,
    handleDuplicateProfile,
    handleDeleteProfile,
    handleCaptureSystem,
    handleUpdateSettings,
    handleToggleEnvSync,
    handleSyncEnvNow,
    handleClearEnvVars,
    handleExport,
    handleImport,
    handleImportDiscovered,
    quitApp: api.quitApp,
  };
}
