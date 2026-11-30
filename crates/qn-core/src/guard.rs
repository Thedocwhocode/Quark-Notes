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
use std::time::Duration;

use serde::{Deserialize, Serialize};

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

fn check_at(dir: &Path, now_ms: i64) -> Result<()> {
    let s = read(dir);
    let wait = wait_after(s.failures);
    if wait.is_zero() {
        return Ok(());
    }
    let elapsed = Duration::from_millis(now_ms.saturating_sub(s.last_ms).max(0) as u64);
    // A clock set back would show a negative elapsed time: the wait then
    // counts from now, never longer than its own length.
    let left = if now_ms < s.last_ms {
        wait
    } else {
        wait.saturating_sub(elapsed)
    };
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

fn failed_at(dir: &Path, now_ms: i64) {
    let mut s = read(dir);
    s.failures = s.failures.saturating_add(1);
    s.last_ms = now_ms;
    if let Ok(bytes) = serde_json::to_vec(&s) {
        // Best effort: failing to write the count must not hide the
        // "wrong password" from the person.
        let _ = std::fs::write(dir.join(GUARD_FILE), bytes);
    }
}

/// Clears the count after a right answer.
pub(crate) fn succeeded(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(GUARD_FILE));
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
    }
}
