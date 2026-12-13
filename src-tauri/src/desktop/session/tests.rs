// SPDX-License-Identifier: MPL-2.0

use super::*;
use std::sync::Mutex;
use tempfile::{tempdir, TempDir};

fn at(now: i64) -> Day {
    Day {
        start: 0,
        end: 86400,
        now,
    }
}

fn confirmed(session: &Session) -> Option<i64> {
    session.store.as_ref().unwrap().confirmed().unwrap()
}

fn running() -> (TempDir, Session, Instant) {
    let dir = tempdir().unwrap();
    let mut session = Session::open(dir.path()).unwrap();
    let tick = Instant::now();
    session.observe(Signal::Check, 100, Some(0)).unwrap();
    session
        .execute(
            "start",
            Action::Add {
                color: 280,
                name: "Почта".into(),
                start: true,
            },
            at(100),
            tick,
        )
        .unwrap();
    (dir, session, tick)
}

#[test]
fn checkpoint_schedule_respects_activity_and_does_not_depend_on_the_window() {
    let (_dir, mut session, tick) = running();
    let after = |secs| tick + Duration::from_secs(secs);
    session
        .execute(
            "add",
            Action::Add {
                color: 280,
                name: "Созвон".into(),
                start: false,
            },
            at(110),
            after(10),
        )
        .unwrap();
    assert_eq!(session.save_due(after(29), 129, None), WorkerEvent::None);
    assert_eq!(confirmed(&session), Some(100));
    assert_eq!(session.save_due(after(30), 130, None), WorkerEvent::None);
    assert_eq!(confirmed(&session), Some(130));
    session
        .execute("switch", Action::Start { task_id: 2 }, at(155), after(55))
        .unwrap();
    assert_eq!(session.save_due(after(60), 160, None), WorkerEvent::None);
    assert_eq!(confirmed(&session), Some(155));
    assert_eq!(session.save_due(after(85), 185, None), WorkerEvent::None);
    assert_eq!(confirmed(&session), Some(185));
    session
        .execute("pause", Action::Pause { entry_id: 2 }, at(191), after(91))
        .unwrap();
    assert!(session.checkpoint.is_none());
    assert_eq!(session.save_due(after(3600), 3700, None), WorkerEvent::None);
    assert_eq!(confirmed(&session), None);
}

#[test]
fn suspended_interval_is_frozen_until_resume_and_duplicate_wake_is_harmless() {
    let (_dir, mut session, tick) = running();
    session.observe(Signal::Suspend, 400, Some(0)).unwrap();
    session.observe(Signal::Suspend, 403, Some(0)).unwrap();
    assert_eq!(
        session.save_due(tick + CHECKPOINT, 500, None),
        WorkerEvent::None
    );
    assert_eq!(confirmed(&session), Some(400));
    assert!(session
        .observe(Signal::Resume, 2200, Some(18_000_000_000))
        .unwrap());
    assert!(session.checkpoint.is_none());
    let state = session.snapshot(at(2206)).unwrap();
    let recovery = state.recovery.unwrap();
    assert_eq!((recovery.confirmed, recovery.returned), (400, 2200));
    assert_eq!(state.tasks[0].seconds, 300);
    session
        .execute(
            "answer",
            Action::ResolveRecovery {
                entry_id: recovery.entry_id,
                end: 2200,
            },
            at(2210),
            tick,
        )
        .unwrap();
    session
        .execute("restart", Action::Start { task_id: 1 }, at(2220), tick)
        .unwrap();
    assert!(!session
        .observe(Signal::Resume, 2230, Some(18_000_000_000))
        .unwrap());
    let state = session.snapshot(at(2230)).unwrap();
    assert!(state.recovery.is_none());
    assert_eq!(state.tasks[0].seconds, 2110);
    assert!(session.checkpoint.is_some());
}

#[test]
fn time_change_and_late_tick_cannot_trigger_recovery_but_sleep_bias_can() {
    let (dir, mut session, tick) = running();
    for now in [1900, 1880, 2200] {
        assert!(!session.observe(Signal::Check, now, Some(100_000)).unwrap());
    }
    assert_eq!(
        session.save_due(tick + CHECKPOINT, 2200, None),
        WorkerEvent::None
    );
    assert!(session
        .observe(Signal::Check, 4000, Some(18_000_100_000))
        .unwrap());
    assert_eq!(
        session.save_due(tick + CHECKPOINT * 2, 4000, None),
        WorkerEvent::None
    );
    session.finish(4010).unwrap();
    drop(session);
    let reopened = Session::open(dir.path()).unwrap();
    let state = reopened.snapshot(at(4500)).unwrap();
    let recovery = state.recovery.unwrap();
    assert_eq!((recovery.confirmed, recovery.returned), (2200, 4000));
    assert_eq!(state.tasks[0].seconds, 2100);
}

