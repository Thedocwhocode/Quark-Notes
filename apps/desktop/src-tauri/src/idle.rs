//! Closing the vault after a while unused (phase 20, deliverable 8:
//! automatic logoff, HIPAA 164.312(a)(2)(iii), ISO 27001 A.8.1).
//!
//! The window tells the backend each time the person does something in it
//! (at most every few seconds); a watcher thread looks every
//! [`IDLE_LOOK_EVERY`] and closes the vault once the wait chosen for this
//! device has passed with nothing done. The count lives here, in the
//! process that holds the keys, so a window that stops reporting (frozen,
//! hidden, or changed by someone) can only make the vault close sooner.
//!
//! Time is read on two clocks and the longer stretch wins: the steady
//! clock cannot be set back by hand, and the wall clock keeps running
//! while the computer sleeps (the steady clock stops then on Linux and
//! macOS), so a laptop shut for an hour closes its vault when it wakes.
//!
//! While a meeting or a dictation is recording, the vault does not close:
//! closing would cut the recording, and someone talking into the app is
//! using it. The count starts again from the moment the recording ends.

use std::sync::atomic::Ordering;
use std::sync::{Arc, TryLockError};
use std::time::{Duration, Instant};

use crate::backend::{Backend, CmdResult};

/// How often the watcher looks at the count. The vault (and the notes
/// marked sensitive, see `sensitive.rs`) closes at most this long after
/// its time ran out.
pub const IDLE_LOOK_EVERY: Duration = Duration::from_secs(10);

/// Told when the vault was closed for being unused, so the window shows the
/// unlock screen.
pub type IdleNotifier = Arc<dyn Fn() + Send + Sync>;

/// A moment on both clocks: the steady one and the wall one (milliseconds
/// since 1970).
#[derive(Clone, Copy, Debug)]
pub struct IdleClock {
    pub steady: Instant,
    pub wall_ms: i64,
}

impl IdleClock {
    /// This moment.
    pub fn now() -> Self {
        Self {
            steady: Instant::now(),
            wall_ms: qn_core::now_ms(),
        }
    }

    /// How long has passed since `then`: the longer of the two clocks'
    /// stretches. A wall clock set back gives nothing, so the steady clock
    /// counts alone then.
    pub(crate) fn since(self, then: Self) -> Duration {
        let steady = self.steady.saturating_duration_since(then.steady);
        let wall = u64::try_from(self.wall_ms.saturating_sub(then.wall_ms))
            .map(Duration::from_millis)
            .unwrap_or(Duration::ZERO);
        steady.max(wall)
    }
}

/// The count of the time unused, in the backend.
#[derive(Default)]
pub(crate) struct IdleState {
    /// The last time the person did something, or the vault opened; none
    /// while the vault is closed.
    last: Option<IdleClock>,
    /// This device's wait in minutes, read from the vault when it opens and
    /// kept when changed; 0 never closes it.
    minutes: u32,
    /// Told after the vault was closed for being unused.
    notifier: Option<IdleNotifier>,
    /// The watcher thread is running.
    watching: bool,
}

impl IdleState {
    /// Whether this device's wait has run out between `last` and `at`; a
    /// wait of 0 never runs out.
    fn ran_out(&self, last: IdleClock, at: IdleClock) -> bool {
        self.minutes != 0 && at.since(last) >= Duration::from_secs(u64::from(self.minutes) * 60)
    }
}

impl Backend {
    /// The count, behind its lock. A panic elsewhere never poisons it for good.
    fn idle_state(&self) -> std::sync::MutexGuard<'_, IdleState> {
        self.idle
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sets who is told when the vault closed for being unused.
    pub fn set_idle_notifier(&self, notify: impl Fn() + Send + Sync + 'static) {
        self.idle_state().notifier = Some(Arc::new(notify));
    }

    /// The person did something in the window: the count starts again.
    /// When the wait had already run out (the computer just woke from a
    /// long sleep and the watcher has not looked yet), the touch does not
    /// keep the vault open: it closes it now and tells the window, as the
    /// watcher would. Does nothing while the vault is closed.
    pub fn idle_touch(&self) {
        let at = IdleClock::now();
        // The notes marked sensitive stay open while the app is in use
        // (see `sensitive.rs`).
        self.sensitive_touch_at(at);
        if self.idle_touch_at(at) && self.idle_check(at) {
            self.idle_tell();
        }
    }

