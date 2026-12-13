// SPDX-License-Identifier: MPL-2.0

use super::{
    power::{self, Signal},
    Shared,
};
use crate::{
    model::{Action, Day, Snapshot},
    store::Store,
};
use std::{
    fs::{self, File},
    path::Path,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

const CHECKPOINT: Duration = Duration::from_secs(30);
const CLOSING: &str = "Приложение завершает работу.";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Checkpoint {
    entry_id: i64,
    due: Instant,
    failed: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum WorkerEvent {
    None,
    Interrupted,
    CheckpointError(Option<i64>),
}

pub(super) struct Session {
    store: Option<Store>,
    power: power::Power,
    checkpoint: Option<Checkpoint>,
    _lock: File,
}

impl Session {
    pub(super) fn open(root: &Path) -> Result<Self, String> {
        fs::create_dir_all(root).map_err(|_| "Не удалось создать каталог приложения.")?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(root.join("session.lock"))
            .map_err(|_| "Нет доступа к каталогу приложения.")?;
        lock.try_lock()
            .map_err(|_| "Этот профиль уже открыт. Закройте другое окно и повторите запуск.")?;
        let mut store = Store::open(&root.join("history.sqlite"))?;
        store.recover_startup(chrono::Utc::now().timestamp())?;
        if store.active_id()?.is_some() {
            return Err("Не удалось восстановить прерванную запись.".into());
        }
        Ok(Self {
            store: Some(store),
            power: power::Power::default(),
            checkpoint: None,
            _lock: lock,
        })
    }

    pub(super) fn snapshot(&self, day: Day) -> Result<Snapshot, String> {
        self.store.as_ref().ok_or(CLOSING)?.snapshot(day)
    }

    pub(super) fn execute(
        &mut self,
        command_id: &str,
        action: Action,
        day: Day,
        tick: Instant,
    ) -> Result<Snapshot, String> {
        if self.power.asleep() {
            return Err("Дождитесь выхода компьютера из спящего режима.".into());
        }
        let store = self.store.as_mut().ok_or(CLOSING)?;
        let snapshot = store.execute(command_id, action, day)?;
        let active = snapshot
            .entries
            .iter()
            .find(|e| e.end.is_none())
            .map(|e| e.id);
        // Naming another task or editing history must not postpone a checkpoint.
        if self.checkpoint.map(|p| p.entry_id) != active {
            self.checkpoint = active.map(|entry_id| Checkpoint {
                entry_id,
                due: tick + CHECKPOINT,
                failed: false,
            });
        }
        Ok(snapshot)
    }

    fn observe(&mut self, signal: Signal, now: i64, ticks: Option<u64>) -> Result<bool, String> {
        let store = self.store.as_mut().ok_or(CLOSING)?;
        let resumed = self.power.update(store, signal, now, ticks)?;
        Ok(resumed && self.checkpoint.take().is_some())
    }

    fn save_due(&mut self, tick: Instant, now: i64, ticks: Option<u64>) -> WorkerEvent {
        let Some(mut pending) = self.checkpoint.filter(|p| p.due <= tick) else {
            return WorkerEvent::None;
        };
        pending.due = tick + CHECKPOINT;
        self.checkpoint = Some(pending);
        if !matches!(self.observe(Signal::Check, now, ticks), Ok(false)) {
            return WorkerEvent::Interrupted;
        }
        if self.power.asleep() {
            return WorkerEvent::None;
        }
        let Some(store) = &mut self.store else {
            return WorkerEvent::None;
        };
        let failed = store.checkpoint(pending.entry_id, now).is_err();
        if failed == pending.failed {
            return WorkerEvent::None;
        }
        self.checkpoint = Some(Checkpoint { failed, ..pending });
        WorkerEvent::CheckpointError(failed.then_some(pending.entry_id))
    }

    pub(super) fn finish(&mut self, now: i64) -> Result<(), String> {
        if let Some(store) = &mut self.store {
            store.shutdown(now)?;
            // Close SQLite before Tauri exits. The profile lock stays with the session.
            self.store = None;
            self.checkpoint = None;
        }
        Ok(())
    }
}

impl Shared {
    pub(super) fn read_history<T>(
        &self,
        read: impl FnOnce(&Store) -> Result<T, String>,
    ) -> Result<T, String> {
        let session = self
            .session
            .lock()
            .map_err(|_| "Не удалось получить доступ к истории.")?;
        read(session.store.as_ref().ok_or(CLOSING)?)
    }

    pub(super) fn access<T>(
        &self,
        app: &AppHandle,
        signal: Signal,
        now: i64,
        op: impl FnOnce(&mut Session) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut session = self
            .session
            .lock()
            .map_err(|_| "Не удалось получить доступ к истории.")?;
        let previous = session.checkpoint;
        let transition = session.observe(signal, now, power::sleep_ticks());
        let notify =
            matches!(transition, Ok(true)) || (transition.is_err() && signal != Signal::Check);
        let result = transition.and_then(|_| op(&mut session));
        if session.store.is_none() || previous != session.checkpoint {
            self.changed.notify_one();
        }
        drop(session);
        if notify {
            let _ = app.emit("timer-interrupted", ());
        }
        result
    }

    // Sleep indefinitely when paused. Re-check the current id and deadline under
    // the same lock as execute and shutdown, including after a spurious wake.
    pub(super) fn worker(&self, app: &AppHandle) {
        while let Ok(mut session) = self.session.lock() {
            if session.store.is_none() {
                break;
            }
            let Some(Checkpoint { due, .. }) = session.checkpoint else {
                if self.changed.wait(session).is_err() {
                    break;
                }
                continue;
            };
            let tick = Instant::now();
            if tick < due {
                if self.changed.wait_timeout(session, due - tick).is_err() {
                    break;
                }
                continue;
            }
            let event =
                session.save_due(tick, chrono::Utc::now().timestamp(), power::sleep_ticks());
            drop(session);
            match event {
                WorkerEvent::None => {}
                WorkerEvent::Interrupted => {
                    let _ = app.emit("timer-interrupted", ());
                }
                WorkerEvent::CheckpointError(entry_id) => {
                    let _ = app.emit("timer-checkpoint-error", entry_id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
