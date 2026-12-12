//! A cooperative request to stop an operation at its next step.
//!
//! Sending a signal to a package manager in the middle of its transaction
//! can leave the package database half-written: dpkg or rpm killed between
//! unpacking and configuring is exactly the damage the removal lock exists
//! to prevent. The cancel token therefore never kills a running child. It
//! is checked only where stopping is safe: before the next command of a
//! removal starts, and before the next group and the next folder of a
//! cleanup in the interface. What already ran stays run, and the result
//! reports the packages that are gone, the ones that failed and the ones
//! that were never started.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The message of an operation stopped by a cancel token.
///
/// The interfaces match on this prefix to tell a user who stopped the work
/// apart from a package manager that failed.
pub const CANCELLED: &str = "the operation was cancelled at your request";

/// A request to stop, shared between the interface and the worker thread.
#[derive(Clone, Debug)]
pub struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    /// A token nobody has cancelled.
    pub fn new() -> CancelToken {
        CancelToken {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Ask for the operation to stop at its next safe step.
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Relaxed);
    }

    /// True when stopping was asked for.
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Relaxed)
    }

    /// The error a stopped operation returns.
    pub fn stopped_error(&self) -> String {
        format!("{CANCELLED}: the steps that already ran are reported, the rest was not started")
    }
}

impl Default for CancelToken {
    fn default() -> Self {
        CancelToken::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_token_cancels_nobody() {
        let token = CancelToken::new();
        assert!(!token.is_cancelled());
    }

    #[test]
    fn cancelling_reaches_every_clone() {
        let token = CancelToken::new();
        let shared = token.clone();
        token.cancel();
        assert!(shared.is_cancelled());
        assert!(shared.stopped_error().starts_with(CANCELLED));
    }
}