    /// The count part of [`Backend::idle_touch`] at the moment `at`: starts
    /// it again and returns false, or returns true and leaves it as it was
    /// when the wait had already run out, so that only closing ends it.
    pub fn idle_touch_at(&self, at: IdleClock) -> bool {
        let mut st = self.idle_state();
        let Some(last) = st.last else {
            return false;
        };
        if st.ran_out(last, at) {
            return true;
        }
        st.last = Some(at);
        false
    }

    /// Starts the count again at `at` whatever it reads: the app is in use
    /// (a recording, a wait just chosen). Does nothing while closed.
    fn idle_restart_at(&self, at: IdleClock) {
        let mut st = self.idle_state();
        if st.last.is_some() {
            st.last = Some(at);
        }
    }

    /// Tells the window that the vault closed for being unused.
    fn idle_tell(&self) {
        let notify = self.idle_state().notifier.clone();
        if let Some(notify) = notify {
            notify();
        }
    }

    /// Starts the count for the vault just opened, with its wait. A wait
    /// that cannot be read is the default one, never "never".
    pub(crate) fn idle_opened(&self, ws: &qn_core::Workspace) {
        let minutes = ws
            .idle_lock_minutes()
            .unwrap_or(qn_core::IDLE_LOCK_DEFAULT_MIN);
        let mut st = self.idle_state();
        st.minutes = minutes;
        st.last = Some(IdleClock::now());
    }

    /// Stops the count: the vault was closed.
    pub(crate) fn idle_closed(&self) {
        self.idle_state().last = None;
    }

    /// This device's wait in minutes before the vault closes by itself; 0
    /// is never.
    pub fn idle_minutes(&self) -> CmdResult<u32> {
        self.with(|ws| ws.idle_lock_minutes())
    }

    /// Keeps `minutes` (0 for never) as this device's wait, and starts the
    /// count again, so a shorter wait never closes the vault in the very
    /// moment it is chosen.
    ///
    /// The wait in force is changed inside the vault's lock, right after it
    /// is kept: two choices made at once leave the same wait kept and in
    /// force (the vault's lock, then the count's, as everywhere), and a
    /// choice that could not be kept changes nothing.
    pub fn set_idle_minutes(&self, minutes: u32) -> CmdResult<()> {
        self.with(|ws| {
            ws.set_idle_lock_minutes(minutes)?;
            self.idle_state().minutes = minutes;
            self.idle_restart_at(IdleClock::now());
            Ok(())
        })
    }

    /// Looks at the count at the moment `at` and closes the vault if this
    /// device's wait has passed with nothing done. True when it closed it
    /// (the caller tells the window).
    ///
    /// The dictation lock is taken first and held until the vault is
    /// closed: no meeting or dictation can start between the look and the
    /// close, and a lock and a new unlock cannot slip in between either
    /// (locking waits for the same lock). If that lock is busy, something
    /// is under way (a recording starting or a stop finishing its
    /// transcript): the app is in use, and so is it while a meeting or a
    /// dictation records. Both start the count again.
    pub fn idle_check(&self, at: IdleClock) -> bool {
        if !self.vault_open.load(Ordering::SeqCst) {
            return false;
        }
        let voice = match self.voice.try_lock() {
            Ok(v) => v,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => {
                self.idle_restart_at(at);
                return false;
            }
        };
        if voice.meeting.is_some() || voice.dictation.is_some() {
            self.idle_restart_at(at);
            return false;
        }
        {
            let st = self.idle_state();
            let Some(last) = st.last else {
                return false;
            };
            if !st.ran_out(last, at) {
                return false;
            }
        }
        // The count's lock is let go first: a touch never waits for the
        // vault's lock, which closing takes.
        self.close_under(voice);
        true
    }

    /// Starts the watcher thread, once. It runs for the life of the app
    /// and does nothing while the vault is closed.
    pub fn start_idle_watch(self: &Arc<Self>) {
        let mut st = self.idle_state();
        if st.watching {
            return;
        }
        let b = Arc::clone(self);
        let started = std::thread::Builder::new()
            .name("cofre-inatividade".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(IDLE_LOOK_EVERY);
                    let at = IdleClock::now();
                    if b.idle_check(at) {
                        b.idle_tell();
                    } else if b.sensitive_expire_at(at) {
                        // The vault stays open, but its sensitive notes
                        // close: the window hides the one on screen.
                        b.sensitive_tell();
                    }
                }
            });
        match started {
            Ok(_) => st.watching = true,
            // Without the thread the vault only closes by hand; the next
            // unlock tries to start it again.
            Err(e) => eprintln!("cofre-inatividade: {e}"),
        }
    }
}
