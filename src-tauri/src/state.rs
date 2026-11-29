use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use rpc_core::CancellationToken;

/// Shared runtime state: one cancellation token per in-flight job.
#[derive(Default)]
pub struct AppState {
    activity: Mutex<Activity>,
}

#[derive(Default)]
struct Activity {
    jobs: HashMap<String, CancellationToken>,
    installing: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ActivityConflict {
    #[error("正在安装更新，请等待应用重启。")]
    Installing,
    #[cfg(windows)]
    #[error("请等当前转换、分离或打包任务完成后再安装更新。")]
    JobsRunning,
}

#[cfg(windows)]
pub struct InstallPermit<'a>(&'a AppState);

#[cfg(windows)]
impl Drop for InstallPermit<'_> {
    fn drop(&mut self) {
        self.0.activity().installing = false;
    }
}

impl AppState {
    fn activity(&self) -> MutexGuard<'_, Activity> {
        self.activity.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn register(&self, job_id: &str) -> Result<CancellationToken, ActivityConflict> {
        let mut activity = self.activity();
        if activity.installing {
            return Err(ActivityConflict::Installing);
        }
        let token = CancellationToken::new();
        activity.jobs.insert(job_id.to_string(), token.clone());
        Ok(token)
    }

    #[cfg(windows)]
    pub fn begin_install(&self) -> Result<InstallPermit<'_>, ActivityConflict> {
        let mut activity = self.activity();
        if activity.installing {
            return Err(ActivityConflict::Installing);
        }
        if !activity.jobs.is_empty() {
            return Err(ActivityConflict::JobsRunning);
        }
        activity.installing = true;
        Ok(InstallPermit(self))
    }

    pub fn finish(&self, job_id: &str) {
        self.activity().jobs.remove(job_id);
    }

    pub fn cancel(&self, job_id: &str) -> bool {
        match self.activity().jobs.get(job_id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    pub fn cancel_all(&self) -> usize {
        let activity = self.activity();
        for token in activity.jobs.values() {
            token.cancel();
        }
        activity.jobs.len()
    }

    pub fn active_count(&self) -> usize {
        self.activity().jobs.len()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn an_active_job_prevents_installation_until_finished() {
        let state = AppState::default();
        state.register("convert").unwrap();

        assert!(matches!(
            state.begin_install(),
            Err(ActivityConflict::JobsRunning)
        ));
        state.finish("convert");
        assert!(state.begin_install().is_ok());
    }

    #[test]
    fn an_install_permit_blocks_jobs_until_released() {
        let state = AppState::default();
        let permit = state.begin_install().unwrap();

        assert!(matches!(
            state.register("split"),
            Err(ActivityConflict::Installing)
        ));
        drop(permit);
        assert!(state.register("split").is_ok());
    }
}
