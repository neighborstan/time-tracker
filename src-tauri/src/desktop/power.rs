// SPDX-License-Identifier: MPL-2.0

#[cfg(windows)]
use super::Shared;
use crate::store::Store;
#[cfg(windows)]
use tauri::AppHandle;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(super) use windows::{install, sleep_ticks};

#[cfg(not(windows))]
pub(super) fn sleep_ticks() -> Option<u64> {
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Signal {
    Check,
    Suspend,
    Resume,
}

#[derive(Default)]
pub(super) struct Power {
    bias: Option<u64>,
    asleep: bool,
    suspend_at: Option<i64>,
    resume_at: Option<i64>,
    retry_clock: bool,
}

impl Power {
    // A missed notification must be noticed before a new checkpoint can replace the last
    // confirmed time. The counters advance together during ordinary scheduling delays.
    fn slept(&mut self, ticks: Option<u64>) -> bool {
        let Some(current) = ticks else { return false };
        let previous = self.bias.replace(current);
        // 250 ms tolerates clock resolution differences between the two 100 ns counters.
        previous.is_some_and(|last| current.saturating_sub(last) >= 2_500_000)
    }

    pub(super) fn update(
        &mut self,
        store: &mut Store,
        signal: Signal,
        now: i64,
        ticks: Option<u64>,
    ) -> Result<bool, String> {
        let missed_sleep = self.slept(ticks);
        if signal == Signal::Suspend && !self.asleep && !missed_sleep {
            self.suspend_at.get_or_insert(now);
        }
        // A second wake (including the later user-present notification) must not
        // interrupt a timer started manually after the first one.
        if self.retry_clock
            || missed_sleep
            || (signal == Signal::Resume && (self.asleep || self.suspend_at.is_some()))
        {
            self.retry_clock = false;
            self.resume_at.get_or_insert(now);
        }
        // Preserve the original boundaries if SQLite rejects a transition.
        if let Some(at) = self.suspend_at {
            if let Err(error) = store.suspend(at) {
                if let Ok(Some(confirmed)) = store.confirmed() {
                    self.suspend_at = Some(at.max(confirmed));
                }
                return Err(error);
            }
            self.suspend_at = None;
            self.asleep = true;
        }
        if let Some(at) = self.resume_at {
            if let Err(error) = store.resume(at) {
                // An invalid timestamp needs a fresh clock sample. Other failures
                // retain the first return time even if a retry happens hours later.
                if matches!(store.confirmed(), Ok(Some(confirmed)) if at < confirmed) {
                    self.resume_at = None;
                    self.retry_clock = true;
                }
                return Err(error);
            }
            self.resume_at = None;
            self.asleep = false;
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn asleep(&self) -> bool {
        self.asleep
    }
}

#[cfg(windows)]
fn broadcast(app: &AppHandle, signal: Signal) {
    use tauri::Manager;
    // Timestamp the message before waiting on a command or a checkpoint.
    let now = chrono::Utc::now().timestamp();
    let state = app.state::<Shared>();
    let _ = state.access(app, signal, now, |_| Ok(()));
}
