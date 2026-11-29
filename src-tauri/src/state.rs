use std::collections::HashMap;
use std::sync::Mutex;

use rpc_core::CancellationToken;

/// Shared runtime state: one cancellation token per in-flight job.
#[derive(Default)]
pub struct AppState {
    jobs: Mutex<HashMap<String, CancellationToken>>,
}

impl AppState {
    pub fn register(&self, job_id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.insert(job_id.to_string(), token.clone());
        token
    }

    pub fn finish(&self, job_id: &str) {
        let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        jobs.remove(job_id);
    }

    pub fn cancel(&self, job_id: &str) -> bool {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        match jobs.get(job_id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    pub fn cancel_all(&self) -> usize {
        let jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
        for token in jobs.values() {
            token.cancel();
        }
        jobs.len()
    }

    pub fn active_count(&self) -> usize {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}
