//! Cooperative cancellation and progress reporting for AI operations (#133, #134).

use crate::error::AiError;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Cloneable cancellation token shared between UI/CLI and an AI worker.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation. Safe to call from any thread.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Returns true once `cancel()` has been called.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Returns `Err(AiError::Cancelled)` if cancelled.
    pub fn check(&self, stage: impl Into<String>) -> Result<(), AiError> {
        if self.is_cancelled() { Err(AiError::Cancelled { stage: stage.into() }) } else { Ok(()) }
    }
}

/// Discrete progress snapshot emitted during AI execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub stage: String,
    pub current: usize,
    pub total: usize,
}

impl Progress {
    pub fn new(stage: impl Into<String>, current: usize, total: usize) -> Self {
        Progress { stage: stage.into(), current, total }
    }

    /// Integer percentage in `0..=100`.
    pub fn percent(&self) -> u8 {
        if self.total == 0 {
            return 100;
        }
        let clamped = self.current.min(self.total);
        ((clamped as u128 * 100) / self.total as u128) as u8
    }
}

/// Callback signature used by AI ops to report progress updates.
pub type ProgressFn<'a> = &'a mut dyn FnMut(&Progress);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_token_signals_and_errors() {
        let token = CancelToken::new();
        assert!(!token.is_cancelled());
        assert_eq!(token.check("scan"), Ok(()));

        let clone = token.clone();
        clone.cancel();
        assert!(token.is_cancelled());
        assert_eq!(token.check("scan"), Err(AiError::Cancelled { stage: "scan".into() }));
    }

    #[test]
    fn progress_percent_clamps_and_handles_zero_total() {
        assert_eq!(Progress::new("done", 0, 0).percent(), 100);
        assert_eq!(Progress::new("start", 0, 10).percent(), 0);
        assert_eq!(Progress::new("half", 5, 10).percent(), 50);
        assert_eq!(Progress::new("over", 12, 10).percent(), 100);
        assert_eq!(Progress::new("max", usize::MAX, usize::MAX).percent(), 100);
    }

    #[test]
    fn cancel_token_propagates_across_threads() {
        let token = CancelToken::new();
        let worker_token = token.clone();
        let handle = std::thread::spawn(move || {
            while !worker_token.is_cancelled() {
                std::thread::yield_now();
            }
            worker_token.check("worker")
        });
        token.cancel();
        let res = handle.join().unwrap();
        assert_eq!(res, Err(AiError::Cancelled { stage: "worker".into() }));
    }
}
