// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::model::Recovery;

fn resolve(entry_id: i64, end: i64) -> Action {
    Action::ResolveRecovery { entry_id, end }
}

fn first_version(path: &Path) -> Connection {
    let db = Connection::open(path).unwrap();
    db.execute_batch(SCHEMA).unwrap();
    db.pragma_update(None, "application_id", APPLICATION_ID)
        .unwrap();
    db.pragma_update(None, "user_version", 1).unwrap();
    db.execute("INSERT INTO tasks VALUES (7,'Созвон')", [])
        .unwrap();
    db.execute(
        "INSERT INTO intervals VALUES(31,7,?1,?2)",
        [NINE - 3600, NINE - 3000],
    )
    .unwrap();
    db.execute("INSERT INTO commands VALUES (4, 'first')", [])
        .unwrap();
    db
}

fn assert_original(db: &Connection) {
    let version: i64 = db
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 1);
    let entry: (i64, i64, i64) = db
        .query_row(
            "SELECT id,task_id,ended-started FROM intervals WHERE ended IS NOT NULL",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(entry, (31, 7, 600));
    assert!(!db.table_exists(None, "timer_state").unwrap());
}

#[test]
fn upgrade_preserves_closed_history_and_leaves_the_backup_readable() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("v1.db");
    let copy = dir.path().join("original.db");
    drop(first_version(&path));
    std::fs::copy(&path, &copy).unwrap();

    let mut store = Store::open(&path).unwrap();
    store.recover_startup(NINE).unwrap();
    let snapshot = store.snapshot(at(0)).unwrap();
    assert!(snapshot.recovery.is_none());
    assert_eq!(snapshot.entries[0].id, 31);
    assert_eq!(snapshot.tasks[0].id, 7);
    check(&snapshot, &[600]);
    assert_eq!(
        snapshot,
        store.execute("first", add("Дубль", true), at(0)).unwrap()
    );
    assert_original(&Connection::open(&copy).unwrap());
}

#[test]
fn upgrade_uses_only_the_start_of_an_unfinished_record() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("v1.db");
    first_version(&path)
        .execute("INSERT INTO intervals VALUES (32,7,?1,NULL)", [NINE])
        .unwrap();

    let mut store = Store::open(&path).unwrap();
    store.recover_startup(NINE + 3600).unwrap();
    let old = store.snapshot(at(3600)).unwrap();
    check(&old, &[600]);
    assert_eq!(
        old.recovery.unwrap(),
        Recovery {
            entry_id: 32,
            task_id: 7,
            start: NINE,
            confirmed: NINE,
            returned: NINE + 3600,
            reason: "crash".into()
        }
    );
    store
        .execute("restore", resolve(32, NINE + 600), at(3600))
        .unwrap();
    drop(store);
    let mut reopened = Store::open(&path).unwrap();
    reopened.recover_startup(NINE + 7200).unwrap();
    let saved = reopened.snapshot(at(7200)).unwrap();
    check(&saved, &[1200]);
    assert_eq!(saved.entries.len(), 2);
    assert!(saved.recovery.is_none());
}

#[test]
fn migration_rolls_back_if_it_cannot_initialize_one_timer() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("v1.db");
    {
        let db = first_version(&path);
        // Two active records will violate the singleton constraint after table creation.
        db.execute_batch("DROP INDEX one_active").unwrap();
        db.execute(
            "INSERT INTO intervals VALUES(32,7,?1,NULL),(33,7,?1,NULL)",
            [NINE],
        )
        .unwrap();
    }
    assert!(Store::open(&path).is_err());
    let db = Connection::open(&path).unwrap();
    assert_original(&db);
    let rows: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM intervals WHERE ended IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(rows, 2);
}

#[test]
fn checkpoints_follow_only_the_current_record_and_never_move_back() {
    let mut store = memory();
    store.recover_startup(NINE).unwrap();
    assert_eq!(store.active_id().unwrap(), None);
    store.execute("first", add("A", true), at(0)).unwrap();
    store.checkpoint(1, NINE + 30).unwrap();
    store.execute("second", add("Б", true), at(60)).unwrap();
    assert_eq!(store.active_id().unwrap(), Some(2));
    store.checkpoint(2, NINE + 90).unwrap();
    store.checkpoint(1, NINE + 120).unwrap();
    store.checkpoint(2, NINE + 70).unwrap();
    assert!(store.shutdown(NINE + 80).is_err());
    assert!(store.recover_startup(NINE + 80).is_err());
    store.recover_startup(NINE + 300).unwrap();
    let pending = store.snapshot(at(300)).unwrap();
    check(&pending, &[60, 30]);
    assert_eq!(pending.recovery.unwrap().confirmed, NINE + 90);
    assert_eq!(store.active_id().unwrap(), None);
}

