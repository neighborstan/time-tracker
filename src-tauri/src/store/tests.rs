// SPDX-License-Identifier: MPL-2.0

use super::*;
use rusqlite::trace::{TraceEvent, TraceEventCodes};
use std::sync::{Arc, Barrier};
use tempfile::tempdir;

const MIDNIGHT: i64 = 1_797_109_200; // 2026-12-13 00:00 UTC+03
const NINE: i64 = MIDNIGHT + 9 * 3600;

fn at(seconds_from_nine: i64) -> Day {
    let now = NINE + seconds_from_nine;
    let start = MIDNIGHT + (now - MIDNIGHT).div_euclid(86_400) * 86_400;
    Day {
        start,
        end: start + 86_400,
        now,
    }
}

fn memory() -> Store {
    Store::open(Path::new(":memory:")).unwrap()
}

#[test]
fn zone_change_regroups_the_same_absolute_interval() {
    let mut store = memory();
    let day =
        |text| crate::clock::day_at(chrono::DateTime::parse_from_rfc3339(text).unwrap()).unwrap();
    let from = day("2026-12-13T00:30:00+03:00");
    let until = day("2026-12-13T00:40:00+03:00");
    store.execute("start", add("А", true), from).unwrap();
    let original = store
        .execute("end", Action::Pause { entry_id: 1 }, until)
        .unwrap();
    let shifted = store.snapshot(day("2026-12-12T22:40:00+01:00")).unwrap();
    check(&original, &[600]);
    check(&shifted, &[600]);
    assert_eq!(original.entries, shifted.entries);
    assert_ne!(original.day.start, shifted.day.start);
    check(
        &store.snapshot(day("2026-12-13T00:01:00+01:00")).unwrap(),
        &[0],
    );
}

#[test]
fn moving_the_clock_back_keeps_closed_time_and_prevents_overlaps() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("clock.sqlite");
    let mut store = Store::open(&path).unwrap();
    store.execute("start", add("А", true), at(0)).unwrap();
    let paused = store
        .execute("pause", Action::Pause { entry_id: 1 }, at(600))
        .unwrap();
    drop(store);

    let mut store = Store::open(&path).unwrap();
    for offset in [-300, 0, 300, 600] {
        let snapshot = store.snapshot(at(offset)).unwrap();
        check(&snapshot, &[600]);
        assert_eq!(snapshot.entries, paused.entries);
    }
    assert!(store.execute("edit", edit(600, 60), at(300)).is_err());
    let start = || Action::Start { task_id: 1 };
    assert!(store.execute("restart", start(), at(599)).is_err());
    let resumed = store.execute("restart", start(), at(600)).unwrap();
    check(&resumed, &[600]);
    assert_eq!(resumed.entries.len(), 2);
    assert_eq!(resumed.entries[1].start, NINE + 600);
    assert!(resumed.entries[1].end.is_none());
}

#[test]
fn offline_workday_spans_midnight_and_survives_an_edit_and_restart() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("workday.sqlite");
    let midnight: i64 = 15 * 3600;
    let today = |offset: i64| at(midnight + offset);
    {
        let mut store = Store::open(&path).unwrap();
        store.execute("one", add("А", true), today(-600)).unwrap();
        store.execute("two", add("Б", false), today(-300)).unwrap();
        let after = store
            .execute("switch", Action::Start { task_id: 2 }, today(600))
            .unwrap();
        check(&after, &[600, 0]);
        let paused = store
            .execute("pause", Action::Pause { entry_id: 2 }, today(2400))
            .unwrap();
        check(&paused, &[600, 1800]);
        let change = Action::Edit {
            entry_id: 2,
            expected_end: today(2400).now,
            end: today(1500).now,
        };
        let edited = store.execute("edit", change, today(2410)).unwrap();
        check(&edited, &[600, 900]);
        store
            .execute("resume", Action::Start { task_id: 1 }, today(2500))
            .unwrap();
        store.shutdown(today(2503).now).unwrap();
    }
    let reopened = Store::open(&path).unwrap();
    let next = reopened.snapshot(today(2600)).unwrap();
    assert!(next.entries.iter().all(|e| e.end.is_some()));
    check(&next, &[603, 900]);
    check(&reopened.snapshot(today(-1)).unwrap(), &[600, 0]);
}

