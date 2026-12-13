// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::model::{ExpectedDay, RemovalDay, RemovalPreview};
use chrono::{DateTime, Local, TimeZone};

fn archive(task_id: i64, entry_id: Option<i64>) -> Action {
    Action::ArchiveTask { task_id, entry_id }
}

fn update(task_id: i64, name: &str, color: u16) -> Action {
    Action::UpdateTask {
        task_id,
        name: name.into(),
        color,
    }
}

fn preview(store: &Store, id: i64, day: Day) -> RemovalPreview {
    store
        .task_removal_preview(id, Local.timestamp_opt(day.now, 0).unwrap())
        .unwrap()
}

fn delete(preview: &RemovalPreview, confirm_entries: bool) -> Action {
    Action::DeleteTask {
        task_id: preview.task_id,
        expected_count: preview.count,
        expected_seconds: preview.seconds,
        confirm_entries,
        expected_days: preview
            .days
            .iter()
            .map(|d| ExpectedDay {
                date: d.date.clone(),
                removed: d.removed,
            })
            .collect(),
    }
}

fn legacy(path: &Path, version: u8) -> Connection {
    let db = Connection::open(path).unwrap();
    db.execute_batch(SCHEMA).unwrap();
    db.pragma_update(None, "application_id", APPLICATION_ID)
        .unwrap();
    db.pragma_update(None, "user_version", version).unwrap();
    for id in 1..=7 {
        db.execute("INSERT INTO tasks VALUES (?1, 'Задача ' || ?1)", [id])
            .unwrap();
    }
    db.execute(
        "INSERT INTO intervals VALUES(12,7,?1,?2)",
        [NINE, NINE + 600],
    )
    .unwrap();
    if version == 2 {
        db.execute_batch(recovery::MIGRATION).unwrap();
    }
    db
}

#[test]
fn old_profiles_keep_identifiers_colors_and_time() {
    for version in [1, 2] {
        let dir = tempdir().unwrap();
        let path = dir.path().join("old.sqlite");
        drop(legacy(&path, version));
        let mut store = Store::open(&path).unwrap();
        let saved = store.snapshot(at(610)).unwrap();
        assert_eq!(saved.next_task_id, 8);
        assert_eq!(
            saved.tasks.iter().map(|t| t.color).collect::<Vec<_>>(),
            [280, 140, 220, 320, 0, 180, 280]
        );
        assert!(saved.tasks.iter().all(|t| !t.archived));
        assert_eq!(saved.tasks[6].name, "Задача 7");
        assert_eq!(saved.entries[0].id, 12);
        check(&saved, &[0, 0, 0, 0, 0, 0, 600]);
        let active = store.execute("new", add("", true), at(610)).unwrap();
        assert_eq!(active.tasks[7].name, "Задача 8");
        assert_eq!(active.entries[1].id, 13);
        store.shutdown(NINE + 615).unwrap();
        drop(store);
        let reopened = Store::open(&path).unwrap();
        check(
            &reopened.snapshot(at(620)).unwrap(),
            &[0, 0, 0, 0, 0, 0, 600, 5],
        );
        assert_eq!(
            reopened
                .db
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            3
        );
    }
}

#[test]
fn migration_preserves_pending_recovery_and_blocks_changes() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("pending.sqlite");
    legacy(&path, 2)
        .execute(
            "INSERT INTO timer_state VALUES(1,12,?1,'sleep',?2)",
            [NINE + 600, NINE + 900],
        )
        .unwrap();
    let mut store = Store::open(&path).unwrap();
    store.recover_startup(NINE + 1500).unwrap();
    let pending = store.snapshot(at(1500)).unwrap();
    assert_eq!(pending.recovery.as_ref().unwrap().returned, NINE + 900);
    for action in [update(7, "Тест", 9), archive(7, None), add("А", false)] {
        assert!(store.execute("change", action, at(1500)).is_err());
    }
    assert_eq!(store.snapshot(at(1500)).unwrap(), pending);
    store
        .execute(
            "resolve",
            Action::ResolveRecovery {
                entry_id: 12,
                end: NINE + 700,
            },
            at(1500),
        )
        .unwrap();
    let result = store.execute("change", archive(7, None), at(1500)).unwrap();
    assert_eq!(result.tasks[6].total_seconds, 700);
}