#[test]
fn pause_and_normal_shutdown_do_not_leave_a_recovery() {
    let mut store = memory();
    store.execute("start", add("A", true), at(0)).unwrap();
    store.checkpoint(1, NINE + 30).unwrap();
    store
        .execute("pause", Action::Pause { entry_id: 1 }, at(60))
        .unwrap();
    store.checkpoint(1, NINE + 90).unwrap();
    store.suspend(NINE + 100).unwrap();
    store.resume(NINE + 180).unwrap();
    store
        .execute("again", Action::Start { task_id: 1 }, at(180))
        .unwrap();
    store.checkpoint(2, NINE + 210).unwrap();
    store.shutdown(NINE + 240).unwrap();
    store.recover_startup(NINE + 3600).unwrap();
    let final_state = store.snapshot(at(3600)).unwrap();
    check(&final_state, &[120]);
    assert!(final_state.recovery.is_none());
}

#[test]
fn crash_recovery_freezes_at_the_first_return_and_survives_exit() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("interrupted.db");
    {
        let mut store = Store::open(&path).unwrap();
        store.execute("a", add("Созвон", true), at(0)).unwrap();
        store.checkpoint(1, NINE + 120).unwrap();
    }
    let mut store = Store::open(&path).unwrap();
    store.recover_startup(NINE + 3600).unwrap();
    let snapshot = store.snapshot(at(4500)).unwrap();
    check(&snapshot, &[120]);
    let question = Recovery {
        entry_id: 1,
        task_id: 1,
        start: NINE,
        confirmed: NINE + 120,
        returned: NINE + 3600,
        reason: "crash".into(),
    };
    assert_eq!(snapshot.recovery.as_ref(), Some(&question));
    assert_eq!(question.returned - question.confirmed, 3480);
    for action in [
        Action::Start { task_id: 1 },
        edit(120, 180),
        add("Б", false),
        resolve(1, NINE + 119),
        resolve(1, NINE + 3601),
        resolve(2, NINE + 180),
    ] {
        assert!(store.execute("invalid", action, at(4500)).is_err());
    }
    store.shutdown(NINE + 4500).unwrap();
    drop(store);
    let mut store = Store::open(&path).unwrap();
    let late = at(9 * 3600);
    store.recover_startup(late.now).unwrap();
    let pending = store.snapshot(late).unwrap();
    assert_eq!(pending.recovery, Some(question));
    check(&pending, &[120]);
    store.execute("keep", resolve(1, NINE + 120), late).unwrap();
    drop(store);
    let mut store = Store::open(&path).unwrap();
    store.recover_startup(late.now + 30).unwrap();
    let saved = store.snapshot(at(9 * 3600 + 30)).unwrap();
    assert!(saved.recovery.is_none());
    check(&saved, &[120]);
}

#[test]
fn failure_and_redelivery_do_not_duplicate_a_resolution() {
    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    store.checkpoint(1, NINE + 120).unwrap();
    store.recover_startup(NINE + 3600).unwrap();
    let before = store.snapshot(at(4500)).unwrap();
    store
        .db
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE DELETE ON timer_state
         BEGIN SELECT RAISE(ABORT, 'failed'); END;",
        )
        .unwrap();
    let command = resolve(1, NINE + 180);
    assert!(store.execute("answer", command.clone(), at(4500)).is_err());
    assert_eq!(store.snapshot(at(4500)).unwrap(), before);
    store.db.execute_batch("DROP TRIGGER refuse").unwrap();
    let saved = store.execute("answer", command.clone(), at(4500)).unwrap();
    check(&saved, &[180]);
    assert!(saved.recovery.is_none());
    assert_eq!(
        saved,
        store.execute("answer", command.clone(), at(4500)).unwrap()
    );
    assert!(store.execute("stale", command.clone(), at(4500)).is_err());
    store
        .execute("again", Action::Start { task_id: 1 }, at(4560))
        .unwrap();
    let result = store
        .execute("stop", Action::Pause { entry_id: 2 }, at(4620))
        .unwrap();
    check(&result, &[240]);
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result, store.execute("answer", command, at(4620)).unwrap());
}

