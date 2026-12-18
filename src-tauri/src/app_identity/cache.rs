#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use std::sync::Mutex;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use super::*;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use super::normalize_app_key;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};

#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
struct Entry<T> {
    stamp: Option<(SystemTime, u64)>,
    value: T,
    retry_after: Option<Instant>,
}

#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
pub(super) struct FileCache<T>(Mutex<HashMap<String, Entry<T>>>);

#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
impl<T: Clone> FileCache<T> {
    pub(super) fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }

    pub(super) fn get(
        &self,
        path: &str,
        load: impl FnOnce() -> T,
        usable: impl FnOnce(&T) -> bool,
    ) -> T {
        let key = normalize_app_key(path);
        let stamp = std::fs::metadata(path)
            .ok()
            .and_then(|m| Some((m.modified().ok()?, m.len())));
        if let Ok(cache) = self.0.lock() {
            if let Some(entry) = cache.get(&key) {
                if entry.stamp == stamp && entry.retry_after.is_none_or(|t| Instant::now() < t) {
                    return entry.value.clone();
                }
            }
        }
        // Never hold the cache lock across calls to the shell or version APIs.
        let value = load();
        let retry_after =
            (stamp.is_none() || !usable(&value)).then(|| Instant::now() + Duration::from_secs(10));
        if let Ok(mut cache) = self.0.lock() {
            if cache.len() >= 256 && !cache.contains_key(&key) {
                if let Some(old) = cache.keys().next().cloned() {
                    cache.remove(&old);
                }
            }
            cache.insert(
                key,
                Entry {
                    stamp,
                    value: value.clone(),
                    retry_after,
                },
            );
        }
        value
    }
}

#[test]
fn cache_retries_failed_extraction_and_reuses_success() {
    let cache = FileCache::new();
    let exe = std::env::current_exe().unwrap();
    let path = exe.to_str().unwrap();
    assert_eq!(cache.get(path, || None, Option::is_some), None);
    cache
        .0
        .lock()
        .unwrap()
        .get_mut(&normalize_app_key(path))
        .unwrap()
        .retry_after = Some(Instant::now());
    assert_eq!(cache.get(path, || Some(42), Option::is_some), Some(42));
    assert_eq!(
        cache.get(path, || panic!("cache miss"), Option::is_some),
        Some(42)
    );
    cache
        .0
        .lock()
        .unwrap()
        .get_mut(&normalize_app_key(path))
        .unwrap()
        .stamp = None;
    assert_eq!(cache.get(path, || Some(43), Option::is_some), Some(43));
}