fn add(name: &str, start: bool) -> Action {
    Action::Add {
        color: 280,
        name: name.into(),
        start,
    }
}

fn edit(expected: i64, end: i64) -> Action {
    Action::Edit {
        entry_id: 1,
        expected_end: NINE + expected,
        end: NINE + end,
    }
}

fn check(snapshot: &Snapshot, expected: &[i64]) {
    let day = snapshot.day;
    let seconds: Vec<_> = snapshot.tasks.iter().map(|t| t.seconds).collect();
    assert_eq!(seconds, expected);
    let journal: i64 = snapshot
        .entries
        .iter()
        .map(|e| e.end.unwrap_or(day.now).min(day.end) - e.start.max(day.start))
        .sum();
    assert_eq!(journal, expected.iter().sum::<i64>());
}

#[test]
fn closed_profile_and_its_copy_keep_identifiers_and_totals() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("history.db");
    let copy = dir.path().join("restored.db");
    let expected = {
        let mut store = Store::open(&path).unwrap();
        store.execute("a", add("А", true), at(7)).unwrap();
        store
            .execute("b", Action::Pause { entry_id: 1 }, at(73))
            .unwrap()
    };
    check(&expected, &[66]);
    std::fs::copy(&path, &copy).unwrap();
    for file in [path, copy] {
        let mut store = Store::open(&file).unwrap();
        assert_eq!(store.snapshot(at(73)).unwrap(), expected);
        assert_eq!(
            store.execute("a", add("А", true), at(73)).unwrap(),
            expected
        );
    }
}

#[test]
fn newer_schema_is_left_untouched() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("future.db");
    let store = Store::open(&path).unwrap();
    store.db.pragma_update(None, "user_version", 42).unwrap();
    drop(store);
    assert!(Store::open(&path).is_err());
    let db = Connection::open(path).unwrap();
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 42);
}

#[test]
fn add_distinguishes_recording_a_name_from_switching() {
    let mut store = memory();
    store.execute("a", add(" Звонок ", true), at(0)).unwrap();
    store.execute("b", add("Б", false), at(60)).unwrap();
    let result = store.execute("c", add("  ", true), at(180)).unwrap();
    check(&result, &[180, 0, 0]);
    assert_eq!(result.tasks[0].name, "Звонок");
    assert_eq!(result.tasks[2].name, "Задача 3");
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.entries[0].end, Some(result.entries[1].start));
    assert_eq!(result.entries[1].task_id, 3);
    assert_eq!(result.entries[1].end, None);
    assert!(store
        .execute("d", Action::Pause { entry_id: 1 }, at(190))
        .is_err());
    check(&store.snapshot(at(200)).unwrap(), &[180, 0, 20]);
}

#[test]
fn navigation_and_gaps_add_no_time() {
    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    let visible_again = store.snapshot(at(300)).unwrap();
    check(&visible_again, &[300]);
    assert_eq!(visible_again.entries.len(), 1);
    store.execute("b", add("Б", true), at(300)).unwrap();
    let paused = store
        .execute("pause", Action::Pause { entry_id: 2 }, at(420))
        .unwrap();
    check(&paused, &[300, 120]);
    assert!(paused.entries.iter().all(|e| e.end.is_some()));

    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    store
        .execute("pause", Action::Pause { entry_id: 1 }, at(1200))
        .unwrap();
    store.execute("b", add("Б", true), at(2100)).unwrap();
    let result = store
        .execute("stop", Action::Pause { entry_id: 2 }, at(3600))
        .unwrap();
    check(&result, &[1200, 1500]);
    assert_eq!(
        result.entries[1].start - result.entries[0].end.unwrap(),
        900
    );
}

