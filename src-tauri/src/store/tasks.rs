// SPDX-License-Identifier: MPL-2.0

use super::{intervals, recovery, storage_error, Store};
use crate::clock;
use crate::model::{Day, ExpectedDay, RemovalDay, RemovalPreview};
use chrono::{DateTime, Local, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};

// An old timer command must never address a new interval after the highest ID
// has been deleted. Keep both counters independent of the remaining rows.
pub(super) const MIGRATION: &str = "
    ALTER TABLE tasks ADD COLUMN color INTEGER NOT NULL DEFAULT 0 CHECK (color BETWEEN 0 AND 359);
    ALTER TABLE tasks ADD COLUMN archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1));
    UPDATE tasks SET color = CASE (id - 1) % 6
        WHEN 0 THEN 280 WHEN 1 THEN 140 WHEN 2 THEN 220
        WHEN 3 THEN 320 WHEN 4 THEN 0 ELSE 180 END;
    CREATE INDEX by_task ON intervals(task_id, started, ended);
    CREATE TABLE next_ids (
        slot INTEGER PRIMARY KEY CHECK (slot = 1),
        next_task INTEGER NOT NULL,
        next_entry INTEGER NOT NULL
    ) STRICT;
    INSERT INTO next_ids VALUES (
        1, (SELECT COALESCE(MAX(id), 0) + 1 FROM tasks),
        (SELECT COALESCE(MAX(id), 0) + 1 FROM intervals)
    );
    CREATE TRIGGER advance_task_id AFTER INSERT ON tasks BEGIN
        UPDATE next_ids SET next_task = MAX(next_task, NEW.id + 1);
    END;
    CREATE TRIGGER advance_entry_id AFTER INSERT ON intervals BEGIN
        UPDATE next_ids SET next_entry = MAX(next_entry, NEW.id + 1);
    END;";

fn validate(name: &str, color: u16) -> Result<(), String> {
    if name.chars().count() > 90 || name.chars().any(char::is_control) {
        return Err("Введите название до 90 символов в одну строку.".into());
    }
    if color >= 360 {
        return Err("Выберите допустимый цвет задачи.".into());
    }
    Ok(())
}

pub(super) fn add(db: &Connection, name: &str, color: u16) -> Result<i64, String> {
    validate(name, color)?;
    db.query_row(
        "INSERT INTO tasks(id, name, color)
         SELECT next_task, COALESCE(NULLIF(?1, ''), 'Задача ' || next_task), ?2 FROM next_ids
         RETURNING id",
        params![name, color],
        |row| row.get(0),
    )
    .map_err(storage_error)
}

const CHANGED: &str = "Состояние задачи изменилось. Обновите список.";

pub(super) fn require_status(db: &Connection, id: i64, archived: bool) -> Result<(), String> {
    let found: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE id = ?1 AND archived = ?2)",
            params![id, archived],
            |row| row.get(0),
        )
        .map_err(storage_error)?;
    if !found {
        return Err(CHANGED.into());
    }
    Ok(())
}

pub(super) fn update(db: &Connection, id: i64, name: &str, color: u16) -> Result<(), String> {
    if name.is_empty() {
        return Err("Введите название задачи.".into());
    }
    validate(name, color)?;
    let updated = db
        .execute(
            "UPDATE tasks SET name = ?2, color = ?3 WHERE id = ?1 AND archived = 0",
            params![id, name, color],
        )
        .map_err(storage_error)?;
    if updated != 1 {
        return Err(CHANGED.into());
    }
    Ok(())
}

