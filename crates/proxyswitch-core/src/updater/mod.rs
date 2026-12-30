pub mod install;
pub mod network;
pub mod version;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::config_store::save_config;
use crate::controller::{CoreEvent, EventSink};
use crate::edition::AppEdition;
use crate::models::ProxyMode;
use crate::state::AppRuntimeState;

pub use install::InstallKind;
use install::{
    apply_downloaded_update, detect_install_kind, expected_asset_name, open_external_url,
    ApplyOutcome,
};
use network::{
    current_system_proxy_mode, download_and_verify_file, fetch_latest_release, fetch_sha256_sums,
    verify_existing_file_sha256, ReleaseInfo,
};
use version::{
    build_download_url, is_newer_version, normalize_mirror_prefix, official_asset_url,
    DEFAULT_RELEASES_URL,
};

const INITIAL_CHECK_DELAY_SECS: u64 = 5;
const PERIODIC_CHECK_INTERVAL_SECS: u64 = 6 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Applying,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub phase: UpdatePhase,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub install_kind: InstallKind,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub downloaded_path: Option<String>,
    pub sha256_verified: bool,
    pub sha256: Option<String>,
    pub sha256_from_mirror: bool,
    pub used_mirror: bool,
    pub skipped: bool,
    pub last_checked_at: Option<u64>,
    pub error: Option<String>,
    pub action_hint: Option<String>,
}

impl UpdateState {
    fn initial(edition: AppEdition) -> Self {
        Self {
            phase: UpdatePhase::Idle,
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            latest_version: None,
            release_url: None,
            release_notes: None,
            published_at: None,
            asset_name: None,
            install_kind: detect_install_kind(edition),
            downloaded_bytes: 0,
            total_bytes: None,
            downloaded_path: None,
            sha256_verified: false,
            sha256: None,
            sha256_from_mirror: false,
            used_mirror: false,
            skipped: false,
            last_checked_at: None,
            error: None,
            action_hint: None,
        }
    }
}

struct UpdateInner {
    state: UpdateState,
    latest_release: Option<ReleaseInfo>,
    expected_sha256: Option<String>,
    busy: bool,
}

pub struct UpdateManager {
    edition: AppEdition,
    cache_dir: PathBuf,
    inner: Mutex<UpdateInner>,
    pending_retry_on_proxy: AtomicBool,
}

impl UpdateManager {
    pub fn new(edition: AppEdition, cache_dir: PathBuf) -> Self {
        Self {
            edition,
            cache_dir,
            inner: Mutex::new(UpdateInner {
                state: UpdateState::initial(edition),
                latest_release: None,
                expected_sha256: None,
                busy: false,
            }),
            pending_retry_on_proxy: AtomicBool::new(false),
        }
    }

    pub fn edition(&self) -> AppEdition {
        self.edition
    }

    pub fn snapshot(&self) -> UpdateState {
        self.inner
            .lock()
            .map(|g| g.state.clone())
            .unwrap_or_else(|_| UpdateState::initial(self.edition))
    }

    pub fn sync_skipped_from_settings(&self, skipped_version: Option<&str>) -> Option<UpdateState> {
        let mut guard = self.inner.lock().ok()?;
        let new_skipped = guard
            .state
            .latest_version
            .as_deref()
            .is_some_and(|v| skipped_version == Some(v));
        if guard.state.skipped == new_skipped {
            return None;
        }
        guard.state.skipped = new_skipped;
        Some(guard.state.clone())
    }

    fn update_cache_root(&self) -> PathBuf {
        self.cache_dir.join("updates")
    }

    fn emit_state(&self, sink: &EventSink, state: UpdateState) {
        sink(CoreEvent::UpdateStateChanged(state));
    }

