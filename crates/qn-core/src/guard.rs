//! Slows down guessing at the vault's doors (password and recovery phrase).
//!
//! The first 5 wrong tries cost nothing; from then on each one makes the
//! next wait: 30 s, 1 min, 2 min, 4 min, up to 15 min. A right answer clears
//! the count. It is the `login_failed` limit of MedGap and Vaga Zero
//! (5 per 15 min per account), moved to the device.
//!
//! Honest scope: the count lives in a file next to the vault, so someone
//! who copies the vault elsewhere guesses without it. Against that, the
//! wall is Argon2id (64 MiB per try). This guard is for the person at the
//! keyboard of a computer left unattended, and for scripts driving the app.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use qn_crypto::CryptoError;

use crate::{CoreError, Result};

const GUARD_FILE: &str = "unlock-guard.json";
pub const FREE_ATTEMPTS: u32 = 5;
const FIRST_WAIT: Duration = Duration::from_secs(30);
const MAX_WAIT: Duration = Duration::from_secs(15 * 60);

#[derive(Default, Serialize, Deserialize)]
struct State {
    failures: u32,
    /// Unix time of the last wrong try, in milliseconds.
    last_ms: i64,
}

/// How long the next try must wait after `failures` wrong ones.
pub fn wait_after(failures: u32) -> Duration {
    if failures < FREE_ATTEMPTS {
        return Duration::ZERO;
    }
    let doublings = (failures - FREE_ATTEMPTS).min(16);
    FIRST_WAIT.saturating_mul(1 << doublings).min(MAX_WAIT)
}

/// One try at a time in this process: the check, the key derivation and
/// the record of a wrong answer run as one step, so two tries at once
/// cannot both read the same count and lose a failure. (A second copy of
/// the app on the same vault is outside this; Argon2id is the wall there.)
static TURN: Mutex<()> = Mutex::new(());

/// Holds the turn for one try. Take it before [`check`] and keep it until
/// [`failed`] or [`succeeded`] has run.
pub(crate) fn turn() -> MutexGuard<'static, ()> {
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Saves the count of wrong tries next to the vault.
fn write(dir: &Path, s: &State) {
    if let Ok(bytes) = serde_json::to_vec(s) {
        // Best effort: failing to write the count must not hide the
        // "wrong password" from the person.
        let _ = std::fs::write(dir.join(GUARD_FILE), bytes);
    }
}

/// Reads the count of wrong tries. A file that cannot be read (none yet,
/// or any other read error) counts as no wrong tries; a damaged one counts
/// the free tries as spent.
fn read(dir: &Path) -> State {
    match std::fs::read(dir.join(GUARD_FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(State {
            // Damaged: assume the free tries are spent rather than reset them.
            failures: FREE_ATTEMPTS,
            last_ms: 0,
        }),
        Err(_) => State::default(),
    }
}

/// Fails with [`CoreError::TooManyAttempts`] while a wait is running.
pub(crate) fn check(dir: &Path) -> Result<()> {
    check_at(dir, crate::now_ms())
}

/// [`check`] at a given time, so tests can move the clock.
fn check_at(dir: &Path, now_ms: i64) -> Result<()> {
    let mut s = read(dir);
    let wait = wait_after(s.failures);
    if wait.is_zero() {
        return Ok(());
    }
    // A clock set back would show a negative elapsed time. Move the last
    // try to now, once and on disk, so the wait counts down from here
    // instead of starting over at every check.
    if now_ms < s.last_ms {
        s.last_ms = now_ms;
        write(dir, &s);
    }
    let elapsed = Duration::from_millis(now_ms.saturating_sub(s.last_ms).max(0) as u64);
    let left = wait.saturating_sub(elapsed);
    if left.is_zero() {
        Ok(())
    } else {
        Err(CoreError::TooManyAttempts {
            seconds: left.as_secs().max(1),
        })
    }
}

/// Records a wrong try.
pub(crate) fn failed(dir: &Path) {
    failed_at(dir, crate::now_ms());
}

/// [`failed`] at a given time, so tests can move the clock.
fn failed_at(dir: &Path, now_ms: i64) {
    let mut s = read(dir);
    s.failures = s.failures.saturating_add(1);
    s.last_ms = now_ms;
    write(dir, &s);
}

/// Clears the count after a right answer.
pub(crate) fn succeeded(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(GUARD_FILE));
}