#[test]
fn failed_switch_rolls_back_both_stop_and_token() {
    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    store.execute("b", add("Б", false), at(0)).unwrap();
    store
        .db
        .execute_batch(
            "CREATE TRIGGER reject_start BEFORE INSERT ON intervals
         BEGIN SELECT RAISE(ABORT, 'write failed'); END;",
        )
        .unwrap();
    let switch = Action::Start { task_id: 2 };
    assert!(store.execute("c", switch.clone(), at(60)).is_err());
    let running = store.snapshot(at(120)).unwrap();
    check(&running, &[120, 0]);
    assert_eq!(running.entries[0].end, None);
    store.db.execute_batch("DROP TRIGGER reject_start").unwrap();
    let switched = store.execute("c", switch, at(120)).unwrap();
    assert_eq!(switched.entries[0].end, Some(NINE + 120));
    assert_eq!(switched.entries[1].end, None);
}

#[test]
fn concurrent_starts_and_database_constraint_keep_one_active_timer() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("concurrent.db");
    let mut store = Store::open(&path).unwrap();
    store.execute("a", add("А", false), at(0)).unwrap();
    store.execute("b", add("Б", false), at(0)).unwrap();
    let barrier = Arc::new(Barrier::new(2));
    let handles = [1, 2].map(|task_id| {
        let mut writer = Store::open(&path).unwrap();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            writer
                .execute(&task_id.to_string(), Action::Start { task_id }, at(0))
                .unwrap()
        })
    });
    for handle in handles {
        assert_eq!(handle.join().unwrap().entries.len(), 1);
    }
    let state = store.snapshot(at(60)).unwrap();
    assert_eq!(state.entries.len(), 1);
    assert!(store
        .db
        .execute(
            "INSERT INTO intervals(task_id, started) VALUES (1, ?1)",
            [NINE]
        )
        .is_err());
    let active = &state.entries[0];
    let result = store
        .execute(
            "p",
            Action::Pause {
                entry_id: active.id,
            },
            at(60),
        )
        .unwrap();
    check(
        &result,
        if active.task_id == 1 {
            &[60, 0]
        } else {
            &[0, 60]
        },
    );
}

#[test]
fn stale_replay_preserves_active_task_and_returning_to_a_task_sums_both_spans() {
    let mut store = memory();
    store.execute("a", add("А", false), at(0)).unwrap();
    store.execute("b", add("Б", false), at(0)).unwrap();
    let start = Action::Start { task_id: 1 };
    store.execute("c", start.clone(), at(0)).unwrap();
    store
        .execute("d", Action::Start { task_id: 2 }, at(120))
        .unwrap();
    let replay = store.execute("c", start.clone(), at(300)).unwrap();
    check(&replay, &[120, 180]);
    assert_eq!(replay.entries.len(), 2);
    assert_eq!(replay.entries[1].end, None);
    store.execute("e", start, at(300)).unwrap();
    let result = store.snapshot(at(361)).unwrap();
    check(&result, &[181, 180]);
    assert_eq!(result.entries[1].task_id, 2);
}

#[test]
fn midnight_clips_without_changing_raw_bounds() {
    const NEXT: i64 = 15 * 3600;
    for (before, after) in [(600, 600), (1, 0), (120, 180)] {
        let mut store = memory();
        let from = at(NEXT - before);
        let until = at(NEXT + after);
        store.execute("a", add("А", true), from).unwrap();
        let running = store.snapshot(until).unwrap();
        check(&running, &[after]);
        assert_eq!(running.entries[0].start, from.now);
        let closed = store
            .execute("p", Action::Pause { entry_id: 1 }, until)
            .unwrap();
        check(&closed, &[after]);
        assert_eq!(closed.entries.is_empty(), after == 0);
        check(&store.snapshot(at(NEXT - 1)).unwrap(), &[before]);
        assert!(store
            .execute("edit", edit(NEXT + after, NEXT + 1), at(NEXT + 700))
            .is_err());
    }
}

#[test]
fn repeated_local_hour_uses_elapsed_seconds() {
    let mut store = memory();
    let mut day = Day {
        start: 1_792_879_200,
        end: 1_792_969_200,
        now: 1_792_888_200,
    };
    store.execute("a", add("А", true), day).unwrap(); // 02:30 UTC+02
    day.now = 1_792_891_800; // 02:30 UTC+01
    check(
        &store
            .execute("p", Action::Pause { entry_id: 1 }, day)
            .unwrap(),
        &[3600],
    );
}