    fn read_update_prefs(&self, runtime: &Mutex<AppRuntimeState>) -> (bool, Option<String>, Option<String>) {
        let Ok(guard) = runtime.lock() else {
            return (true, None, None);
        };
        let auto_update = guard.config.settings.auto_update;
        let mirror = normalize_mirror_prefix(&guard.config.settings.update_mirror_url)
            .ok()
            .flatten();
        let skipped = guard.config.settings.skipped_update_version.clone();
        (auto_update, mirror, skipped)
    }

    async fn perform_download(
        &self,
        sink: &EventSink,
        release: ReleaseInfo,
        mirror_prefix: Option<String>,
    ) -> Result<UpdateState, String> {
        let install_kind = detect_install_kind(self.edition);
        let asset_name = expected_asset_name(self.edition, install_kind, &release.version)
            .ok_or_else(|| "当前平台暂无自动安装包，请前往 GitHub Release 手动下载".to_string())?;

        let (sums, sha_from_mirror) = fetch_sha256_sums(&release, mirror_prefix.as_deref()).await?;
        let expected_sha = sums
            .get(&asset_name)
            .cloned()
            .ok_or_else(|| format!("SHA256SUMS.txt 中缺少 {} 的校验值", asset_name))?;

        let cache_root = self.update_cache_root();
        cleanup_old_update_cache(&cache_root, Some(&release.version));
        let dest_path = cache_root.join(format!("v{}", release.version)).join(&asset_name);

        if dest_path.is_file() && verify_existing_file_sha256(&dest_path, &expected_sha) {
            let len = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
            let ready = {
                let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
                guard.state.phase = UpdatePhase::Ready;
                guard.state.asset_name = Some(asset_name);
                guard.state.downloaded_bytes = len;
                guard.state.total_bytes = Some(len);
                guard.state.downloaded_path = Some(dest_path.to_string_lossy().to_string());
                guard.state.sha256_verified = true;
                guard.state.sha256 = Some(expected_sha.clone());
                guard.state.sha256_from_mirror = sha_from_mirror;
                guard.state.error = None;
                guard.expected_sha256 = Some(expected_sha);
                guard.state.clone()
            };
            self.emit_state(sink, ready.clone());
            return Ok(ready);
        }

        let official_url = release
            .asset_urls
            .get(&asset_name)
            .filter(|u| u.starts_with("https://github.com/"))
            .cloned()
            .unwrap_or_else(|| official_asset_url(&release.tag_name, &asset_name));
        let used_mirror = mirror_prefix.is_some();
        let download_url = build_download_url(&official_url, mirror_prefix.as_deref());

        let downloading_state = {
            let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
            guard.state.phase = UpdatePhase::Downloading;
            guard.state.asset_name = Some(asset_name.clone());
            guard.state.downloaded_bytes = 0;
            guard.state.total_bytes = None;
            guard.state.downloaded_path = None;
            guard.state.sha256_verified = false;
            guard.state.sha256 = Some(expected_sha.clone());
            guard.state.sha256_from_mirror = sha_from_mirror;
            guard.state.used_mirror = used_mirror;
            guard.state.error = None;
            guard.state.action_hint = None;
            guard.expected_sha256 = Some(expected_sha.clone());
            guard.state.clone()
        };
        self.emit_state(sink, downloading_state);

        let download_res =
            download_and_verify_file(&download_url, &dest_path, &expected_sha, |done, total| {
                let snap = if let Ok(mut guard) = self.inner.lock() {
                    guard.state.downloaded_bytes = done;
                    guard.state.total_bytes = total;
                    Some(guard.state.clone())
                } else {
                    None
                };
                if let Some(s) = snap {
                    self.emit_state(sink, s);
                }
            })
            .await;

        download_res?;
        let size = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
        let ready = {
            let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
            guard.state.phase = UpdatePhase::Ready;
            guard.state.downloaded_bytes = size;
            guard.state.total_bytes = Some(size);
            guard.state.downloaded_path = Some(dest_path.to_string_lossy().to_string());
            guard.state.sha256_verified = true;
            guard.state.error = None;
            guard.state.clone()
        };
        self.emit_state(sink, ready.clone());
        Ok(ready)
    }

