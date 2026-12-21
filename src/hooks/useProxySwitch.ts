import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import type { AppSnapshot, DiscoveredVpn, ToastItem, UpdateState } from "../types";
import { useProxyActions } from "./useProxyActions";

export function useProxySwitch() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [busy, setBusy] = useState(false);
  const [search, setSearch] = useState("");
  const [discoveredRunning, setDiscoveredRunning] = useState<DiscoveredVpn[]>([]);
  const [dismissedDiscoveryKey, setDismissedDiscoveryKey] = useState<string | null>(null);
  const discoveryRequest = useRef(0);
  const lastDiscoveryCheckRef = useRef<number>(0);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [updateState, setUpdateState] = useState<UpdateState | null>(null);
  const [showUpdateModal, setShowUpdateModal] = useState(false);

  const pushToast = useCallback(
    (kind: ToastItem["kind"], title: string, detail?: string) => {
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      setToasts((prev) => [...prev.slice(-3), { id, kind, title, detail }]);
      window.setTimeout(() => {
        setToasts((prev) => prev.filter((t) => t.id !== id));
      }, 4200);
    },
    []
  );

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const checkRunningDiscovery = useCallback(async (force = false) => {
    const now = Date.now();
    if (!force && now - lastDiscoveryCheckRef.current < 15_000) {
      return;
    }
    lastDiscoveryCheckRef.current = now;
    const request = ++discoveryRequest.current;
    try {
      const report = await api.scanVpns(false);
      const untracked = report.items.filter(
        (item) => item.running && !item.alreadyExists
      );
      if (request === discoveryRequest.current) setDiscoveredRunning(untracked);
    } catch {
      // Ignore silent background discovery errors
    }
  }, []);

  const refreshSnapshot = useCallback(async () => {
    setBusy(true);
    try {
      const snap = await api.getSnapshot();
      setSnapshot(snap);
      if (snap.config.settings.uiMode === "standard") void checkRunningDiscovery(false);
    } catch (err) {
      pushToast("error", "读取系统代理状态失败", String(err));
    } finally {
      setBusy(false);
    }
  }, [pushToast, checkRunningDiscovery]);

  // Initial load + background state-updated listener + focus refresh
  useEffect(() => {
    void refreshSnapshot();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;
    let unlistenOpenUpdate: (() => void) | undefined;

    void api.onStateUpdated((snap) => {
      setSnapshot(snap);
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    void api.getUpdateState().then((st) => {
      if (!disposed) setUpdateState(st);
    }).catch(() => {});

    void api.onUpdateStateChanged((st) => {
      if (!disposed) setUpdateState(st);
    }).then((fn) => {
      if (disposed) fn();
      else unlistenUpdate = fn;
    });

    void api.onOpenUpdateModal(() => {
      if (!disposed) setShowUpdateModal(true);
    }).then((fn) => {
      if (disposed) fn();
      else unlistenOpenUpdate = fn;
    });

    const onFocus = () => {
      void api.getSnapshot().then((snap) => {
        if (disposed) return;
        setSnapshot(snap);
        if (snap.config.settings.uiMode === "standard") void checkRunningDiscovery(false);
      }).catch(() => {});
    };
    window.addEventListener("focus", onFocus);

    return () => {
      disposed = true;
      unlisten?.();
      unlistenUpdate?.();
      unlistenOpenUpdate?.();
      window.removeEventListener("focus", onFocus);
    };
  }, [refreshSnapshot, checkRunningDiscovery]);

  // Apply theme setting (light / dark / system)
  const themeSetting = snapshot?.config.settings.theme ?? "system";
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const effective =
        themeSetting === "system" ? (mq.matches ? "dark" : "light") : themeSetting;
      document.documentElement.setAttribute("data-theme", effective);
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [themeSetting]);

  const discoveryKey = useMemo(
    () => discoveredRunning.map((d) => d.scanId).join("|"),
    [discoveredRunning]
  );
  const showDiscoveryBanner =
    discoveredRunning.length > 0 && discoveryKey !== dismissedDiscoveryKey;

  const filteredProfiles = useMemo(() => {
    if (!snapshot) return [];
    const q = search.trim().toLowerCase();
    if (!q) return snapshot.config.profiles;
    return snapshot.config.profiles.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        (p.appIdentity?.appName.toLowerCase().includes(q) ?? false) ||
        (p.appIdentity?.coreName.toLowerCase().includes(q) ?? false) ||
        (p.manual?.host.toLowerCase().includes(q) ?? false) ||
        String(p.manual?.port ?? "").includes(q) ||
        (p.pac?.url.toLowerCase().includes(q) ?? false)
    );
  }, [snapshot, search]);

  const handleCheckForUpdate = useCallback(async () => {
    try {
      const next = await api.checkForUpdate(true);
      setUpdateState(next);
      if (next.phase === "upToDate") {
        pushToast("success", "当前已是最新版本", `v${next.currentVersion}`);
      } else if (next.phase === "ready" && next.latestVersion) {
        pushToast("success", `新版本 v${next.latestVersion} 已就绪`, "校验通过，点击即可更新");
      } else if (next.phase === "available" && next.latestVersion) {
        pushToast("info", `发现新版本 v${next.latestVersion}`, "可在更新详情中下载或查看");
      } else if (next.phase === "error" && next.error) {
        pushToast("error", "检查更新失败", next.error);
      }
    } catch (err) {
      pushToast("error", "检查更新失败", String(err));
    }
  }, [pushToast]);

  const handleDownloadUpdate = useCallback(async () => {
    try {
      const next = await api.downloadUpdateNow();
      setUpdateState(next);
      if (next.phase === "ready" && next.latestVersion) {
        pushToast("success", `v${next.latestVersion} 下载校验完成`, "点击「立即重启更新」或「打开安装包」");
      }
    } catch (err) {
      pushToast("error", "下载更新失败", String(err));
    }
  }, [pushToast]);

  const handleInstallUpdate = useCallback(async () => {
    try {
      const next = await api.installDownloadedUpdate();
      setUpdateState(next);
      if (next.actionHint) {
        pushToast("info", "安装包已打开", "请按提示完成安装");
      }
    } catch (err) {
      pushToast("error", "应用更新失败", String(err));
    }
  }, [pushToast]);

  const handleSkipUpdate = useCallback(async (version: string) => {
    try {
      const next = await api.skipUpdateVersion(version);
      setUpdateState(next);
      setShowUpdateModal(false);
      pushToast("info", `已跳过 v${version}`, "可在设置中随时取消跳过");
    } catch (err) {
      pushToast("error", "跳过版本失败", String(err));
    }
  }, [pushToast]);

  const handleClearSkippedUpdate = useCallback(async () => {
    try {
      const next = await api.skipUpdateVersion(null);
      setUpdateState(next);
      pushToast("success", "已恢复更新提醒");
    } catch (err) {
      pushToast("error", "取消跳过失败", String(err));
    }
  }, [pushToast]);

  const handleOpenReleasePage = useCallback(async (url?: string) => {
    try {
      await api.openUpdateReleasePage(url);
    } catch (err) {
      pushToast("error", "打开 Release 页面失败", String(err));
    }
  }, [pushToast]);

  const actions = useProxyActions({
    snapshot, setSnapshot, setBusy, pushToast,
    resetDiscovery: () => {
      discoveryRequest.current++;
      setDiscoveredRunning([]);
      setDismissedDiscoveryKey(null);
    },
  });
  return {
    snapshot, busy, search, setSearch, refreshSnapshot, discoveredRunning,
    showDiscoveryBanner, dismissDiscovery: () => setDismissedDiscoveryKey(discoveryKey),
    filteredProfiles, toasts, dismissToast,
    updateState, showUpdateModal, setShowUpdateModal,
    handleCheckForUpdate, handleDownloadUpdate, handleInstallUpdate,
    handleSkipUpdate, handleClearSkippedUpdate, handleOpenReleasePage,
    ...actions,
  };
}