#[test]
fn editing_validates_neighbors_and_rejects_stale_values() {
    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    store
        .execute("p", Action::Pause { entry_id: 1 }, at(3600))
        .unwrap();
    assert!(store.execute("future", edit(3600, 4200), at(3900)).is_err());
    store.execute("b", add("Б", true), at(4500)).unwrap();
    for end in [0, 4560] {
        assert!(store.execute("bad", edit(3600, end), at(4800)).is_err());
    }
    check(&store.snapshot(at(4800)).unwrap(), &[3600, 300]);
    let result = store.execute("edit", edit(3600, 4500), at(4800)).unwrap();
    check(&result, &[4500, 300]);
    assert!(store.execute("stale", edit(3600, 2700), at(4800)).is_err());
    assert_eq!(store.snapshot(at(4800)).unwrap(), result);
}

#[test]
fn last_edit_survives_restart_and_undo_preserves_new_time() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("edit.db");
    let mut store = Store::open(&path).unwrap();
    store.execute("a", add("А", true), at(0)).unwrap();
    store
        .execute("p", Action::Pause { entry_id: 1 }, at(3600))
        .unwrap();
    let first = store.execute("edit", edit(3600, 3300), at(3600)).unwrap();
    let second = store.execute("again", edit(3300, 3600), at(3600)).unwrap();
    let saved = store.execute("last", edit(3600, 2700), at(3600)).unwrap();
    drop(store);
    let mut store = Store::open(&path).unwrap();
    let restored = store.snapshot(at(3600)).unwrap();
    assert_eq!(saved, restored);
    check(&restored, &[2700]);
    store.execute("b", add("Б", true), at(3600)).unwrap();
    for stale in [first, second] {
        assert!(store
            .execute(
                "stale",
                Action::Undo {
                    edit_id: stale.undo_id.unwrap()
                },
                at(3720)
            )
            .is_err());
    }
    let undone = store
        .execute(
            "undo",
            Action::Undo {
                edit_id: saved.undo_id.unwrap(),
            },
            at(3720),
        )
        .unwrap();
    check(&undone, &[3600, 120]);
    assert_eq!(undone.undo_id, None);
    assert_eq!(undone.entries[1].end, None);
}

#[test]
fn failed_exit_keeps_the_timer_and_successful_exit_excludes_downtime() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("shutdown.db");
    let mut store = Store::open(&path).unwrap();
    store.execute("a", add("А", true), at(0)).unwrap();
    store.db.execute_batch("PRAGMA query_only = ON").unwrap();
    assert!(store.shutdown(NINE + 2).is_err());
    assert_eq!(store.snapshot(at(2)).unwrap().entries[0].end, None);
    store.db.execute_batch("PRAGMA query_only = OFF").unwrap();
    store.shutdown(NINE + 3).unwrap();
    drop(store);
    let snapshot = Store::open(&path).unwrap().snapshot(at(15)).unwrap();
    check(&snapshot, &[3]);
    assert_eq!(snapshot.entries[0].end, Some(NINE + 3));
}

#[test]
fn forty_tasks_and_journal_use_a_single_aggregate() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static QUERIES: AtomicUsize = AtomicUsize::new(0);
    static AGGREGATES: AtomicUsize = AtomicUsize::new(0);
    let mut store = memory();
    for i in 0..40 {
        store
            .execute(&format!("add-{i}"), add("", true), at(i * 60))
            .unwrap();
    }
    store.db.trace_v2(
        TraceEventCodes::SQLITE_TRACE_STMT,
        Some(|event| {
            if let TraceEvent::Stmt(_, sql) = event {
                QUERIES.fetch_add(1, Ordering::Relaxed);
                if sql.contains("SUM(") {
                    AGGREGATES.fetch_add(1, Ordering::Relaxed);
                }
            }
        }),
    );
    let result = store.snapshot(at(2400)).unwrap();
    assert_eq!(QUERIES.load(Ordering::Relaxed), 1);
    assert_eq!(AGGREGATES.load(Ordering::Relaxed), 1);
    check(&result, &[60; 40]);
    assert_eq!(result.entries.len(), 40);
    assert_eq!(result.tasks[0].id, 1);
    assert_eq!(result.tasks[39].id, 40);
}

mod interruptions;
mod journal;
mod tasks;