#[test]
fn cannot_start_during_sleep_even_on_an_empty_profile() {
    let dir = tempdir().unwrap();
    let mut session = Session::open(dir.path()).unwrap();
    session.observe(Signal::Suspend, 100, Some(0)).unwrap();
    let start = Action::Add {
        color: 280,
        name: "Почта".into(),
        start: true,
    };
    assert!(session
        .execute("request", start.clone(), at(150), Instant::now())
        .is_err());
    session.observe(Signal::Resume, 200, Some(0)).unwrap();
    let state = session
        .execute("request", start, at(201), Instant::now())
        .unwrap();
    assert!(state.recovery.is_none());
    assert_eq!(state.entries[0].start, 201);
}

#[test]
fn invalid_return_time_can_be_retried_after_correcting_the_clock() {
    let (_dir, mut session, _tick) = running();
    session.observe(Signal::Suspend, 400, Some(0)).unwrap();
    assert!(session.observe(Signal::Resume, 250, Some(0)).is_err());
    assert!(session.observe(Signal::Check, 300, Some(0)).is_err());
    assert!(session.observe(Signal::Check, 900, Some(0)).unwrap());
    let recovery = session.snapshot(at(950)).unwrap().recovery.unwrap();
    assert_eq!((recovery.confirmed, recovery.returned), (400, 900));
}

#[test]
fn failed_resume_keeps_the_first_return_boundary_for_retries() {
    let (dir, mut session, _tick) = running();
    let fault = rusqlite::Connection::open(dir.path().join("history.sqlite")).unwrap();
    session.observe(Signal::Suspend, 400, Some(0)).unwrap();
    fault
        .execute_batch(
            "CREATE TRIGGER fail_return BEFORE UPDATE ON timer_state
         BEGIN SELECT RAISE(ABORT, 'fail'); END;",
        )
        .unwrap();
    assert!(session.observe(Signal::Resume, 2200, Some(0)).is_err());
    assert!(session.observe(Signal::Check, 2300, Some(0)).is_err());
    fault.execute_batch("DROP TRIGGER fail_return").unwrap();
    assert!(session.observe(Signal::Check, 2500, Some(0)).unwrap());
    let recovery = session.snapshot(at(2500)).unwrap().recovery.unwrap();
    assert_eq!((recovery.confirmed, recovery.returned), (400, 2200));
}

#[cfg(windows)]
#[test]
fn windows_provides_interrupt_counters() {
    assert!((0..4).any(|_| power::sleep_ticks().is_some()));
}

#[test]
fn closing_races_resume_and_a_due_checkpoint_without_extending_the_entry() {
    use std::sync::Barrier;
    let (dir, mut session, tick) = running();
    session.observe(Signal::Suspend, 400, Some(0)).unwrap();
    let shared = Mutex::new(session);
    let start = Barrier::new(3);
    std::thread::scope(|scope| {
        for operation in ["resume", "checkpoint", "close"] {
            let shared = &shared;
            let start = &start;
            scope.spawn(move || {
                start.wait();
                let mut session = shared.lock().unwrap();
                let signal = if operation == "resume" {
                    Signal::Resume
                } else {
                    Signal::Check
                };
                let result = session.observe(signal, 2200, Some(18_000_000_000));
                if session.store.is_none() {
                    assert!(result.is_err());
                    return;
                }
                result.unwrap();
                match operation {
                    "close" => session.finish(2200).unwrap(),
                    "checkpoint" => assert_eq!(
                        session.save_due(tick + CHECKPOINT, 2200, None),
                        WorkerEvent::None
                    ),
                    _ => {}
                }
            });
        }
    });
    drop(shared);
    let reopened = Session::open(dir.path()).unwrap();
    let state = reopened.snapshot(at(2400)).unwrap();
    let recovery = state.recovery.unwrap();
    assert_eq!((recovery.confirmed, recovery.returned), (400, 2200));
    assert_eq!(state.tasks[0].seconds, 300);
    assert_eq!(state.entries.len(), 1);
}

#[test]
fn only_one_session_per_directory() {
    let dir = tempfile::tempdir().unwrap();
    let first = Session::open(dir.path()).unwrap();
    assert!(Session::open(dir.path()).is_err());
    drop(first);
    assert!(Session::open(dir.path()).is_ok());
}