pub(super) fn archive(
    db: &Connection,
    id: i64,
    expected: Option<i64>,
    now: i64,
) -> Result<(), String> {
    let running = db
        .query_row(
            "SELECT id FROM intervals WHERE task_id = ?1 AND ended IS NULL",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(storage_error)?;
    if expected != running {
        return Err("Активная запись изменилась. Проверьте задачу.".into());
    }
    if running.is_some() {
        intervals::stop(db, running, now)?;
    }
    set_archived(db, id, true)
}

pub(super) fn restore(db: &Connection, id: i64) -> Result<(), String> {
    set_archived(db, id, false)
}

fn set_archived(db: &Connection, id: i64, archived: bool) -> Result<(), String> {
    let changed = db
        .execute(
            "UPDATE tasks SET archived = ?2 WHERE id = ?1 AND archived != ?2",
            params![id, archived],
        )
        .map_err(storage_error)?;
    if changed != 1 {
        return Err(CHANGED.into());
    }
    Ok(())
}

struct AffectedDay {
    date: String,
    bounds: Day,
    removed: i64,
}

#[derive(Default)]
struct Impact {
    count: i64,
    seconds: i64,
    days: Vec<AffectedDay>,
}

fn impact<T: TimeZone>(db: &Connection, task_id: i64, zone: T, now: i64) -> Result<Impact, String> {
    require_status(db, task_id, true)?;
    let mut statement = db
        .prepare_cached("SELECT started, ended FROM intervals WHERE task_id = ?1 ORDER BY started")
        .map_err(storage_error)?;
    let mut rows = statement.query([task_id]).map_err(storage_error)?;
    let mut impact = Impact::default();
    while let Some(row) = rows.next().map_err(storage_error)? {
        let mut start: i64 = row.get(0).map_err(storage_error)?;
        let end: i64 = row
            .get::<_, Option<i64>>(1)
            .map_err(storage_error)?
            .ok_or(CHANGED)?;
        if end > now {
            return Err(recovery::CLOCK_ERROR.into());
        }
        // A zero-length interval needs consent too, but changes no daily totals.
        impact.count += 1;
        impact.seconds += end - start;
        while start < end {
            if let Some(last) = impact
                .days
                .last_mut()
                .filter(|last| start < last.bounds.end)
            {
                let until = end.min(last.bounds.end);
                last.removed += until - start;
                start = until;
            } else {
                let local = zone
                    .timestamp_opt(start, 0)
                    .single()
                    .ok_or("Недопустимая дата записи.")?;
                let date = local.date_naive().to_string();
                let mut bounds = clock::day_at(local)?;
                bounds.end = bounds.end.min(now);
                impact.days.push(AffectedDay {
                    date,
                    bounds,
                    removed: 0,
                });
            }
        }
    }
    Ok(impact)
}

impl Store {
    pub fn task_removal_preview<T: TimeZone>(
        &self,
        task_id: i64,
        now: DateTime<T>,
    ) -> Result<RemovalPreview, String> {
        let tx = self.db.unchecked_transaction().map_err(storage_error)?;
        recovery::check_ready(&tx, now.timestamp())?;
        let impact = impact(&tx, task_id, now.timezone(), now.timestamp())?;
        let mut days = Vec::with_capacity(impact.days.len());
        for day in impact.days {
            let before = self.journal_totals(&[day.bounds])?[0];
            days.push(RemovalDay {
                date: day.date,
                before,
                removed: day.removed,
            });
        }
        tx.commit().map_err(storage_error)?;
        Ok(RemovalPreview {
            task_id,
            count: impact.count,
            seconds: impact.seconds,
            days,
        })
    }
}

pub(super) fn delete(
    db: &Connection,
    task_id: i64,
    expected_count: i64,
    expected_seconds: i64,
    confirm_entries: bool,
    expected_days: &[ExpectedDay],
    now: i64,
) -> Result<(), String> {
    let impact = impact(db, task_id, Local, now)?;
    if impact.count != expected_count
        || impact.seconds != expected_seconds
        || !impact
            .days
            .iter()
            .map(|d| (&d.date, d.removed))
            .eq(expected_days.iter().map(|d| (&d.date, d.removed)))
    {
        return Err("Записи изменились. Проверьте итоги перед удалением.".into());
    }
    if impact.count > 0 && !confirm_entries {
        return Err("Подтвердите удаление всех записей задачи.".into());
    }
    db.execute(
        "DELETE FROM last_edit WHERE entry_id IN (SELECT id FROM intervals WHERE task_id = ?1)",
        [task_id],
    )
    .map_err(storage_error)?;
    let deleted = db
        .execute("DELETE FROM intervals WHERE task_id = ?1", [task_id])
        .map_err(storage_error)?;
    if deleted as i64 != impact.count {
        return Err(CHANGED.into());
    }
    if db
        .execute(
            "DELETE FROM tasks WHERE id = ?1 AND archived = 1",
            [task_id],
        )
        .map_err(storage_error)?
        != 1
    {
        return Err(CHANGED.into());
    }
    Ok(())
}
