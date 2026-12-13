// SPDX-License-Identifier: MPL-2.0

use super::storage_error;
use crate::model::Day;
use rusqlite::{params, Connection, OptionalExtension};

pub(super) fn switch(db: &Connection, task_id: i64, now: i64) -> Result<(), String> {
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
        "INSERT INTO intervals(id, task_id, started) SELECT next_entry, ?1, ?2 FROM next_ids",
        [task_id, now],
    )
    .map_err(storage_error)?;
    db.execute(
        "INSERT INTO timer_state(slot, entry_id, confirmed) VALUES (1, ?1, ?2)",
        [db.last_insert_rowid(), now],
    )
    .map_err(storage_error)?;
    Ok(())
}

pub(super) fn stop(db: &Connection, entry_id: Option<i64>, now: i64) -> Result<(), String> {
    let updated = db
        .execute(
            "UPDATE intervals SET ended = ?1 WHERE ended IS NULL AND (?2 IS NULL OR id = ?2)",
            params![now, entry_id],
        )
        .map_err(storage_error)?;
    if updated == 0 && entry_id.is_some() {
        return Err("Активная запись изменилась. Обновите журнал.".into());
    }
    db.execute("DELETE FROM timer_state WHERE reason IS NULL", [])
        .map_err(storage_error)?;
    Ok(())
}

pub(super) fn edit(
    db: &Connection,
    day: &Day,
    edit_id: i64,
    entry_id: i64,
    expected_end: i64,
    end: i64,
) -> Result<(), String> {
    change_end(db, day, entry_id, expected_end, end)?;
    db.execute(
        "INSERT OR REPLACE INTO last_edit(slot, edit_id, entry_id, old_end, new_end)
                 VALUES (1, ?1, ?2, ?3, ?4)",
        params![edit_id, entry_id, expected_end, end],
    )
    .map_err(storage_error)?;
    Ok(())
}

pub(super) fn undo(db: &Connection, day: &Day, edit_id: i64) -> Result<(), String> {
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