#[test]
fn interrupted_before_the_first_checkpoint_can_be_kept_at_zero() {
    let mut store = memory();
    store.execute("start", add("А", true), at(0)).unwrap();
    store.recover_startup(NINE + 60).unwrap();
    let before = store.snapshot(at(60)).unwrap();
    check(&before, &[0]);
    let wire = serde_json::to_value(&before).unwrap();
    assert_eq!(
        wire["recovery"],
        serde_json::json!({"entryId":1,"taskId":1,"start":NINE,"confirmed":NINE,"returned":NINE+60,"reason":"crash"})
    );
    let command = serde_json::from_value(
        serde_json::json!({"type":"resolveRecovery","entryId":1,"end":NINE}),
    )
    .unwrap();
    let result = store.execute("answer", command, at(60)).unwrap();
    check(&result, &[0]);
    assert!(result.recovery.is_none());
    assert_eq!(store.active_id().unwrap(), None);
}

#[test]
fn sleep_freezes_the_end_and_keeps_only_the_first_resume() {
    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    store.checkpoint(1, NINE + 270).unwrap();
    store.suspend(NINE + 300).unwrap();
    store.checkpoint(1, NINE + 600).unwrap();
    store.suspend(NINE + 900).unwrap();
    assert_eq!(store.active_id().unwrap(), None);
    assert!(store
        .execute("start", Action::Start { task_id: 1 }, at(1500))
        .is_err());
    store.resume(NINE + 2100).unwrap();
    store.resume(NINE + 2120).unwrap();
    let pending = store.snapshot(at(2700)).unwrap();
    check(&pending, &[300]);
    let question = pending.recovery.unwrap();
    assert_eq!(question.reason, "sleep");
    assert_eq!(question.returned - question.confirmed, 1800);
    let done = store
        .execute("answer", resolve(1, question.returned), at(2700))
        .unwrap();
    check(&done, &[2100]);
    assert_eq!(done.entries[0].end, Some(NINE + 2100));
    assert_eq!(store.active_id().unwrap(), None);
}

#[test]
fn missed_suspend_and_restart_during_sleep_both_recover() {
    for missed_suspend in [true, false] {
        let mut store = memory();
        store.execute("start", add("A", true), at(0)).unwrap();
        store.checkpoint(1, NINE + 90).unwrap();
        if missed_suspend {
            store.resume(NINE + 300).unwrap();
        } else {
            store.suspend(NINE + 90).unwrap();
            store.recover_startup(NINE + 300).unwrap();
        }
        let state = store.snapshot(at(300)).unwrap();
        check(&state, &[90]);
        assert_eq!(state.recovery.unwrap().reason, "sleep");
    }
}

#[test]
fn recovering_another_task_preserves_undo() {
    let mut store = memory();
    store.execute("a", add("A", true), at(0)).unwrap();
    store.execute("b", add("Б", true), at(60)).unwrap();
    let edit_id = store
        .execute("edit", edit(60, 40), at(70))
        .unwrap()
        .undo_id
        .unwrap();
    store.suspend(NINE + 100).unwrap();
    store.resume(NINE + 200).unwrap();
    let undo = Action::Undo { edit_id };
    assert!(store.execute("undo", undo.clone(), at(200)).is_err());
    let saved = store
        .execute("answer", resolve(2, NINE + 120), at(200))
        .unwrap();
    assert_eq!(saved.undo_id, Some(edit_id));
    let result = store.execute("undo", undo, at(200)).unwrap();
    check(&result, &[60, 60]);
}

#[test]
fn midnight_recovery_is_split_by_local_day_and_survives_reopening() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("midnight.db");
    let mut store = Store::open(&path).unwrap();
    let previous = at(-9 * 3600 - 1);
    let current = at(-9 * 3600 + 1500);
    store
        .execute("a", add("А", true), at(-9 * 3600 - 600))
        .unwrap();
    store.suspend(MIDNIGHT - 300).unwrap();
    store.resume(current.now).unwrap();
    check(&store.snapshot(previous).unwrap(), &[300]);
    check(&store.snapshot(current).unwrap(), &[0]);
    store
        .execute("answer", resolve(1, current.now), current)
        .unwrap();
    drop(store);
    let mut store = Store::open(&path).unwrap();
    store.recover_startup(current.now).unwrap();
    check(&store.snapshot(previous).unwrap(), &[600]);
    let after = store.snapshot(current).unwrap();
    check(&after, &[1500]);
    let shifted = Day {
        start: MIDNIGHT - 86400 + 7200,
        end: MIDNIGHT + 7200,
        now: current.now,
    };
    let shifted = store.snapshot(shifted).unwrap();
    check(&shifted, &[2100]);
    assert_eq!(after.entries, shifted.entries);
}

