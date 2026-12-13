// SPDX-License-Identifier: MPL-2.0

use crate::model::{Action, Day, Snapshot};
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior};
use std::{path::Path, time::Duration};

mod intervals;
mod journal;
mod recovery;
mod snapshot;
mod tasks;

const APPLICATION_ID: i64 = 0x54524B52;
const SCHEMA_VERSION: i64 = 3;
const SCHEMA: &str = "
    CREATE TABLE tasks (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 90)
    ) STRICT;
    CREATE TABLE intervals (
        id INTEGER PRIMARY KEY,
        task_id INTEGER NOT NULL REFERENCES tasks(id),
        started INTEGER NOT NULL,
        ended INTEGER CHECK (ended >= started)
    ) STRICT;
    CREATE UNIQUE INDEX one_active ON intervals ((1)) WHERE ended IS NULL;
    CREATE INDEX by_end ON intervals (ended, started, task_id);
    CREATE INDEX by_start ON intervals (started);
    CREATE TABLE commands (
        id INTEGER PRIMARY KEY,
        token TEXT NOT NULL UNIQUE
    ) STRICT;
    CREATE TABLE last_edit (
        slot INTEGER PRIMARY KEY CHECK (slot = 1),
        edit_id INTEGER NOT NULL REFERENCES commands(id),
        entry_id INTEGER NOT NULL REFERENCES intervals(id),
        old_end INTEGER NOT NULL,
        new_end INTEGER NOT NULL
    ) STRICT;";

pub struct Store {
    db: Connection,
}

fn storage_error(err: rusqlite::Error) -> String {
    match err.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => {
            "История занята. Повторите попытку."
        }
        Some(ErrorCode::DiskFull) => "Недостаточно места для сохранения истории.",
        Some(ErrorCode::ReadOnly | ErrorCode::PermissionDenied) => "Нет прав для записи истории.",
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => {
            "Файл истории повреждён или имеет другой формат."
        }
        _ => "Не удалось выполнить операцию с локальной историей.",
    }
    .into()
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut db = Connection::open(path).map_err(storage_error)?;
        db.busy_timeout(Duration::from_secs(5))
            .map_err(storage_error)?;
        db.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL;")
            .map_err(storage_error)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        let app: i64 = tx
            .query_row("PRAGMA application_id", [], |r| r.get(0))
            .map_err(storage_error)?;
        let version: i64 = tx
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(storage_error)?;
        match (app, version) {
            (0, 0) => {
                let occupied: bool = tx
                    .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
                        r.get(0)
                    })
                    .map_err(storage_error)?;
                if occupied {
                    return Err("Неизвестный формат истории.".into());
                }
                tx.execute_batch(SCHEMA).map_err(storage_error)?;
                tx.pragma_update(None, "application_id", APPLICATION_ID)
                    .map_err(storage_error)?;
            }
            (APPLICATION_ID, 1..=SCHEMA_VERSION) => {}
            _ => return Err("Эта версия приложения не поддерживает формат истории.".into()),
        }
        if version < 2 {
            tx.execute_batch(recovery::MIGRATION)
                .map_err(storage_error)?;
        }
        if version < 3 {
            tx.execute_batch(tasks::MIGRATION).map_err(storage_error)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)
                .map_err(storage_error)?;
        }
        tx.commit().map_err(storage_error)?;
        db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
            .map_err(storage_error)?;
        Ok(Self { db })
    }

    pub fn snapshot(&self, day: Day) -> Result<Snapshot, String> {
        snapshot::read(&self.db, day)
    }

    pub fn execute(
        &mut self,
        command_id: &str,
        action: Action,
        day: Day,
    ) -> Result<Snapshot, String> {
        if command_id.trim().is_empty() || command_id.len() > 128 {
            return Err("Недопустимый идентификатор команды.".into());
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        let command = tx.query_row(
            "INSERT INTO commands(token) VALUES (?1) ON CONFLICT(token) DO NOTHING RETURNING id",
            [command_id], |r| r.get::<_, i64>(0),
        ).optional().map_err(storage_error)?;
        if let Some(id) = command {
            apply(&tx, id, action, &day)?;
        }
        // A failed read rolls back the action and frees its token for a retry.
        let result = snapshot::read(&tx, day)?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }

    pub fn shutdown(&mut self, now: i64) -> Result<(), String> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        if recovery::active_id(&tx)?.is_some() {
            recovery::check_ready(&tx, now)?;
            intervals::stop(&tx, None, now)?;
        }
        tx.commit().map_err(storage_error)
    }
}

fn apply(db: &Connection, id: i64, action: Action, day: &Day) -> Result<(), String> {
    if !matches!(action, Action::ResolveRecovery { .. }) {
        recovery::check_ready(db, day.now)?;
    }
    match action {
        Action::ResolveRecovery { entry_id, end } => recovery::resolve(db, entry_id, end, day.now),
        Action::Add { name, start, color } => {
            let task_id = tasks::add(db, name.trim(), color)?;
            if start {
                start_task(db, task_id, day.now)?;
            }
            Ok(())
        }
        Action::UpdateTask {
            task_id,
            name,
            color,
        } => tasks::update(db, task_id, name.trim(), color),
        Action::ArchiveTask { task_id, entry_id } => tasks::archive(db, task_id, entry_id, day.now),
        Action::RestoreTask { task_id } => tasks::restore(db, task_id),
        Action::DeleteTask {
            task_id,
            expected_count,
            expected_seconds,
            confirm_entries,
            expected_days,
        } => tasks::delete(
            db,
            task_id,
            expected_count,
            expected_seconds,
            confirm_entries,
            &expected_days,
            day.now,
        ),
        Action::Start { task_id } => start_task(db, task_id, day.now),
        Action::Pause { entry_id } => intervals::stop(db, Some(entry_id), day.now),
        Action::Edit {
            entry_id,
            expected_end,
            end,
        } => intervals::edit(db, day, id, entry_id, expected_end, end),
        Action::Undo { edit_id } => intervals::undo(db, day, edit_id),
    }
}

fn start_task(db: &Connection, task_id: i64, now: i64) -> Result<(), String> {
    tasks::require_status(db, task_id, false)?;
    intervals::switch(db, task_id, now)
}

#[cfg(test)]
mod tests;