#[test]
fn failed_upgrade_leaves_the_previous_schema_and_intervals_intact() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("conflict.sqlite");
    legacy(&path, 2)
        .execute_batch("CREATE TABLE next_ids(test INTEGER)")
        .unwrap();
    assert!(Store::open(&path).is_err());
    let db = Connection::open(path).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert!(db.prepare("SELECT color, archived FROM tasks").is_err());
    assert_eq!(
        db.query_row("SELECT ended - started FROM intervals", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        600
    );
}

#[test]
fn properties_do_not_restart_the_timer_or_merge_matching_names() {
    let mut store = memory();
    assert_eq!(store.snapshot(at(0)).unwrap().next_task_id, 1);
    let add_action =
        serde_json::from_str(r#"{"type":"add","name":"API-1","color":359,"start":true}"#).unwrap();
    let initial = store.execute("a", add_action, at(0)).unwrap();
    assert_eq!(initial.tasks[0].color, 359);
    store.execute("b", add("API-2", false), at(1)).unwrap();
    for invalid in [
        update(1, " ", 1),
        update(1, "А", 360),
        update(1, "a\nb", 1),
        update(1, &"а".repeat(91), 1),
    ] {
        assert!(store.execute("update", invalid, at(60)).is_err());
    }
    let renamed = store
        .execute("update", update(1, " API-2 ", 0), at(120))
        .unwrap();
    assert_eq!(renamed.tasks[0].name, renamed.tasks[1].name);
    assert_eq!(renamed.tasks[0].color, 0);
    assert_eq!(renamed.entries, initial.entries);
    check(&renamed, &[120, 0]);
    let data = serde_json::to_value(renamed).unwrap();
    assert_eq!(data["nextTaskId"], 3);
    assert_eq!(data["tasks"][0]["entryCount"], 0);
    assert_eq!(data["tasks"][0]["totalSeconds"], 0);
}

#[test]
fn archive_requires_the_current_interval_and_rolls_back_a_failed_stop() {
    let mut store = memory();
    store.execute("start", add("А", true), at(0)).unwrap();
    for expected in [None, Some(99)] {
        assert!(store
            .execute("archive", archive(1, expected), at(60))
            .is_err());
    }
    store
        .db
        .execute_batch(
            "CREATE TRIGGER reject_archive BEFORE UPDATE OF archived ON tasks
                            BEGIN SELECT RAISE(ABORT, 'failure'); END",
        )
        .unwrap();
    assert!(store
        .execute("archive", archive(1, Some(1)), at(60))
        .is_err());
    assert_eq!(store.active_id().unwrap(), Some(1));
    assert_eq!(store.confirmed().unwrap(), Some(NINE));
    store
        .db
        .execute_batch("DROP TRIGGER reject_archive")
        .unwrap();
    let archived = store
        .execute("archive", archive(1, Some(1)), at(120))
        .unwrap();
    assert_eq!(store.active_id().unwrap(), None);
    assert_eq!(store.confirmed().unwrap(), None);
    assert!(archived.tasks[0].archived);
    assert_eq!(
        (
            archived.tasks[0].entry_count,
            archived.tasks[0].total_seconds
        ),
        (1, 120)
    );
    check(&archived, &[120]);
    assert!(store
        .execute("again", Action::Start { task_id: 1 }, at(121))
        .is_err());
    let restored = store
        .execute("restore", Action::RestoreTask { task_id: 1 }, at(122))
        .unwrap();
    assert!(!restored.tasks[0].archived);
    assert_eq!(store.active_id().unwrap(), None);
    check(&restored, &[120]);
    store
        .execute("again", Action::Start { task_id: 1 }, at(125))
        .unwrap();
    assert!(store
        .execute("stale", archive(1, Some(1)), at(130))
        .is_err());
    let replay = store
        .execute("archive", archive(1, Some(1)), at(140))
        .unwrap();
    assert!(!replay.tasks[0].archived);
    assert_eq!(store.active_id().unwrap(), Some(2));
    check(&replay, &[135]);
}

#[test]
fn removing_an_empty_task_never_reuses_its_id() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("empty.sqlite");
    let mut store = Store::open(&path).unwrap();
    store.execute("add", add("", false), at(0)).unwrap();
    let now = Local.timestamp_opt(NINE, 0).unwrap();
    assert!(store.task_removal_preview(1, now).is_err());
    store.execute("archive", archive(1, None), at(0)).unwrap();
    let empty = preview(&store, 1, at(0));
    assert_eq!((empty.count, empty.seconds, empty.days.len()), (0, 0, 0));
    let remove = delete(&empty, false);
    store
        .execute("restore", Action::RestoreTask { task_id: 1 }, at(10))
        .unwrap();
    assert!(store.execute("delete", remove.clone(), at(10)).is_err());
    store
        .execute("archive-again", archive(1, None), at(10))
        .unwrap();
    let cleared = store.execute("delete", remove.clone(), at(10)).unwrap();
    assert!(cleared.tasks.is_empty());
    assert_eq!(cleared.next_task_id, 2);
    drop(store);
    let mut store = Store::open(&path).unwrap();
    let new = store.execute("create", add("", false), at(20)).unwrap();
    assert_eq!(new.tasks[0].name, "Задача 2");
    assert_eq!(new.tasks[0].id, 2);
    assert_eq!(store.execute("delete", remove, at(20)).unwrap(), new);
}

