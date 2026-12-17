//! The vault closes by itself after a while unused (phase 20, deliverable
//! 8): the wait, both clocks, the touch from the window and the meeting
//! that keeps it open.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{PW, RATE, RecordedMic, backend, tone};
use quark_notes_desktop::idle::IdleClock;
use quark_notes_desktop::meeting::MeetingStart;

const MIN: Duration = Duration::from_secs(60);

/// `at` moved on by `d` on both clocks.
fn after(at: IdleClock, d: Duration) -> IdleClock {
    IdleClock {
        steady: at.steady + d,
        wall_ms: at.wall_ms + i64::try_from(d.as_millis()).unwrap(),
    }
}

#[test]
fn a_vault_left_unused_closes_once_the_default_wait_passes() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    assert_eq!(b.idle_minutes().unwrap(), qn_core::IDLE_LOCK_DEFAULT_MIN);
    let t0 = IdleClock::now();
    b.idle_touch_at(t0);
    assert!(!b.idle_check(after(t0, 15 * MIN - Duration::from_secs(1))));
    assert_eq!(b.status(), "unlocked");
    assert!(b.idle_check(after(t0, 15 * MIN)));
    assert_eq!(b.status(), "locked");
    let err = b.idle_minutes().unwrap_err();
    assert_eq!(err.code, "vault_locked", "the keys are gone");
    assert!(
        !b.idle_check(after(t0, 60 * MIN)),
        "a closed vault is not closed twice"
    );
}

#[test]
fn something_done_in_the_window_starts_the_count_again() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let t0 = IdleClock::now();
    b.idle_touch_at(t0);
    b.idle_touch_at(after(t0, 10 * MIN));
    assert!(!b.idle_check(after(t0, 20 * MIN)));
    assert!(b.idle_check(after(t0, 25 * MIN)));
}

/// The first touch after the wait ran out (a computer that just woke,
/// before the watcher looked) is not use: it leaves the count as it was,
/// and the close comes all the same.
#[test]
fn a_touch_after_the_wait_ran_out_does_not_keep_the_vault_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let t0 = IdleClock::now();
    assert!(!b.idle_touch_at(t0));
    let woke = IdleClock {
        steady: t0.steady + Duration::from_secs(1),
        wall_ms: t0.wall_ms + 60 * 60_000,
    };
    assert!(b.idle_touch_at(woke), "the wait had run out");
    assert!(b.idle_touch_at(after(woke, Duration::from_secs(5))));
    assert!(b.idle_check(after(woke, Duration::from_secs(5))));
    assert_eq!(b.status(), "locked");
    assert!(
        !b.idle_touch_at(after(woke, MIN)),
        "closed: nothing to count"
    );
}

#[test]
fn a_computer_asleep_counts_by_the_wall_clock() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let t0 = IdleClock::now();
    b.idle_touch_at(t0);
    // The steady clock stopped during an hour of sleep; the wall clock did not.
    let woke = IdleClock {
        steady: t0.steady + Duration::from_secs(1),
        wall_ms: t0.wall_ms + 60 * 60_000,
    };
    assert!(b.idle_check(woke));
    assert_eq!(b.status(), "locked");
}

#[test]
fn a_wall_clock_set_back_does_not_keep_the_vault_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let t0 = IdleClock::now();
    b.idle_touch_at(t0);
    let back = |d: Duration| IdleClock {
        steady: t0.steady + d,
        wall_ms: t0.wall_ms - 2 * 60 * 60_000,
    };
    assert!(!b.idle_check(back(14 * MIN)));
    assert!(
        b.idle_check(back(15 * MIN)),
        "the steady clock still counts"
    );
}

#[test]
fn the_wait_is_kept_per_vault_and_never_means_never() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.set_idle_minutes(5).unwrap();
    let t0 = IdleClock::now();
    assert!(
        !b.idle_check(after(t0, 4 * MIN)),
        "choosing a wait starts the count"
    );
    assert!(b.idle_check(after(t0, 5 * MIN + Duration::from_secs(1))));

    b.unlock(PW).unwrap();
    assert_eq!(b.idle_minutes().unwrap(), 5, "read again on unlock");
    let t1 = IdleClock::now();
    assert!(
        !b.idle_check(after(t1, 4 * MIN)),
        "the count starts at the unlock"
    );
    b.set_idle_minutes(0).unwrap();
    assert!(!b.idle_check(after(t1, 24 * 60 * MIN)));
    assert_eq!(b.status(), "unlocked");

    let err = b
        .set_idle_minutes(qn_core::IDLE_LOCK_MAX_MIN + 1)
        .unwrap_err();
    assert_eq!(err.code, "invalid_input");
    assert_eq!(b.idle_minutes().unwrap(), 0, "the old wait stays");
}

#[test]
fn a_touch_while_closed_does_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.lock();
    let t0 = IdleClock::now();
    b.idle_touch_at(after(t0, 30 * MIN));
    b.unlock(PW).unwrap();
    assert!(
        b.idle_check(after(IdleClock::now(), 15 * MIN)),
        "the count runs from the unlock, not from a touch made while closed"
    );
}

#[test]
fn a_meeting_being_recorded_keeps_the_vault_open() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    b.set_microphone(Arc::new(RecordedMic(tone(2.0, RATE))));
    b.meeting_explained().unwrap();
    b.meeting_start(&MeetingStart::default()).unwrap();
    let t0 = IdleClock::now();
    b.idle_touch_at(t0);
    assert!(!b.idle_check(after(t0, 60 * MIN)));
    assert_eq!(b.status(), "unlocked");
    assert!(b.meeting_status().recording.is_some(), "still recording");

    b.meeting_stop().unwrap();
    // The count starts again from the last look made while recording.
    assert!(!b.idle_check(after(t0, 70 * MIN)));
    assert!(b.idle_check(after(t0, 75 * MIN)));
}
