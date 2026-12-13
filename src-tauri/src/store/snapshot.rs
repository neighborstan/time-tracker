// SPDX-License-Identifier: MPL-2.0

use super::{recovery, storage_error};
use crate::model::{Day, Entry, Recovery, Snapshot, Task};
use rusqlite::{params, Connection};

pub(super) fn read(db: &Connection, day: Day) -> Result<Snapshot, String> {
    let (snapshot, active_checkpoint) = query(db, day).map_err(storage_error)?;
    if active_checkpoint.is_some_and(|at| at > day.now) {
        return Err(recovery::CLOCK_ERROR.into());
    }
    Ok(snapshot)
}

fn query(db: &Connection, day: Day) -> rusqlite::Result<(Snapshot, Option<i64>)> {
    // Restrict the history before joining tasks. The window sum preserves journal rows.
    let mut statement = db.prepare_cached(
        "WITH spans AS MATERIALIZED (
            SELECT id, task_id, started, ended FROM intervals
            WHERE started < ?2 AND (ended > ?1 OR ended IS NULL)
              AND (ended > started OR (ended IS NULL AND started <= ?3))
         ), archive AS MATERIALIZED (
            SELECT a.id, COUNT(i.id) AS entries, SUM(i.ended - i.started) AS seconds
            FROM tasks a LEFT JOIN intervals i ON i.task_id = a.id AND i.ended IS NOT NULL
            WHERE a.archived = 1 GROUP BY a.id
         )
         SELECT t.id, t.name, s.id, s.started, s.ended,
                COALESCE(SUM(MIN(COALESCE(s.ended, ?3), ?2) - MAX(s.started, ?1))
                         OVER (PARTITION BY t.id), 0),
                (SELECT edit_id FROM last_edit JOIN intervals i ON i.id = entry_id
                 WHERE i.started >= ?1 AND i.ended <= ?3),
                interrupted.id, interrupted.task_id, interrupted.started, r.confirmed, r.returned, r.reason,
                CASE WHEN r.reason IS NULL THEN r.confirmed END,
                next_ids.next_task, t.color, t.archived, COALESCE(a.entries, 0), COALESCE(a.seconds, 0)
         FROM next_ids LEFT JOIN tasks t ON TRUE
         LEFT JOIN spans s ON s.task_id = t.id
         LEFT JOIN archive a ON a.id = t.id
         LEFT JOIN timer_state r ON r.slot = 1
         LEFT JOIN intervals interrupted ON r.returned IS NOT NULL AND interrupted.id = r.entry_id
         ORDER BY t.id",
    )?;
    let mut rows = statement.query(params![day.start, day.end, day.now])?;
    let mut tasks: Vec<Task> = Vec::new();
    let mut entries = Vec::new();
    let mut undo_id = None;
    let mut recovery = None;
    let mut active_checkpoint = None;
    let mut next_task_id = None;
    while let Some(row) = rows.next()? {
        next_task_id = Some(row.get(14)?);
        let Some(task_id) = row.get(0)? else { continue };
        if tasks.is_empty() {
            undo_id = row.get(6)?;
            active_checkpoint = row.get(13)?;
            if let Some(entry_id) = row.get(7)? {
                recovery = Some(Recovery {
                    entry_id,
                    task_id: row.get(8)?,
                    start: row.get(9)?,
                    confirmed: row.get(10)?,
                    returned: row.get(11)?,
                    reason: row.get(12)?,
                });
            }
        }
        if tasks.last().map(|t| t.id) != Some(task_id) {
            tasks.push(Task {
                id: task_id,
                name: row.get(1)?,
                seconds: row.get(5)?,
                color: row.get(15)?,
                archived: row.get(16)?,
                entry_count: row.get(17)?,
                total_seconds: row.get(18)?,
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
    let snapshot = Snapshot {
        day,
        next_task_id: next_task_id.ok_or(rusqlite::Error::QueryReturnedNoRows)?,
        tasks,
        entries,
        undo_id,
        recovery,
    };
    Ok((snapshot, active_checkpoint))
}