#[test]
fn repeated_hour_does_not_collapse_the_recovery_window() {
    let mut store = memory();
    let mut day = Day {
        start: 1_792_879_200,
        end: 1_792_969_200,
        now: 1_792_888_200,
    };
    store.execute("a", add("А", true), day).unwrap();
    store.suspend(day.now + 300).unwrap(); // 02:35 UTC+02
    day.now += 3900; // 02:35 UTC+01
    store.resume(day.now).unwrap();
    let pending = store.snapshot(day).unwrap();
    check(&pending, &[300]);
    let q = pending.recovery.unwrap();
    assert_eq!(q.returned - q.confirmed, 3600);
    check(
        &store
            .execute("answer", resolve(1, q.returned), day)
            .unwrap(),
        &[3900],
    );
}

#[test]
fn failed_interruption_rolls_back_both_the_timer_and_its_checkpoint() {
    let mut store = memory();
    store.execute("start", add("А", true), at(0)).unwrap();
    store.checkpoint(1, NINE + 30).unwrap();
    store
        .db
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE UPDATE ON timer_state
         BEGIN SELECT RAISE(ABORT, 'failed'); END;",
        )
        .unwrap();
    assert!(store.checkpoint(1, NINE + 60).is_err());
    assert!(store.suspend(NINE + 70).is_err());
    assert_eq!(store.active_id().unwrap(), Some(1));
    assert_eq!(store.confirmed().unwrap(), Some(NINE + 30));
    store.db.execute_batch("DROP TRIGGER refuse").unwrap();
    store.resume(NINE + 300).unwrap();
    let pending = store.snapshot(at(300)).unwrap();
    check(&pending, &[30]);
    assert_eq!(pending.recovery.unwrap().confirmed, NINE + 30);
}

#[test]
fn no_gap_means_no_question_and_an_earlier_return_is_rejected() {
    let mut store = memory();
    store.execute("start", add("А", true), at(0)).unwrap();
    store.suspend(NINE + 70).unwrap();
    assert!(store.resume(NINE + 69).is_err());
    assert_eq!(store.confirmed().unwrap(), Some(NINE + 70));
    store.resume(NINE + 70).unwrap();
    let state = store.snapshot(at(120)).unwrap();
    check(&state, &[70]);
    assert_eq!(store.active_id().unwrap(), None);
    assert_eq!(store.confirmed().unwrap(), None);
    assert!(state.recovery.is_none());
}

#[test]
fn recovery_cannot_overlap_a_later_record() {
    let mut store = memory();
    store.execute("start", add("А", true), at(0)).unwrap();
    store.suspend(NINE + 30).unwrap();
    store.resume(NINE + 300).unwrap();
    store
        .db
        .execute(
            "INSERT INTO intervals(task_id,started,ended) VALUES(1,?1,?2)",
            [NINE + 60, NINE + 90],
        )
        .unwrap();
    assert!(store
        .execute("answer", resolve(1, NINE + 61), at(300))
        .is_err());
    let saved = store
        .execute("answer", resolve(1, NINE + 60), at(300))
        .unwrap();
    check(&saved, &[90]);
}

#[test]
fn reversed_clock_does_not_hide_the_running_timer_or_shrink_its_confirmed_time() {
    let mut store = memory();
    store.execute("start", add("А", true), at(0)).unwrap();
    store.checkpoint(1, NINE + 120).unwrap();
    for time in [-300, 60] {
        assert_eq!(store.snapshot(at(time)).unwrap_err(), recovery::CLOCK_ERROR);
        assert!(store.shutdown(NINE + time).is_err());
    }
    let corrected = store.snapshot(at(125)).unwrap();
    check(&corrected, &[125]);
    assert_eq!(corrected.entries[0].end, None);
}
