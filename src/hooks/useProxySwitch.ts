import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import type { AppSnapshot, DiscoveredVpn, ToastItem } from "../types";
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
    void api.onStateUpdated((snap) => {
      setSnapshot(snap);
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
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
    filteredProfiles, toasts, dismissToast, ...actions,
  };
}