#[test]
fn zero_second_entry_still_requires_consent_and_an_old_pause_cannot_stop_a_new_timer() {
    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    let archived = store.execute("b", archive(1, Some(1)), at(0)).unwrap();
    assert_eq!(archived.tasks[0].entry_count, 1);
    let zero = preview(&store, 1, at(1));
    assert_eq!((zero.count, zero.seconds, zero.days.len()), (1, 0, 0));
    assert!(store
        .execute("delete", delete(&zero, false), at(1))
        .is_err());
    store.execute("delete", delete(&zero, true), at(1)).unwrap();
    store.execute("restart", add("Б", true), at(2)).unwrap();
    assert!(store
        .execute("stale", Action::Pause { entry_id: 1 }, at(3))
        .is_err());
    assert_eq!(store.active_id().unwrap(), Some(2));
}

#[test]
fn preview_splits_midnight_and_removal_preserves_another_running_timer() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("split.sqlite");
    let mut store = Store::open(&path).unwrap();
    let time = |offset: i64| at(-9 * 3600 + offset);
    store.execute("b", add("Б", true), time(-360)).unwrap();
    store.execute("a", add("А", true), time(-60)).unwrap();
    store
        .execute("b-again", Action::Start { task_id: 1 }, time(120))
        .unwrap();
    let snapshot = store
        .execute("archive", archive(2, None), time(210))
        .unwrap();
    check(&snapshot, &[90, 120]);
    assert_eq!(snapshot.tasks[1].total_seconds, 180);
    let now = DateTime::parse_from_rfc3339("2026-12-13T00:03:30+03:00").unwrap();
    let fixed = store.task_removal_preview(2, now).unwrap();
    assert_eq!((fixed.count, fixed.seconds), (1, 180));
    assert_eq!(
        fixed.days,
        [
            RemovalDay {
                date: "2026-12-12".into(),
                before: 360,
                removed: 60
            },
            RemovalDay {
                date: "2026-12-13".into(),
                before: 210,
                removed: 120
            },
        ]
    );
    let mut local = preview(&store, 2, time(210));
    local.days[0].removed += 1;
    assert!(store
        .execute("delete", delete(&local, true), time(210))
        .is_err());
    local.days[0].removed -= 1;
    local.seconds += 1;
    assert!(store
        .execute("delete", delete(&local, true), time(210))
        .is_err());
    local.seconds -= 1;
    local.count += 1;
    assert!(store
        .execute("delete", delete(&local, true), time(210))
        .is_err());
    local.count -= 1;
    assert_eq!(snapshot, store.snapshot(time(210)).unwrap());
    let deleted = store
        .execute("delete", delete(&local, true), time(220))
        .unwrap();
    check(&deleted, &[100]);
    assert_eq!(store.active_id().unwrap(), Some(3));
    store.shutdown(time(225).now).unwrap();
    drop(store);
    let reopened = Store::open(&path).unwrap();
    check(&reopened.snapshot(time(230)).unwrap(), &[105]);
    check(&reopened.snapshot(time(-1)).unwrap(), &[300]);
}

