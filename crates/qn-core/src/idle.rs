//! How long the vault may sit unused on this device before it closes by
//! itself (phase 20, deliverable 8: automatic logoff, HIPAA 164.312(a)(2)(iii)).
//!
//! Kept in the vault's local settings and never synced: each device has its
//! own risk (a desk shared at the clinic, a laptop at home), so each one
//! chooses. The desktop app does the counting; this only keeps the choice.

use crate::{CoreError, Result, Workspace};

/// The local setting that holds the minutes, as decimal text.
const KEY: &str = "idle_lock_minutes";

/// The wait when nothing was chosen yet: a quarter of an hour, short enough
/// for a computer left on a desk and long enough for a meeting read aloud.
pub const IDLE_LOCK_DEFAULT_MIN: u32 = 15;

/// The longest wait that can be chosen: a working day of eight hours.
pub const IDLE_LOCK_MAX_MIN: u32 = 480;

impl Workspace {
    /// Minutes without use before this device closes the vault; 0 means
    /// never. A missing or unreadable setting is the default, so a damaged
    /// value never turns the lock off.
    pub fn idle_lock_minutes(&self) -> Result<u32> {
        Ok(self
            .store
            .meta(KEY)?
            .and_then(|bytes| std::str::from_utf8(&bytes).ok()?.parse::<u32>().ok())
            .filter(|m| *m <= IDLE_LOCK_MAX_MIN)
            .unwrap_or(IDLE_LOCK_DEFAULT_MIN))
    }

    /// Keeps `minutes` (0 for never, at most [`IDLE_LOCK_MAX_MIN`]) as this
    /// device's wait before the vault closes by itself.
    pub fn set_idle_lock_minutes(&self, minutes: u32) -> Result<()> {
        if minutes > IDLE_LOCK_MAX_MIN {
            return Err(CoreError::Invalid(format!(
                "idle lock longer than {IDLE_LOCK_MAX_MIN} minutes"
            )));
        }
        Ok(self.store.set_meta(KEY, minutes.to_string().as_bytes())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KdfParams;

    /// A fresh vault in a temporary folder, with fast key settings.
    fn vault() -> (tempfile::TempDir, Workspace) {
        let dir = tempfile::tempdir().unwrap();
        let (ws, _) = Workspace::create(
            dir.path(),
            "senha-de-teste-longa",
            KdfParams::insecure_fast(),
        )
        .unwrap();
        (dir, ws)
    }

    #[test]
    fn a_new_vault_closes_after_the_default_and_keeps_a_choice() {
        let (_dir, ws) = vault();
        assert_eq!(ws.idle_lock_minutes().unwrap(), IDLE_LOCK_DEFAULT_MIN);
        ws.set_idle_lock_minutes(5).unwrap();
        assert_eq!(ws.idle_lock_minutes().unwrap(), 5);
        ws.set_idle_lock_minutes(0).unwrap();
        assert_eq!(ws.idle_lock_minutes().unwrap(), 0);
        ws.set_idle_lock_minutes(IDLE_LOCK_MAX_MIN).unwrap();
        assert_eq!(ws.idle_lock_minutes().unwrap(), IDLE_LOCK_MAX_MIN);
    }

    #[test]
    fn a_wait_too_long_is_refused_and_the_old_one_stays() {
        let (_dir, ws) = vault();
        ws.set_idle_lock_minutes(30).unwrap();
        assert!(matches!(
            ws.set_idle_lock_minutes(IDLE_LOCK_MAX_MIN + 1),
            Err(CoreError::Invalid(_))
        ));
        assert_eq!(ws.idle_lock_minutes().unwrap(), 30);
    }

    #[test]
    fn a_damaged_setting_is_the_default_never_off() {
        let (_dir, ws) = vault();
        for junk in [&b"abc"[..], b"-1", b"99999", b"\xff\xfe", b""] {
            ws.store.set_meta(KEY, junk).unwrap();
            assert_eq!(
                ws.idle_lock_minutes().unwrap(),
                IDLE_LOCK_DEFAULT_MIN,
                "{junk:?}"
            );
        }
    }
}
