#[cfg(test)]
use crate::models::AppSettings;
use crate::models::{AppConfig, AppSnapshot, UiMode};
use std::path::PathBuf;
pub struct AppRuntimeState {
    pub(crate) revision: u64,
    pub config: AppConfig,
    pub config_path: PathBuf,
    pub last_snapshot: Option<AppSnapshot>,
}

impl AppRuntimeState {
    // All config changes and writes to Windows are serialized by the same mutex.
    pub(crate) fn invalidate_scans(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn begin_scan(&mut self) -> Result<u64, String> {
        if self.config.settings.ui_mode != UiMode::Simple {
            return Err("已退出简易模式".into());
        }
        self.invalidate_scans();
        Ok(self.revision)
    }

    pub(crate) fn check_scan(&self, ticket: u64) -> Result<(), String> {
        if self.config.settings.ui_mode == UiMode::Simple && self.revision == ticket {
            Ok(())
        } else {
            Err("操作已更新，已忽略旧的检测结果".into())
        }
    }
}

#[cfg(test)]
mod revision_tests {
    use super::*;
    fn state() -> AppRuntimeState {
        AppRuntimeState {
            revision: 0,
            config_path: PathBuf::new(),
            last_snapshot: None,
            config: AppConfig {
                version: 1,
                last_applied_profile_id: None,
                profiles: vec![],
                settings: AppSettings::default(),
            },
        }
    }
    #[test]
    fn manual_change_prevents_stale_commit() {
        let mut st = state();
        let ticket = st.begin_scan().unwrap();
        st.invalidate_scans();
        assert!(st.check_scan(ticket).is_err());
    }
    #[test]
    fn standard_mode_rejects_start_and_commit() {
        let mut st = state();
        let ticket = st.begin_scan().unwrap();
        st.config.settings.ui_mode = UiMode::Standard;
        assert!(st.begin_scan().is_err());
        assert!(st.check_scan(ticket).is_err());
    }
    #[test]
    fn only_latest_scan_may_commit() {
        let mut st = state();
        let a = st.begin_scan().unwrap();
        let b = st.begin_scan().unwrap();
        assert!(st.check_scan(a).is_err());
        assert!(st.check_scan(b).is_ok());
    }
}