#[test]
fn every_affected_date_is_listed_once_and_the_end_at_midnight_is_exclusive() {
    let mut store = memory();
    let time = |offset: i64| at(-9 * 3600 + offset);
    store.execute("a", add("А", true), time(-60)).unwrap();
    store
        .execute("pause", Action::Pause { entry_id: 1 }, time(60))
        .unwrap();
    store
        .execute("resume", Action::Start { task_id: 1 }, time(120))
        .unwrap();
    store
        .execute("archive", archive(1, Some(2)), time(2 * 86400))
        .unwrap();
    let now = DateTime::parse_from_rfc3339("2026-12-15T00:00:00+03:00").unwrap();
    let impacts = store.task_removal_preview(1, now).unwrap();
    assert_eq!(impacts.count, 2);
    assert_eq!(impacts.seconds, 2 * 86400);
    assert_eq!(
        impacts
            .days
            .iter()
            .map(|d| (d.before, d.removed))
            .collect::<Vec<_>>(),
        [(60, 60), (86340, 86340), (86400, 86400)]
    );
}

#[test]
fn deletion_rolls_back_on_error_and_only_clears_the_related_undo() {
    let mut store = memory();
    store.execute("a", add("А", true), at(0)).unwrap();
    store.execute("b", add("Б", true), at(60)).unwrap();
    store
        .execute("archive-a", archive(1, None), at(60))
        .unwrap();
    store
        .execute("archive-b", archive(2, Some(2)), at(120))
        .unwrap();
    let old = delete(&preview(&store, 1, at(120)), true);
    let edited = store.execute("edit", edit(60, 40), at(120)).unwrap();
    assert!(edited.undo_id.is_some());
    assert!(store.execute("stale", old, at(120)).is_err());
    assert_eq!(store.snapshot(at(120)).unwrap(), edited);
    let remove = delete(&preview(&store, 2, at(120)), true);
    let saved = store.execute("delete-b", remove, at(120)).unwrap();
    assert_eq!(edited.undo_id, saved.undo_id);
    assert_eq!(saved.tasks[0].total_seconds, 40);
    let remove = delete(&preview(&store, 1, at(120)), true);
    store.db.execute_batch("CREATE TRIGGER refuse BEFORE DELETE ON tasks BEGIN SELECT RAISE(ABORT, 'failure'); END").unwrap();
    assert!(store.execute("delete-a", remove.clone(), at(120)).is_err());
    assert_eq!(store.snapshot(at(120)).unwrap(), saved);
    store.db.execute_batch("DROP TRIGGER refuse").unwrap();
    let result = store.execute("delete-a", remove, at(120)).unwrap();
    assert!(result.undo_id.is_none());
    assert!(result.tasks.is_empty());
    assert!(result.entries.is_empty());
}