#[test]
fn finish_releases_sqlite_before_exit_but_keeps_the_profile_locked() {
    for paused in [false, true] {
        let (dir, mut session, tick) = running();
        if paused {
            session
                .execute("pause", Action::Pause { entry_id: 1 }, at(102), tick)
                .unwrap();
        }
        session.finish(103).unwrap();
        session.finish(115).unwrap();
        assert!(session.snapshot(at(115)).is_err());
        assert!(Session::open(dir.path()).is_err());

        // With no other readers, SQLite can checkpoint the WAL on its last close.
        let copy = dir.path().join("checkpoint.sqlite");
        fs::copy(dir.path().join("history.sqlite"), &copy).unwrap();
        let snapshot = Store::open(&copy).unwrap().snapshot(at(115)).unwrap();
        assert_eq!(snapshot.tasks.len(), 1);
        assert_eq!(snapshot.tasks[0].seconds, if paused { 2 } else { 3 });
        assert_eq!(snapshot.entries.len(), 1);
        assert_eq!(
            snapshot.entries[0].end,
            Some(if paused { 102 } else { 103 })
        );

        drop(session);
        let reopened = Session::open(dir.path()).unwrap();
        assert_eq!(reopened.snapshot(at(115)).unwrap(), snapshot);
    }
}

#[test]
fn finishing_with_another_reader_keeps_the_committed_stop() {
    let (dir, mut session, _) = running();
    let reader = rusqlite::Connection::open(dir.path().join("history.sqlite")).unwrap();
    reader.execute_batch("BEGIN").unwrap();
    let end = || {
        reader
            .query_row("SELECT ended FROM intervals", [], |row| {
                row.get::<_, Option<i64>>(0)
            })
            .unwrap()
    };
    assert_eq!(end(), None);
    session.finish(103).unwrap();
    assert_eq!(end(), None);
    reader.execute_batch("COMMIT").unwrap();
    assert_eq!(end(), Some(103));
    drop(reader);
    drop(session);
    let reopened = Session::open(dir.path()).unwrap();
    assert_eq!(reopened.snapshot(at(115)).unwrap().tasks[0].seconds, 3);
}

#[test]
fn retrying_close_after_a_checkpoint_uses_the_new_exit_time() {
    let (dir, mut session, tick) = running();
    let fault = rusqlite::Connection::open(dir.path().join("history.sqlite")).unwrap();
    fault
        .execute_batch(
            "CREATE TRIGGER fail_exit BEFORE UPDATE ON intervals
        BEGIN SELECT RAISE(ABORT, 'fail'); END;",
        )
        .unwrap();
    assert!(session.finish(105).is_err());
    assert!(session.store.is_some());
    fault.execute_batch("DROP TRIGGER fail_exit").unwrap();
    assert_eq!(
        session.save_due(tick + CHECKPOINT, 130, None),
        WorkerEvent::None
    );
    assert_eq!(confirmed(&session), Some(130));
    session.finish(145).unwrap();
    assert!(session.store.is_none());
    assert!(session.checkpoint.is_none());
    drop(session);
    let reopened = Session::open(dir.path()).unwrap();
    let state = reopened.snapshot(at(240)).unwrap();
    assert!(state.recovery.is_none());
    assert_eq!(state.entries[0].end, Some(145));
    assert_eq!(state.tasks[0].seconds, 45);
}

#[test]
fn checkpoint_failure_reports_the_active_entry_until_the_next_success() {
    let (dir, mut session, tick) = running();
    let fault = rusqlite::Connection::open(dir.path().join("history.sqlite")).unwrap();
    fault
        .execute_batch(
            "CREATE TRIGGER fail_checkpoint BEFORE UPDATE ON timer_state
        BEGIN SELECT RAISE(ABORT, 'fail'); END;",
        )
        .unwrap();
    assert_eq!(
        session.save_due(tick + CHECKPOINT, 130, Some(0)),
        WorkerEvent::CheckpointError(Some(1))
    );
    assert_eq!(confirmed(&session), Some(100));
    assert_eq!(session.snapshot(at(135)).unwrap().tasks[0].seconds, 35);
    assert_eq!(
        session.save_due(tick + CHECKPOINT * 2, 160, Some(0)),
        WorkerEvent::None
    );
    fault.execute_batch("DROP TRIGGER fail_checkpoint").unwrap();
    assert_eq!(
        session.save_due(tick + CHECKPOINT * 3, 190, Some(0)),
        WorkerEvent::CheckpointError(None)
    );
    assert_eq!(confirmed(&session), Some(190));
    assert_eq!(
        session.save_due(tick + CHECKPOINT * 4, 220, Some(0)),
        WorkerEvent::None
    );
}