    pub async fn run_check_flow(
        &self,
        runtime: &Mutex<AppRuntimeState>,
        sink: &EventSink,
        manual: bool,
    ) -> Result<UpdateState, String> {
        let (auto_update, mirror_prefix, skipped_version) = self.read_update_prefs(runtime);
        if !manual && !auto_update {
            return Ok(self.snapshot());
        }

        let (checking_state, prev_phase_snapshot) = {
            let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
            if guard.busy {
                return Ok(guard.state.clone());
            }
            guard.busy = true;
            let prev = guard.state.clone();
            guard.state.phase = UpdatePhase::Checking;
            guard.state.error = None;
            guard.state.action_hint = None;
            (guard.state.clone(), prev)
        };
        self.emit_state(sink, checking_state);

        let result: Result<UpdateState, String> = async {
            let proxy_mode_before = current_system_proxy_mode();
            let (release, _used_proxy) = match fetch_latest_release(mirror_prefix.as_deref()).await
            {
                Ok(r) => r,
                Err(err) => {
                    if !manual && proxy_mode_before == ProxyMode::Direct {
                        self.pending_retry_on_proxy.store(true, Ordering::Release);
                    }
                    return Err(err);
                }
            };
            self.pending_retry_on_proxy.store(false, Ordering::Release);

            let now = unix_now();
            let current = env!("CARGO_PKG_VERSION");
            if !is_newer_version(current, &release.version) {
                cleanup_old_update_cache(&self.update_cache_root(), None);
                let state = {
                    let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
                    guard.latest_release = None;
                    guard.expected_sha256 = None;
                    guard.state.phase = UpdatePhase::UpToDate;
                    guard.state.latest_version = Some(release.version);
                    guard.state.release_url = Some(release.html_url);
                    guard.state.release_notes = None;
                    guard.state.published_at = release.published_at;
                    guard.state.asset_name = None;
                    guard.state.downloaded_bytes = 0;
                    guard.state.total_bytes = None;
                    guard.state.downloaded_path = None;
                    guard.state.sha256_verified = false;
                    guard.state.sha256 = None;
                    guard.state.skipped = false;
                    guard.state.last_checked_at = Some(now);
                    guard.state.error = None;
                    guard.state.clone()
                };
                self.emit_state(sink, state.clone());
                return Ok(state);
            }

            let is_skipped = skipped_version.as_deref() == Some(release.version.as_str());
            let install_kind = detect_install_kind(self.edition);
            let asset_name = expected_asset_name(self.edition, install_kind, &release.version);

            if prev_phase_snapshot.phase == UpdatePhase::Ready
                && prev_phase_snapshot.latest_version.as_deref() == Some(release.version.as_str())
                && prev_phase_snapshot.sha256_verified
                && prev_phase_snapshot
                    .downloaded_path
                    .as_deref()
                    .is_some_and(|p| Path::new(p).is_file())
            {
                let kept = {
                    let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
                    guard.latest_release = Some(release.clone());
                    guard.state = prev_phase_snapshot.clone();
                    guard.state.phase = UpdatePhase::Ready;
                    guard.state.release_url = Some(release.html_url);
                    if !release.body.is_empty() {
                        guard.state.release_notes = Some(release.body);
                    }
                    guard.state.published_at =
                        release.published_at.or(guard.state.published_at.clone());
                    guard.state.skipped = is_skipped;
                    guard.state.last_checked_at = Some(now);
                    guard.state.error = None;
                    guard.state.clone()
                };
                self.emit_state(sink, kept.clone());
                return Ok(kept);
            }

            let available = {
                let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
                guard.latest_release = Some(release.clone());
                guard.expected_sha256 = None;
                guard.state.phase = UpdatePhase::Available;
                guard.state.latest_version = Some(release.version.clone());
                guard.state.release_url = Some(release.html_url.clone());
                guard.state.release_notes = if release.body.is_empty() {
                    None
                } else {
                    Some(release.body.clone())
                };
                guard.state.published_at = release.published_at.clone();
                guard.state.asset_name = asset_name.clone();
                guard.state.install_kind = install_kind;
                guard.state.downloaded_bytes = 0;
                guard.state.total_bytes = None;
                guard.state.downloaded_path = None;
                guard.state.sha256_verified = false;
                guard.state.sha256 = None;
                guard.state.sha256_from_mirror = false;
                guard.state.used_mirror = false;
                guard.state.skipped = is_skipped;
                guard.state.last_checked_at = Some(now);
                guard.state.error = None;
                guard.state.action_hint = None;
                guard.state.clone()
            };
            self.emit_state(sink, available.clone());

            if !is_skipped && auto_update && asset_name.is_some() {
                return self.perform_download(sink, release, mirror_prefix).await;
            }
            Ok(available)
        }
        .await;

        let final_state = match result {
            Ok(s) => {
                if let Ok(mut guard) = self.inner.lock() {
                    guard.busy = false;
                }
                s
            }
            Err(err) => {
                let s = if let Ok(mut guard) = self.inner.lock() {
                    guard.busy = false;
                    guard.state.phase = UpdatePhase::Error;
                    guard.state.last_checked_at = Some(unix_now());
                    guard.state.error = Some(err);
                    guard.state.clone()
                } else {
                    UpdateState::initial(self.edition)
                };
                self.emit_state(sink, s.clone());
                s
            }
        };

        Ok(final_state)
    }

