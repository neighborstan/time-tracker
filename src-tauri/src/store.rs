use crate::model::{Action, Day, Entry, Snapshot, Task};
use rusqlite::{params, Connection, ErrorCode, OptionalExtension, TransactionBehavior};
use std::{path::Path, time::Duration};

const APPLICATION_ID: i64 = 0x54524B52;
const SCHEMA_VERSION: i64 = 1;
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
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)
                    .map_err(storage_error)?;
            }
            (APPLICATION_ID, SCHEMA_VERSION) => {}
            _ => return Err("Эта версия приложения не поддерживает формат истории.".into()),
        }
        tx.commit().map_err(storage_error)?;
        db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
            .map_err(storage_error)?;
        Ok(Self { db })
    }

    pub fn snapshot(&self, day: Day) -> Result<Snapshot, String> {
        read_snapshot(&self.db, day).map_err(storage_error)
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
        let result = read_snapshot(&tx, day).map_err(storage_error)?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }

    pub fn shutdown(&mut self, now: i64) -> Result<(), String> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        stop(&tx, None, now)?;
        tx.commit().map_err(storage_error)
    }
}

fn apply(db: &Connection, id: i64, action: Action, day: &Day) -> Result<(), String> {
    match action {
        Action::Add { name, start } => {
            let name = name.trim();
            if name.chars().count() > 90 || name.chars().any(char::is_control) {
                return Err("Введите название до 90 символов в одну строку.".into());
            }
            db.execute(
                "INSERT INTO tasks(name) VALUES (
                    COALESCE(NULLIF(?1, ''), 'Задача ' || (SELECT COALESCE(MAX(id), 0) + 1 FROM tasks))
                )", [name],
            ).map_err(storage_error)?;
            if start {
                switch(db, db.last_insert_rowid(), day.now)?;
            }
            Ok(())
        }
        Action::Start { task_id } => switch(db, task_id, day.now),
        Action::Pause { entry_id } => stop(db, Some(entry_id), day.now),
        Action::Edit {
            entry_id,
            expected_end,
            end,
        } => {
            change_end(db, day, entry_id, expected_end, end)?;
            db.execute(
                "INSERT OR REPLACE INTO last_edit(slot, edit_id, entry_id, old_end, new_end)
                 VALUES (1, ?1, ?2, ?3, ?4)",
                params![id, entry_id, expected_end, end],
            )
            .map_err(storage_error)?;
            Ok(())
        }
        Action::Undo { edit_id } => {
            let (entry, old_end, new_end) = db
                .query_row(
                    "SELECT entry_id, old_end, new_end FROM last_edit WHERE edit_id = ?1",
                    [edit_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()
                .map_err(storage_error)?
                .ok_or("Эта правка уже недоступна для отмены.")?;
            change_end(db, day, entry, new_end, old_end)?;
            db.execute("DELETE FROM last_edit", [])
                .map_err(storage_error)?;
            Ok(())
        }
    }
}

fn switch(db: &Connection, task_id: i64, now: i64) -> Result<(), String> {
    let last = db
        .query_row(
            "SELECT task_id, started, ended FROM intervals ORDER BY started DESC, id DESC LIMIT 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                ))
            },
        )
        .optional()
        .map_err(storage_error)?;
    if let Some((task, started, ended)) = last {
        if now < ended.unwrap_or(started) {
            return Err("Время раньше последней записи. Проверьте часы.".into());
        }
        if ended.is_none() {
            if task == task_id {
                return Ok(());
            }
            stop(db, None, now)?;
        }
    }
    db.execute(
        "INSERT INTO intervals(task_id, started) VALUES (?1, ?2)",
        [task_id, now],
    )
    .map_err(storage_error)?;
    Ok(())
}

fn stop(db: &Connection, entry_id: Option<i64>, now: i64) -> Result<(), String> {
    let updated = db
        .execute(
            "UPDATE intervals SET ended = ?1 WHERE ended IS NULL AND (?2 IS NULL OR id = ?2)",
            params![now, entry_id],
        )
        .map_err(storage_error)?;
    if updated == 0 && entry_id.is_some() {
        return Err("Активная запись изменилась. Обновите журнал.".into());
    }
    Ok(())
}

fn change_end(db: &Connection, day: &Day, id: i64, expected: i64, end: i64) -> Result<(), String> {
    let start: i64 = db
        .query_row(
            "SELECT started FROM intervals WHERE id = ?1 AND ended = ?2",
            [id, expected],
            |r| r.get(0),
        )
        .optional()
        .map_err(storage_error)?
        .ok_or("Запись изменилась. Обновите журнал.")?;
    if start < day.start || expected > day.now || start >= expected {
        return Err("Можно изменить только завершённую запись в пределах сегодняшнего дня.".into());
    }
    if end <= start || end > day.now {
        return Err("Конец должен быть позже начала и не позже текущего времени.".into());
    }
    if end == expected {
        return Err("Время окончания не изменилось.".into());
    }
    let overlaps: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM intervals WHERE started > ?1 AND started < ?2)",
            [start, end],
            |r| r.get(0),
        )
        .map_err(storage_error)?;
    if overlaps {
        return Err("Конец выходит за начало следующей записи.".into());
    }
    db.execute("UPDATE intervals SET ended = ?1 WHERE id = ?2", [end, id])
        .map_err(storage_error)?;
    Ok(())
}

fn read_snapshot(db: &Connection, day: Day) -> rusqlite::Result<Snapshot> {
    // Restrict the history before joining tasks. The window sum preserves journal rows.
    let mut statement = db.prepare_cached(
        "WITH spans AS MATERIALIZED (
            SELECT id, task_id, started, ended FROM intervals
            WHERE started < ?2 AND (ended > ?1 OR ended IS NULL)
              AND (ended > started OR (ended IS NULL AND started <= ?3))
         )
         SELECT t.id, t.name, s.id, s.started, s.ended,
                COALESCE(SUM(MIN(COALESCE(s.ended, ?3), ?2) - MAX(s.started, ?1))
                         OVER (PARTITION BY t.id), 0),
                (SELECT edit_id FROM last_edit JOIN intervals i ON i.id = entry_id
                 WHERE i.started >= ?1 AND i.ended <= ?3)
         FROM tasks t LEFT JOIN spans s ON s.task_id = t.id
         ORDER BY t.id",
    )?;
    let mut rows = statement.query(params![day.start, day.end, day.now])?;
    let mut tasks: Vec<Task> = Vec::new();
    let mut entries = Vec::new();
    let mut undo_id = None;
    while let Some(row) = rows.next()? {
        let task_id = row.get(0)?;
        if tasks.is_empty() {
            undo_id = row.get(6)?;
        }
        if tasks.last().map(|t| t.id) != Some(task_id) {
            tasks.push(Task {
                id: task_id,
                name: row.get(1)?,
                seconds: row.get(5)?,
            });
        }
        if let Some(id) = row.get(2)? {
            entries.push(Entry {
                id,
                task_id,
                start: row.get(3)?,
                end: row.get(4)?,
            });
        }
    }
    entries.sort_unstable_by_key(|e| (e.start, e.id));
    Ok(Snapshot {
        day,
        tasks,
        entries,
        undo_id,
    })
}

#[cfg(test)]
mod tests;
