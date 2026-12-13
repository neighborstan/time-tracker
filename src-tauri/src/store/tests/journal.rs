// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::clock::past_days;
use crate::model::Entry;
use chrono::DateTime;
use std::sync::atomic::{AtomicUsize, Ordering};

fn past(from: &str, count: u8) -> Vec<Day> {
    let now = DateTime::parse_from_rfc3339("2026-12-14T09:00:00+03:00").unwrap();
    past_days(from, count, now).unwrap()
}

#[test]
fn accepts_only_past_dates_and_bounded_periods() {
    let now = DateTime::parse_from_rfc3339("2026-12-14T00:00:00+03:00").unwrap();
    for invalid in [
        "",
        "0000-01-01",
        "2026-02-29",
        "2026-1-02",
        "2026-12-14",
        "2026-12-15",
    ] {
        assert!(past_days(invalid, 1, now).is_err());
    }
    assert!(past_days("2026-12-13", 2, now).is_err());
    assert!(past_days("2026-11-01", 0, now).is_err());
    assert!(past_days("2026-11-01", 32, now).is_err());
    let days = past_days("2026-11-13", 31, now).unwrap();
    assert_eq!(days.len(), 31);
    assert_eq!(days.last().unwrap().end, now.timestamp());
    assert!(days.windows(2).all(|pair| pair[0].end == pair[1].start));
}

#[test]
fn viewing_yesterday_clips_the_running_timer_without_writing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("journal.sqlite");
    let mut store = Store::open(&path).unwrap();
    let now = at(-9 * 3600 + 180);
    let yesterday = past("2026-12-12", 1)[0];
    store
        .execute("start", add("А", true), at(-9 * 3600 - 120))
        .unwrap();
    store.checkpoint(1, MIDNIGHT + 150).unwrap();

    store.db.execute_batch("PRAGMA query_only = ON").unwrap();
    let before = store.snapshot(now).unwrap();
    check(&before, &[180]);
    assert!(store.snapshot(yesterday).is_err());
    let result = store.journal_day(yesterday).unwrap();
    assert_eq!(result.day.end, MIDNIGHT);
    assert_eq!(result.day.now, MIDNIGHT);
    assert_eq!(result.seconds, 120);
    assert_eq!(
        result.entries,
        [Entry {
            id: 1,
            task_id: 1,
            start: MIDNIGHT - 120,
            end: Some(MIDNIGHT)
        }]
    );
    assert_eq!(store.journal_totals(&[yesterday]).unwrap(), [120]);
    assert_eq!(store.snapshot(now).unwrap(), before);
    assert_eq!(store.confirmed().unwrap(), Some(MIDNIGHT + 150));

    store.db.execute_batch("PRAGMA query_only = OFF").unwrap();
    store.shutdown(now.now).unwrap();
    drop(store);
    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.journal_day(yesterday).unwrap(), result);
    assert_eq!(
        reopened.journal_totals(&past("2026-12-11", 3)).unwrap(),
        [0, 120, 180]
    );
}

#[test]
fn recovery_counts_only_confirmed_time_until_the_user_decides() {
    let mut store = memory();
    let now = at(-9 * 3600 + 180);
    let days = past("2026-12-12", 2);
    store
        .execute("start", add("А", true), at(-9 * 3600 - 120))
        .unwrap();
    store.checkpoint(1, MIDNIGHT - 90).unwrap();
    store.recover_startup(now.now).unwrap();
    let pending = store.snapshot(now).unwrap();
    assert!(pending.recovery.is_some());
    assert_eq!(store.journal_day(days[0]).unwrap().seconds, 30);
    assert_eq!(store.snapshot(now).unwrap(), pending);
    let action = Action::ResolveRecovery {
        entry_id: 1,
        end: MIDNIGHT + 10,
    };
    let resolved = store.execute("confirm", action, now).unwrap();
    check(&resolved, &[10]);
    assert_eq!(store.journal_day(days[0]).unwrap().seconds, 120);
    assert_eq!(store.journal_totals(&days).unwrap(), [120, 10]);
}

#[test]
fn one_range_read_splits_long_intervals_and_excludes_empty_spans() {
    static READS: AtomicUsize = AtomicUsize::new(0);
    let store = memory();
    let day = |start, end| Day {
        start,
        end,
        now: end,
    };
    let days = [day(0, 82800), day(82800, 172800), day(172800, 259200)];
    store
        .db
        .execute_batch(
            "
        INSERT INTO tasks(id, name) VALUES (1, 'А');
        INSERT INTO intervals(task_id, started, ended) VALUES
          (1, -60, 0), (1, 0, 0), (1, 1, 172800), (1, 172800, 172800),
          (1, 172801, 172861), (1, 259190, 259201);
    ",
        )
        .unwrap();
    store.db.trace_v2(
        TraceEventCodes::SQLITE_TRACE_STMT,
        Some(|event| {
            if let TraceEvent::Stmt(_, _) = event {
                READS.fetch_add(1, Ordering::Relaxed);
            }
        }),
    );
    let totals = store.journal_totals(&days).unwrap();
    assert_eq!(READS.load(Ordering::Relaxed), 1);
    assert_eq!(totals, [82799, 90000, 70]);
    for (i, day) in days.into_iter().enumerate() {
        let detail = store.journal_day(day).unwrap();
        assert_eq!(detail.seconds, totals[i]);
        assert_eq!(detail.entries.len(), [1, 1, 2][i]);
        assert!(detail.entries.iter().all(|e| {
            day.start <= e.start && e.start < e.end.unwrap() && e.end.unwrap() <= day.end
        }));
    }
    let empty = store.journal_day(day(300000, 386400)).unwrap();
    assert!(empty.entries.is_empty());
    assert_eq!(empty.seconds, 0);
}

#[test]
fn moving_time_zone_regroups_the_same_absolute_interval() {
    let mut store = memory();
    store
        .execute("start", add("А", true), at(-9 * 3600 + 1800))
        .unwrap();
    store.shutdown(MIDNIGHT + 2400).unwrap();
    let dates = past("2026-12-12", 2);
    let shifted = DateTime::parse_from_rfc3339("2026-12-14T09:00:00+01:00").unwrap();
    let other = past_days("2026-12-12", 2, shifted).unwrap();
    assert_eq!(store.journal_totals(&dates).unwrap(), [0, 600]);
    assert_eq!(store.journal_totals(&other).unwrap(), [600, 0]);
    assert_eq!(
        store.journal_day(dates[1]).unwrap().entries,
        store.journal_day(other[0]).unwrap().entries
    );
}
