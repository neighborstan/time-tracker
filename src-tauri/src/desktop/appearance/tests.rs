// SPDX-License-Identifier: MPL-2.0

use super::*;
use tempfile::tempdir;

fn open(root: &Path) -> Appearance {
    Appearance::load(root.into(), true, Some)
}

fn restored(root: &Path) -> Preferences {
    let mut actual = None;
    let prefs = Appearance::load(root.into(), true, |pinned| {
        actual = Some(pinned);
        actual
    });
    prefs.current(actual).unwrap()
}

#[test]
fn profiles_keep_independent_preferences_across_restarts() {
    let a = tempdir().unwrap();
    let b = tempdir().unwrap();
    let first = open(a.path());
    assert!(first.set_pinned(true, Some).unwrap());
    assert!(first.set_opacity(75, 1).unwrap());

    let saved = restored(a.path());
    assert_eq!(
        serde_json::to_value(saved).unwrap(),
        serde_json::json!({
            "pinned": true, "opacity": 75, "opacityRevision": 0, "supported": true, "pinError": false
        })
    );
    let second = restored(b.path());
    assert!(!second.pinned);
    assert_eq!(second.opacity, 100);
    assert!(!second.pin_error);
}

#[test]
fn damaged_values_fall_back_individually() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(PIN), "true").unwrap();
    for invalid in [
        "",
        "95.0",
        "55",
        "101",
        "99",
        "256",
        "0",
        "75              1",
    ] {
        fs::write(root.join(OPACITY), invalid).unwrap();
        let state = restored(root);
        assert_eq!(state.opacity, 100);
        assert!(state.pinned);
        assert!(!state.pin_error);
    }
    fs::write(root.join(PIN), [0xff]).unwrap();
    fs::write(root.join(OPACITY), "85").unwrap();
    let prefs = Appearance::load(root.into(), true, |value| {
        assert!(!value);
        Some(value)
    });
    let state = prefs.current(Some(false)).unwrap();
    assert!(!state.pinned);
    assert_eq!(state.opacity, 85);
}

#[test]
fn only_valid_steps_replace_the_saved_value() {
    let dir = tempdir().unwrap();
    let prefs = open(dir.path());
    for value in (60..=100).step_by(5) {
        assert!(prefs.set_opacity(value, u32::from(value)).unwrap());
        assert_eq!(restored(dir.path()).opacity, value);
    }
    assert!(prefs.set_opacity(65, 101).unwrap());
    for invalid in [0, 55, 59, 61, 99, 101, 105, 255] {
        assert!(prefs.set_opacity(invalid, 102).is_err());
    }
    assert_eq!(prefs.current(Some(false)).unwrap().opacity, 65);
    assert_eq!(restored(dir.path()).opacity, 65);
}

#[test]
fn late_or_duplicate_updates_do_not_replace_the_last_slider_position() {
    let dir = tempdir().unwrap();
    let prefs = open(dir.path());
    assert!(prefs.set_opacity(60, 1).unwrap());
    assert!(prefs.set_opacity(85, 3).unwrap());
    assert!(!prefs.set_opacity(70, 2).unwrap());
    assert!(!prefs.set_opacity(75, 3).unwrap());
    let state = prefs.current(Some(false)).unwrap();
    assert_eq!(state.opacity, 85);
    assert_eq!(state.opacity_revision, 3);
    assert_eq!(restored(dir.path()).opacity, 85);
}

#[test]
fn rejected_pin_keeps_the_actual_state_and_can_be_retried() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join(PIN), "true").unwrap();
    let prefs = Appearance::load(root.into(), true, |_| Some(false));
    let state = prefs.current(Some(false)).unwrap();
    assert!(!state.pinned);
    assert!(state.pin_error);
    assert!(prefs.set_pinned(true, |_| Some(false)).is_err());
    assert!(prefs.set_pinned(true, Some).unwrap());
    assert!(!prefs.current(Some(true)).unwrap().pin_error);
    assert!(prefs.set_pinned(false, |_| None).is_err());
    assert!(prefs.current(None).unwrap().pinned);
    assert_eq!(read::<bool>(&root.join(PIN)), Some(true));
    assert!(prefs.set_pinned(false, Some).unwrap());
    assert_eq!(read::<bool>(&root.join(PIN)), Some(false));
}

#[test]
fn write_failures_leave_the_session_usable_and_the_old_file_intact() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let prefs = open(root);
    assert!(prefs.set_opacity(80, 1).unwrap());
    let temporary = root.join(OPACITY).with_extension("tmp");
    fs::create_dir(&temporary).unwrap();
    assert!(!prefs.set_opacity(60, 2).unwrap());
    assert_eq!(prefs.current(Some(false)).unwrap().opacity, 60);
    assert_eq!(restored(root).opacity, 80);
    fs::create_dir(root.join(PIN)).unwrap();
    assert!(!prefs.set_pinned(true, Some).unwrap());
    assert!(prefs.current(Some(true)).unwrap().pinned);
    assert!(!root.join(PIN).with_extension("tmp").exists());
    fs::remove_dir(temporary).unwrap();
    assert!(prefs.set_opacity(60, 3).unwrap());
    assert_eq!(restored(root).opacity, 60);
}

#[test]
fn unsupported_platform_does_not_apply_or_store_settings() {
    let dir = tempdir().unwrap();
    let prefs = Appearance::load(dir.path().into(), false, |_| unreachable!());
    let state = prefs.current(None).unwrap();
    assert!(!state.supported);
    assert!(!state.pin_error);
    assert!(prefs.set_pinned(true, |_| unreachable!()).is_err());
    assert!(prefs.set_opacity(60, 1).is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