    pub async fn download_update_now(
        &self,
        runtime: &Mutex<AppRuntimeState>,
        sink: &EventSink,
    ) -> Result<UpdateState, String> {
        let release = {
            let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
            if guard.busy {
                return Ok(guard.state.clone());
            }
            let Some(rel) = guard.latest_release.clone() else {
                return Err("暂无可下载的新版本，请先检查更新".to_string());
            };
            guard.busy = true;
            rel
        };
        let (_, mirror_prefix, _) = self.read_update_prefs(runtime);
        let res = self.perform_download(sink, release, mirror_prefix).await;
        match res {
            Ok(s) => {
                if let Ok(mut guard) = self.inner.lock() {
                    guard.busy = false;
                }
                Ok(s)
            }
            Err(err) => {
                let s = if let Ok(mut guard) = self.inner.lock() {
                    guard.busy = false;
                    guard.state.phase = UpdatePhase::Error;
                    guard.state.error = Some(err.clone());
                    guard.state.clone()
                } else {
                    UpdateState::initial(self.edition)
                };
                self.emit_state(sink, s);
                Err(err)
            }
        }
    }

    pub fn install_downloaded_update(&self, sink: &EventSink) -> Result<UpdateState, String> {
        let (applying_state, kind, downloaded_path, expected_sha) = {
            let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
            if guard.state.phase != UpdatePhase::Ready || !guard.state.sha256_verified {
                return Err("更新包尚未完成下载与校验".to_string());
            }
            let path_str = guard
                .state
                .downloaded_path
                .clone()
                .ok_or_else(|| "未找到已下载的更新包路径".to_string())?;
            let sha = guard
                .expected_sha256
                .clone()
                .or_else(|| guard.state.sha256.clone())
                .ok_or_else(|| "缺少更新包 SHA-256 校验值".to_string())?;
            guard.state.phase = UpdatePhase::Applying;
            guard.state.error = None;
            (
                guard.state.clone(),
                guard.state.install_kind,
                PathBuf::from(path_str),
                sha,
            )
        };
        self.emit_state(sink, applying_state);

        match apply_downloaded_update(kind, &downloaded_path, &expected_sha) {
            Ok(ApplyOutcome::ExitApp) => {
                let snapshot = self.snapshot();
                let sink_exit = Arc::clone(sink);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(220));
                    sink_exit(CoreEvent::RequestExit);
                });
                Ok(snapshot)
            }
            Ok(ApplyOutcome::StayOpen { hint }) => {
                let s = {
                    let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
                    guard.state.phase = UpdatePhase::Ready;
                    guard.state.action_hint = Some(hint);
                    guard.state.clone()
                };
                self.emit_state(sink, s.clone());
                Ok(s)
            }
            Err(err) => {
                let s = {
                    let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
                    guard.state.phase = UpdatePhase::Error;
                    guard.state.error = Some(err.clone());
                    guard.state.clone()
                };
                self.emit_state(sink, s);
                Err(err)
            }
        }
    }

    pub fn skip_update_version(
        &self,
        runtime: &Mutex<AppRuntimeState>,
        sink: &EventSink,
        version: Option<String>,
    ) -> Result<UpdateState, String> {
        let cleaned = version
            .map(|v| v.trim().trim_start_matches(['v', 'V']).to_string())
            .filter(|v| !v.is_empty());

        {
            let mut guard = runtime.lock().map_err(|_| "状态锁异常".to_string())?;
            guard.config.settings.skipped_update_version = cleaned.clone();
            save_config(&guard.config_path, &guard.config)?;
        }

        let updated = {
            let mut guard = self.inner.lock().map_err(|_| "更新状态锁异常".to_string())?;
            guard.state.skipped = guard
                .state
                .latest_version
                .as_deref()
                .is_some_and(|v| cleaned.as_deref() == Some(v));
            guard.state.clone()
        };
        self.emit_state(sink, updated.clone());
        Ok(updated)
    }

    pub fn open_update_release_page(&self, url: Option<String>) -> Result<(), String> {
        let target = url
            .filter(|u| !u.trim().is_empty())
            .or_else(|| self.snapshot().release_url)
            .unwrap_or_else(|| DEFAULT_RELEASES_URL.to_string());
        open_external_url(&target)
    }

    pub fn notify_proxy_state(
        self: &Arc<Self>,
        runtime: Arc<Mutex<AppRuntimeState>>,
        sink: EventSink,
        rt: tokio::runtime::Handle,
        mode: ProxyMode,
    ) {
        if mode == ProxyMode::Direct {
            return;
        }
        if !self.pending_retry_on_proxy.swap(false, Ordering::AcqRel) {
            return;
        }
        let mgr = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            let (auto_update, _, _) = mgr.read_update_prefs(&runtime);
            if auto_update {
                rt.spawn(async move {
                    let _ = mgr.run_check_flow(&runtime, &sink, false).await;
                });
            }
        });
    }

    pub fn spawn_scheduler(
        self: &Arc<Self>,
        runtime: Arc<Mutex<AppRuntimeState>>,
        sink: EventSink,
        rt: tokio::runtime::Handle,
    ) {
        let mgr = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(INITIAL_CHECK_DELAY_SECS));
            loop {
                let (auto_update, _, _) = mgr.read_update_prefs(&runtime);
                if auto_update {
                    let mgr_run = Arc::clone(&mgr);
                    let rt_run = Arc::clone(&runtime);
                    let sink_run = Arc::clone(&sink);
                    rt.spawn(async move {
                        let _ = mgr_run.run_check_flow(&rt_run, &sink_run, false).await;
                    });
                }
                std::thread::sleep(Duration::from_secs(PERIODIC_CHECK_INTERVAL_SECS));
            }
        });
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cleanup_old_update_cache(cache_root: &Path, keep_version: Option<&str>) {
    let Ok(entries) = fs::read_dir(cache_root) else {
        return;
    };
    let keep_dir = keep_version.map(|v| format!("v{}", v));
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if keep_dir.as_deref() != Some(name.as_str()) {
                let _ = fs::remove_dir_all(&path);
            }
        } else if name.ends_with(".part") {
            let _ = fs::remove_file(&path);
        }
    }
}
