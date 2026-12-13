// SPDX-License-Identifier: MPL-2.0

use super::{storage_error, Store};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

// Only a running timer has no reason. Sleep can begin before its return time is known.
pub(super) const MIGRATION: &str = "
    CREATE TABLE timer_state (
        slot INTEGER PRIMARY KEY CHECK (slot = 1),
        entry_id INTEGER NOT NULL REFERENCES intervals(id),
        confirmed INTEGER NOT NULL,
        reason TEXT CHECK (reason IN ('sleep', 'crash')),
        returned INTEGER CHECK (returned >= confirmed),
        CHECK (reason IS NOT NULL OR returned IS NULL)
    ) STRICT;
    INSERT INTO timer_state(slot, entry_id, confirmed)
        SELECT 1, id, started FROM intervals WHERE ended IS NULL;";

pub(super) const CLOCK_ERROR: &str = "Время раньше последней отметки. Проверьте часы.";

enum Event {
    Startup,
    Suspend,
    Resume,
}

impl Store {
    pub fn active_id(&self) -> Result<Option<i64>, String> {
        active_id(&self.db)
    }

    pub fn confirmed(&self) -> Result<Option<i64>, String> {
        self.db
            .query_row("SELECT confirmed FROM timer_state", [], |row| row.get(0))
            .optional()
            .map_err(storage_error)
    }

    pub fn checkpoint(&mut self, entry_id: i64, now: i64) -> Result<(), String> {
        // A delayed tick cannot advance a different task or reopen a suspended timer.
        self.db
            .execute(
                "UPDATE timer_state SET confirmed = ?1
                 WHERE entry_id = ?2 AND reason IS NULL AND confirmed < ?1",
                [now, entry_id],
            )
            .map_err(storage_error)?;
        Ok(())
    }

    pub fn recover_startup(&mut self, now: i64) -> Result<(), String> {
        self.interrupt(Event::Startup, now)
    }

    pub fn suspend(&mut self, now: i64) -> Result<(), String> {
        self.interrupt(Event::Suspend, now)
    }

    pub fn resume(&mut self, now: i64) -> Result<(), String> {
        self.interrupt(Event::Resume, now)
    }

    fn interrupt(&mut self, event: Event, now: i64) -> Result<(), String> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        let state = tx
            .query_row(
                "SELECT entry_id, confirmed, reason IS NOT NULL
                 FROM timer_state WHERE returned IS NULL",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, bool>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(storage_error)?;

        // Once a return has been recorded, reopening the window must not move that boundary.
        let Some((id, confirmed, suspended)) = state else {
            return Ok(());
        };
        let entering_sleep = matches!(event, Event::Suspend);
        if suspended && entering_sleep {
            return Ok(());
        }
        if now < confirmed {
            return Err(CLOCK_ERROR.into());
        }

        // If the sleep notification was missed, use the last durable checkpoint.
        let end = if entering_sleep { now } else { confirmed };
        if !suspended {
            let count = tx
                .execute(
                    "UPDATE intervals SET ended = ?1 WHERE id = ?2 AND ended IS NULL",
                    [end, id],
                )
                .map_err(storage_error)?;
            if count != 1 {
                return Err("Не удалось подтвердить прерванную запись.".into());
            }
        }
        if !entering_sleep && now == end {
            tx.execute("DELETE FROM timer_state", [])
                .map_err(storage_error)?;
        } else {
            let reason = if matches!(event, Event::Startup) && !suspended {
                "crash"
            } else {
                "sleep"
            };
            let returned = (!entering_sleep).then_some(now);
            tx.execute(
                "UPDATE timer_state SET confirmed = ?1, reason = ?2, returned = ?3",
                params![end, reason, returned],
            )
            .map_err(storage_error)?;
        }
        tx.commit().map_err(storage_error)
    }
}

pub(super) fn active_id(db: &Connection) -> Result<Option<i64>, String> {
    db.query_row("SELECT id FROM intervals WHERE ended IS NULL", [], |row| {
        row.get(0)
    })
    .optional()
    .map_err(storage_error)
}

pub(super) fn check_ready(db: &Connection, now: i64) -> Result<(), String> {
    let state = db
        .query_row(
            "SELECT reason IS NOT NULL, confirmed FROM timer_state",
            [],
            |row| Ok((row.get::<_, bool>(0)?, row.get::<_, i64>(1)?)),
        )
        .optional()
        .map_err(storage_error)?;
    match state {
        Some((true, _)) => Err("Сначала подтвердите окончание прерванной записи.".into()),
        Some((false, confirmed)) if confirmed > now => Err(CLOCK_ERROR.into()),
        _ => Ok(()),
    }
}

pub(super) fn resolve(db: &Connection, entry_id: i64, end: i64, now: i64) -> Result<(), String> {
    if end > now {
        return Err(CLOCK_ERROR.into());
    }
    let count = db
        .execute(
            "UPDATE intervals SET ended = ?2
             WHERE id = ?1 AND ended = (
                 SELECT confirmed FROM timer_state
                 WHERE entry_id = ?1 AND ?2 BETWEEN confirmed AND returned
             ) AND NOT EXISTS (
                 SELECT 1 FROM intervals next
                 WHERE next.id > ?1 AND next.started < ?2
             )",
            [entry_id, end],
        )
        .map_err(storage_error)?;
    if count != 1 {
        return Err("Проверьте границы прерванной записи.".into());
    }
    db.execute("DELETE FROM timer_state WHERE entry_id = ?1", [entry_id])
        .map_err(storage_error)?;
    Ok(())
}