/// Counts one guess at the door that may be wrong: a key that does not
/// open ([`CryptoError::Decrypt`]) counts toward the wait and becomes
/// `wrong`; any other error passes through without counting. A right guess
/// does not clear the count, for callers that need a second guess right
/// before it does (see [`guess`] for the usual case).
pub(crate) fn counted<T>(
    dir: &Path,
    made: std::result::Result<T, CryptoError>,
    wrong: CoreError,
) -> Result<T> {
    match made {
        Ok(v) => Ok(v),
        Err(CryptoError::Decrypt) => {
            failed(dir);
            Err(wrong)
        }
        Err(other) => Err(other.into()),
    }
}

/// [`counted`], and a right guess clears the count.
pub(crate) fn guess<T>(
    dir: &Path,
    made: std::result::Result<T, CryptoError>,
    wrong: CoreError,
) -> Result<T> {
    let v = counted(dir, made, wrong)?;
    succeeded(dir);
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_grow_after_the_free_tries_and_stop_at_fifteen_minutes() {
        assert_eq!(wait_after(4), Duration::ZERO);
        assert_eq!(wait_after(5), Duration::from_secs(30));
        assert_eq!(wait_after(6), Duration::from_secs(60));
        assert_eq!(wait_after(8), Duration::from_secs(240));
        assert_eq!(wait_after(10), MAX_WAIT);
        assert_eq!(wait_after(u32::MAX), MAX_WAIT);
    }

    #[test]
    fn the_count_survives_a_restart_and_clears_on_success() {
        let dir = tempfile::tempdir().unwrap();
        let t = 1_000_000;
        for _ in 0..FREE_ATTEMPTS {
            check_at(dir.path(), t).unwrap();
            failed_at(dir.path(), t);
        }
        match check_at(dir.path(), t + 1_000) {
            Err(CoreError::TooManyAttempts { seconds }) => assert_eq!(seconds, 29),
            other => panic!("expected a wait, got {other:?}"),
        }
        check_at(dir.path(), t + 30_000).unwrap();
        succeeded(dir.path());
        failed_at(dir.path(), t + 31_000);
        check_at(dir.path(), t + 31_000).unwrap();
    }

    #[test]
    fn a_damaged_file_does_not_reset_the_free_tries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(GUARD_FILE), b"garbage").unwrap();
        check_at(dir.path(), 1_000_000).unwrap();
        failed_at(dir.path(), 1_000_000);
        assert!(matches!(
            check_at(dir.path(), 1_000_010),
            Err(CoreError::TooManyAttempts { .. })
        ));
    }

    #[test]
    fn a_clock_set_back_never_waits_longer_than_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        for _ in 0..FREE_ATTEMPTS {
            failed_at(dir.path(), 10_000_000);
        }
        match check_at(dir.path(), 0) {
            Err(CoreError::TooManyAttempts { seconds }) => assert_eq!(seconds, 30),
            other => panic!("expected a wait, got {other:?}"),
        }
        // The wait counts down from the moment the clock went back; it
        // does not start over at each check.
        match check_at(dir.path(), 20_000) {
            Err(CoreError::TooManyAttempts { seconds }) => assert_eq!(seconds, 10),
            other => panic!("expected a wait, got {other:?}"),
        }
        check_at(dir.path(), 30_000).unwrap();
    }

    #[test]
    fn concurrent_wrong_tries_are_all_counted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let _turn = turn();
                    let _ = check_at(&path, 1_000);
                    std::thread::sleep(Duration::from_millis(5));
                    failed_at(&path, 1_000);
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(read(&path).failures, 8);
    }
}
