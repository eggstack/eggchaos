//! Shared monotonic epoch gate for schedule drivers and caller workloads.

use std::sync::{Arc, OnceLock};

use tokio::sync::Notify;
use tokio::time::Instant;

#[derive(Debug, Default)]
struct GateInner {
    epoch: OnceLock<Instant>,
    notify: Notify,
}

/// Owner of the experiment start epoch.
///
/// Created during `arm`; exactly one `start` call captures the epoch
/// and releases all waiters. Extra `start` calls return the already
/// captured epoch without recapturing.
#[derive(Debug, Clone, Default)]
pub struct EpochGate {
    inner: Arc<GateInner>,
}

/// Waiter observing the shared epoch.
///
/// Handed to the schedule driver (and any consumer task needing the
/// same clock) before `start` is called.
#[derive(Debug, Clone)]
pub struct EpochWaiter {
    inner: Arc<GateInner>,
}

impl EpochGate {
    /// Create an unstarted gate.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a gate with its epoch captured immediately.
    pub fn started() -> Self {
        let gate = Self::new();
        gate.start();
        gate
    }

    /// Create a waiter that resolves when the epoch is captured.
    pub fn waiter(&self) -> EpochWaiter {
        EpochWaiter {
            inner: self.inner.clone(),
        }
    }

    /// Capture the epoch (exactly once) and release all waiters.
    /// Returns the shared epoch.
    pub fn start(&self) -> Instant {
        let epoch = *self.inner.epoch.get_or_init(Instant::now);
        self.inner.notify.notify_waiters();
        epoch
    }

    /// Return the captured epoch, if `start` has been called.
    pub fn epoch(&self) -> Option<Instant> {
        self.inner.epoch.get().copied()
    }
}

impl EpochWaiter {
    /// Await the shared epoch. Resolves immediately with retained
    /// state if `start` already won.
    pub async fn await_epoch(&self) -> Instant {
        loop {
            // Register before checking to avoid missing a racing `start`.
            let notified = self.inner.notify.notified();
            tokio::pin!(notified);
            if let Some(epoch) = self.inner.epoch.get() {
                return *epoch;
            }
            notified.await;
        }
    }

    /// Return the shared epoch without waiting, if captured.
    pub fn try_epoch(&self) -> Option<Instant> {
        self.inner.epoch.get().copied()
    }
}
