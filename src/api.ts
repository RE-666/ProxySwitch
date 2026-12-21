import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  AppSnapshot,
  ApplyResult,
  ImportResult,
  ProfileStatus,
  ProxyProfile,
  ScanReport,
  UiMode,
  UpdateState,
} from "./types";

export const api = {
  getSnapshot: (): Promise<AppSnapshot> => invoke("get_snapshot"),
  applyProfile: (profileId: string): Promise<ApplyResult> =>
    invoke("apply_profile", { profileId }),
  saveProfile: (profile: ProxyProfile): Promise<AppSnapshot> =>
    invoke("save_profile", { profile }),
  deleteProfile: (profileId: string): Promise<AppSnapshot> =>
    invoke("delete_profile", { profileId }),
  duplicateProfile: (profileId: string): Promise<AppSnapshot> =>
    invoke("duplicate_profile", { profileId }),
  importFromSystem: (name?: string): Promise<AppSnapshot> =>
    invoke("import_from_system", { name: name ?? null }),
  testProfilePorts: (profile: ProxyProfile): Promise<ProfileStatus> =>
    invoke("test_profile_ports", { profile }),
  updateSettings: (settings: AppSettings): Promise<AppSnapshot> =>
    invoke("update_settings", { settings }),
  setUiMode: (mode: UiMode): Promise<AppSnapshot> =>
    invoke("set_ui_mode", { mode }),
  reconcileSimpleNow: (): Promise<AppSnapshot> =>
    invoke("reconcile_simple_now"),
  syncEnvNow: (): Promise<AppSnapshot> => invoke("sync_env_now"),
  clearEnvVars: (): Promise<AppSnapshot> => invoke("clear_env_vars"),
  exportProfilesDialog: (): Promise<string | null> =>
    invoke("export_profiles_dialog"),
  importProfilesDialog: (): Promise<ImportResult | null> =>
    invoke("import_profiles_dialog"),
  scanVpns: (includeConfigs: boolean): Promise<ScanReport> =>
    invoke("scan_vpns", { includeConfigs }),
  importDiscoveredProfiles: (profiles: ProxyProfile[]): Promise<ImportResult> =>
    invoke("import_discovered_profiles", { profiles }),
  quitApp: (): Promise<void> => invoke("quit_app"),
  getUpdateState: (): Promise<UpdateState> => invoke("get_update_state"),
  checkForUpdate: (manual: boolean): Promise<UpdateState> =>
    invoke("check_for_update", { manual }),
  downloadUpdateNow: (): Promise<UpdateState> => invoke("download_update_now"),
  installDownloadedUpdate: (): Promise<UpdateState> =>
    invoke("install_downloaded_update"),
  skipUpdateVersion: (version: string | null): Promise<UpdateState> =>
    invoke("skip_update_version", { version }),
  openUpdateReleasePage: (url?: string): Promise<void> =>
    invoke("open_update_release_page", { url: url ?? null }),
  onStateUpdated: (cb: (snapshot: AppSnapshot) => void): Promise<UnlistenFn> =>
    listen<AppSnapshot>("state-updated", (event) => cb(event.payload)),
  onUpdateStateChanged: (cb: (state: UpdateState) => void): Promise<UnlistenFn> =>
    listen<UpdateState>("update-state-changed", (event) => cb(event.payload)),
  onOpenUpdateModal: (cb: () => void): Promise<UnlistenFn> =>
    listen("open-update-modal", () => cb()),
};
