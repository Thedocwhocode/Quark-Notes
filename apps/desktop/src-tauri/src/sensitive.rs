//! The guard on notes marked sensitive (phase 20, deliverable 8b; HIPAA
//! 164.502(b) and 164.312(d), ISO 27001 A.5.12 and A.8.5).
//!
//! A note the person marked sensitive, or one in a marked folder, opens
//! only after the vault's password is asked again: like a drawer with its
//! own key inside a house that is already unlocked. Once the password is
//! given, every guarded note opens for a while; the drawer closes again
//! after [`SENSITIVE_WINDOW`] with nothing done in the app, when the person
//! closes it, or when the vault closes.
//!
//! The guard lives here, in the process that holds the keys: a command
//! that would hand the window a guarded note's content refuses with the
//! message `sensitive_locked` while the drawer is closed, whatever the
//! window believes. Writing to a guarded note is never refused, so an edit
//! in flight when the drawer closes is not lost; its answer carries no text.
//!
//! What qn-core says is guarded: see `qn_core`'s `sensitive` module.

use std::collections::HashSet;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;

use qn_core::{AccessAction, Workspace};

use crate::backend::{Backend, CmdResult, user_error};
use crate::idle::IdleClock;
use crate::msg::Msg;

/// How long the guarded notes stay open with nothing done in the app.
pub const SENSITIVE_WINDOW: Duration = Duration::from_secs(5 * 60);

/// Told when the guarded notes closed by themselves, so the window hides
/// the one on screen.
pub type SensitiveNotifier = Arc<dyn Fn() + Send + Sync>;

/// The drawer's state, in the backend.
#[derive(Default)]
pub(crate) struct SensitiveGate {
    /// The last time the person did something while it was open; none
    /// while it is closed.
    last: Option<IdleClock>,
    /// Counts the closes: a password checked before one of them opens
    /// nothing after it.
    closes: u64,
    /// Told after it closed by itself.
    notifier: Option<SensitiveNotifier>,
    /// The guarded notes opened since it last opened: the access diary
    /// (8c) writes a note's opening once per opening of the drawer, not at
    /// each of the reads an editor makes while it is shown.
    opened: HashSet<String>,
}

impl SensitiveGate {
    /// Closes it, and makes stale every password check still under way.
    fn close(&mut self) {
        self.last = None;
        self.closes = self.closes.wrapping_add(1);
        self.opened.clear();
    }

    /// Open at the moment `at`: opened and not yet run out.
    fn open_at(&self, at: IdleClock) -> bool {
        self.last
            .is_some_and(|last| at.since(last) < SENSITIVE_WINDOW)
    }

    /// Whether what `read` read may go out at `at`: it was not guarded,
    /// or the drawer is open and, for a read with a moment, has not closed
    /// since. A pass keeps the drawer open from then on.
    fn still_at(&mut self, read: GuardedRead, at: IdleClock) -> bool {
        if !read.guarded {
            return true;
        }
        if !self.open_at(at) || read.closes.is_some_and(|c| c != self.closes) {
            return false;
        }
        self.last = Some(at);
        true
    }
}

/// What a model's job read, as the drawer stood then (phase 20, 8b2):
/// whether it was guarded, and how many times the drawer had closed by
/// then. A guarded read stays good only while the drawer stays open from
/// then on: a close in between spoils it even when the drawer opened
/// again, like a ticket for a show that was called off and set for
/// another night.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GuardedRead {
    /// Whether the material read was guarded.
    pub(crate) guarded: bool,
    /// The drawer's close count when it was read; none for material read
    /// outside a model's job, which needs the drawer open only now.
    closes: Option<u64>,
}

impl GuardedRead {
    /// Material that is not guarded: no drawer to keep open.
    pub(crate) const OPEN: Self = Self {
        guarded: false,
        closes: None,
    };

    /// The same moment, for material that turned out guarded or not
    /// later on (an answer's sources, known once it is written).
    pub(crate) fn holding(self, guarded: bool) -> Self {
        Self { guarded, ..self }
    }

    /// This read as it stands for note `id` now: guarded when it was, or
    /// when the note was marked since. Such a note needs the drawer open
    /// since the job began, so a close and a new opening in between keep
    /// the job's work back even for a note marked while the model worked.
    /// Under the vault's lock.
    pub(crate) fn now_for(self, ws: &Workspace, id: &str) -> CmdResult<Self> {
        if self.guarded {
            return Ok(self);
        }
        Ok(self.holding(ws.note_guarded(id).map_err(user_error)?))
    }

    /// This read as it stands for the notes `ids` it drew on now: guarded
    /// when it was, or when any of them is marked since, or gone (whether
    /// a gone note was marked cannot be read any more). A mark put on while
    /// the model worked reaches what it has not handed back yet, as a
    /// letter stamped "confidential" before it leaves the desk. Under the
    /// vault's lock.
    pub(crate) fn now_for_any<'a>(
        self,
        ws: &Workspace,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> CmdResult<Self> {
        if self.guarded {
            return Ok(self);
        }
        for id in ids {
            if ws.note_guarded_or_gone(id).map_err(user_error)? {
                return Ok(self.holding(true));
            }
        }
        Ok(self)
    }
}

/// The message for a guarded note asked for while the drawer is closed.
pub(crate) fn sensitive_locked() -> Msg {
    Msg::new("sensitive_locked")
}

/// What a command does to a guarded thing, for the access diary (phase
/// 20, 8c): written once the drawer lets it through and before it is done,
/// so a line stands for every attempt that got past the drawer, and one
/// that cannot be written stops the command. Like the sign-in book at a
/// records room: no signature, no file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Access<'a> {
    /// What is done.
    pub(crate) action: AccessAction,
    /// To what.
    pub(crate) target: Target<'a>,
    /// More about it ("pdf", "site"…), often empty.
    pub(crate) detail: &'static str,
}

/// What an [`Access`] is done to.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Target<'a> {
    /// A note or a folder, by id.
    Item(&'a str),
    /// The note a file belongs to, by the file's id.
    FileOf(&'a str),
}

impl<'a> Access<'a> {
    /// Opening note `id`'s content.
    pub(crate) fn open(id: &'a str) -> Self {
        Self::on(AccessAction::Open, id, "")
    }

    /// `action` on note or folder `id`, with `detail`.
    pub(crate) fn on(action: AccessAction, id: &'a str, detail: &'static str) -> Self {
        Self {
            action,
            target: Target::Item(id),
            detail,
        }
    }
}

impl Backend {
    /// The drawer, behind its lock. A panic elsewhere never poisons it for
    /// good. Taken after the vault's lock, never before it.
    fn gate(&self) -> MutexGuard<'_, SensitiveGate> {
        self.sensitive
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets who is told when the guarded notes closed by themselves.
    pub fn set_sensitive_notifier(&self, notify: impl Fn() + Send + Sync + 'static) {
        self.gate().notifier = Some(Arc::new(notify));
    }

    /// Opens the guarded notes with the vault's password. A wrong one
    /// counts toward the same wait as at the door, and opens nothing. The
    /// key is derived with the vault let go, so other commands go on; the
    /// drawer then opens only if the same vault is still the one open and
    /// nothing closed the drawer meanwhile (the person's hand, the vault
    /// closing, even if the same vault opened again).
    pub fn sensitive_unlock(&self, password: &str) -> CmdResult<()> {
        self.sensitive_unlock_then(password, || ())
    }

    /// [`Backend::sensitive_unlock`], running `meanwhile` after the
    /// password is checked and before the drawer opens: where tests put
    /// what can happen while the key is being derived.
    #[doc(hidden)]
    pub fn sensitive_unlock_then(&self, password: &str, meanwhile: impl FnOnce()) -> CmdResult<()> {
        let (ask, closes) = self.with(|ws| Ok((ws.password_ask(), self.gate().closes)))?;
        ask.confirm(password).map_err(user_error)?;
        meanwhile();
        self.with(|ws| {
            let mut g = self.gate();
            if !ask.is_for(ws) || g.closes != closes {
                return Err(qn_core::CoreError::StaleVault);
            }
            let now = IdleClock::now();
            // A drawer that ran out with no one there to close it yet is
            // closed first: a job that read a guarded note before it ran
            // out then sees the close, and the new opening does not carry
            // its old reading on (phase 20, 8b2).
            if g.last.is_some() && !g.open_at(now) {
                g.close();
            }
            // Written before it opens: a drawer whose opening cannot be
            // written down stays shut.
            ws.log_access(AccessAction::Drawer, "", "")?;
            g.last = Some(now);
            Ok(())
        })
    }

    /// Whether the guarded notes are open now.
    pub fn sensitive_open(&self) -> bool {
        self.gate().open_at(IdleClock::now())
    }

    /// Closes the guarded notes now, by the person's hand.
    pub fn sensitive_lock(&self) {
        self.gate().close();
    }

    /// The person did something in the window at `at`: an open drawer
    /// stays open from then on. One that already ran out stays as it is,
    /// for the watcher (or the next read) to close.
    pub fn sensitive_touch_at(&self, at: IdleClock) {
        let mut g = self.gate();
        if g.open_at(at) {
            g.last = Some(at);
        }
    }

    /// Looks at the drawer at `at` and closes it when its time ran out.
    /// True when it closed it now (the caller tells the window).
    pub fn sensitive_expire_at(&self, at: IdleClock) -> bool {
        let mut g = self.gate();
        if g.last.is_some() && !g.open_at(at) {
            g.close();
            return true;
        }
        false
    }

    /// Tells the window the guarded notes closed by themselves, unless a
    /// password opened them again since: a late notice would hide notes
    /// the person just opened.
    pub(crate) fn sensitive_tell(&self) {
        let notify = {
            let g = self.gate();
            if g.last.is_some() {
                return;
            }
            g.notifier.clone()
        };
        if let Some(notify) = notify {
            notify();
        }
    }

    /// Closes the drawer as the vault closes: a vault opened again starts
    /// with the guarded notes closed.
    pub(crate) fn sensitive_closed(&self) {
        self.gate().close();
    }

    /// Lets a guarded thing through at `at` only while the drawer is open,
    /// and keeps it open from then on: reading a guarded note is using it.
    fn sensitive_pass_at(&self, guarded: bool, at: IdleClock) -> CmdResult<()> {
        if !guarded {
            return Ok(());
        }
        let mut g = self.gate();
        if !g.open_at(at) {
            return Err(sensitive_locked());
        }
        g.last = Some(at);
        Ok(())
    }

    /// [`Backend::sensitive_pass_at`] now: for a guarded thing asked for
    /// outside a model's job, or one marked while the job ran. Called
    /// under the vault's lock or with no lock held.
    pub(crate) fn sensitive_pass(&self, guarded: bool) -> CmdResult<()> {
        self.sensitive_pass_at(guarded, IdleClock::now())
    }

    /// [`Backend::sensitive_pass`] as a model's job reads its material
    /// (phase 20, 8b2), as a person opening it would: gives the moment
    /// back, for [`Backend::sensitive_still`] to check before the job
    /// hands back or keeps what the model wrote from it.
    pub(crate) fn sensitive_read(&self, guarded: bool) -> CmdResult<GuardedRead> {
        let now = IdleClock::now();
        let mut g = self.gate();
        if guarded {
            if !g.open_at(now) {
                return Err(sensitive_locked());
            }
            g.last = Some(now);
        }
        Ok(GuardedRead {
            guarded,
            closes: Some(g.closes),
        })
    }

    /// Whether the drawer is open now, and the moment as a job that reads
    /// nothing guarded yet sees it ([`GuardedRead::holding`] says later
    /// whether it did).
    pub(crate) fn sensitive_moment(&self) -> (bool, GuardedRead) {
        let g = self.gate();
        let moment = GuardedRead {
            guarded: false,
            closes: Some(g.closes),
        };
        (g.open_at(IdleClock::now()), moment)
    }

    /// Lets a model's result through only when what it read was not
    /// guarded, or the drawer has stayed open since it was read: a close
    /// in between keeps it back even if the drawer opened again.
    pub(crate) fn sensitive_still(&self, read: GuardedRead) -> CmdResult<()> {
        if self.gate().still_at(read, IdleClock::now()) {
            Ok(())
        } else {
            Err(sensitive_locked())
        }
    }

    /// [`Backend::sensitive_still`] for a job that drew on the notes `ids`,
    /// as they stand now ([`GuardedRead::now_for_any`]): a note marked
    /// while the model worked keeps back what was not handed over yet
    /// when the drawer is closed, and a mark taken off meanwhile frees
    /// nothing read guarded (phase 20, 8b2). Takes the vault's lock, so
    /// it is not called under it.
    pub(crate) fn sensitive_still_for<'a>(
        &self,
        read: GuardedRead,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> CmdResult<()> {
        self.sensitive_hand_over(read, ids, || ())
    }

    /// [`Backend::sensitive_still_for`] that also runs `hand` (showing a
    /// piece of an answer, say) before the drawer can close or a note be
    /// marked: the check and the hand-over happen under the same locks, the
    /// vault's then the drawer's, as a clerk who checks the name and hands
    /// the envelope over without turning away in between.
    pub(crate) fn sensitive_hand_over<'a, T>(
        &self,
        read: GuardedRead,
        ids: impl IntoIterator<Item = &'a str>,
        hand: impl FnOnce() -> T,
    ) -> CmdResult<T> {
        let guard = (!read.guarded).then(|| self.lock_ws());
        let read = match guard.as_ref() {
            Some(g) => read.now_for_any(g.as_ref().ok_or_else(crate::backend::locked)?, ids)?,
            None => read,
        };
        self.sensitive_commit(read, || Ok(hand()))
    }

    /// Runs `write` only when [`Backend::sensitive_still`] lets `read`
    /// through, holding the drawer's lock until `write` is done: a close
    /// by hand or by the clock waits for the write, so either the drawer
    /// closed first and nothing is written, or the write and what it hands
    /// back are made while it was open (phase 20, 8b2), as a door that
    /// cannot shut while someone stands in it. Called under the vault's
    /// lock; `write` must not look at the drawer again.
    pub(crate) fn sensitive_commit<T>(
        &self,
        read: GuardedRead,
        write: impl FnOnce() -> CmdResult<T>,
    ) -> CmdResult<T> {
        let mut g = self.gate();
        if !g.still_at(read, IdleClock::now()) {
            return Err(sensitive_locked());
        }
        write()
    }

    /// [`Backend::sensitive_commit`] for a model job's write to note `id`
    /// ([`GuardedRead::now_for`]): a drawer closed by then keeps the write
    /// back, as a door shut while you were out keeps the parcel outside.
    pub(crate) fn sensitive_commit_for<T>(
        &self,
        ws: &mut Workspace,
        id: &str,
        read: GuardedRead,
        write: impl FnOnce(&mut Workspace) -> CmdResult<T>,
    ) -> CmdResult<T> {
        let read = read.now_for(ws, id)?;
        self.sensitive_commit(read, || write(ws))
    }

    /// Runs `search` with the guarded notes searched while the drawer is
    /// open, and treated as `closed` says otherwise (phase 20, 8b2). The
    /// store leaves them out before any limit, so they never take an open
    /// note's place. A drawer closed while the search ran sends it again
    /// as closed: like a letter written before the move, it is not posted
    /// to the old address.
    ///
    /// `shut` is the window showing the drawer closed: it then gets the
    /// closed answer even if Rust's drawer is still open (a close the
    /// window asked for that failed on its way), so the screen never shows
    /// more than it says.
    pub(crate) fn guarded_scope<T>(
        &self,
        closed: qn_core::Guarded,
        shut: bool,
        search: impl Fn(qn_core::Guarded) -> CmdResult<T>,
    ) -> CmdResult<T> {
        let open = !shut && self.sensitive_open();
        let found = search(if open {
            qn_core::Guarded::Searched
        } else {
            closed
        })?;
        if open && !self.sensitive_open() {
            return search(closed);
        }
        Ok(found)
    }

    /// Runs `f` on the open vault when note `id` is not guarded or the
    /// drawer is open; else fails with `sensitive_locked`. For every
    /// command that hands the window a note's content or writes it out.
    pub(crate) fn with_note<T>(
        &self,
        id: &str,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        self.with_access(Access::open(id), f)
    }

    /// [`Backend::with_note`] for `access` on its note: what the diary
    /// writes when the note is guarded (sharing it, say, phase 20, 8c).
    pub(crate) fn with_access<T>(
        &self,
        access: Access<'_>,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        self.with_guard(false, |ws| target_guarded(ws, access.target), access, f)
    }

    /// Runs `f` on the open vault, then lets its answer through only when
    /// the note that `owner` names in it is not guarded or the drawer is
    /// open; else fails with `sensitive_locked`. For a command that finds a
    /// note by something else (a reference by its DOI) and hands the window
    /// a part of it: the mark is read under the same hold of the vault as
    /// the find, so a note marked meanwhile cannot slip out.
    pub(crate) fn with_found<T>(
        &self,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
        owner: impl FnOnce(&T) -> Option<&str>,
    ) -> CmdResult<T> {
        let mut vault = self.lock_ws();
        let ws = vault.as_mut().ok_or_else(crate::backend::locked)?;
        let found = f(ws).map_err(user_error)?;
        if let Some(id) = owner(&found)
            && ws.note_guarded(id).map_err(user_error)?
        {
            self.pass_and_log(ws, false, Access::open(id))?;
        }
        Ok(found)
    }

    /// [`Backend::with_note`] for a command that hands the window the text
    /// of several notes at once: `f` finds them, and `guarded` names the
    /// note of each that is guarded. See [`Backend::release`].
    pub(crate) fn with_released<T>(
        &self,
        id: &str,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<Vec<T>>,
        guarded: impl Fn(&T) -> Option<&str>,
    ) -> CmdResult<Vec<T>> {
        let mut vault = self.lock_ws();
        let ws = vault.as_mut().ok_or_else(crate::backend::locked)?;
        if ws.note_guarded(id).map_err(user_error)? {
            self.pass_and_log(ws, false, Access::open(id))?;
        }
        let found = f(ws).map_err(user_error)?;
        self.release(ws, found, guarded)
    }

    /// Lets `found` out: a guarded note's part only once the drawer is seen
    /// open after the read and the diary has the opening's line. A drawer
    /// that closed meanwhile keeps back every guarded part, those already
    /// let through too; a line that cannot be written lets nothing out.
    fn release<T>(
        &self,
        ws: &mut Workspace,
        mut found: Vec<T>,
        guarded: impl Fn(&T) -> Option<&str>,
    ) -> CmdResult<Vec<T>> {
        for note in found.iter().filter_map(&guarded) {
            match self.pass_and_log(ws, false, Access::open(note)) {
                Ok(()) => {}
                Err(e) if e.code == sensitive_locked().code => {
                    found.retain(|x| guarded(x).is_none());
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(found)
    }

    /// [`Backend::with_note`] for a note's file, by the file's id: the
    /// diary's line is written as `action` on its note, `Open` for reading
    /// it here (once per opening of the drawer), `Export` for a copy saved
    /// outside the vault (each time).
    pub(crate) fn with_attachment<T>(
        &self,
        id: &str,
        action: AccessAction,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        let access = Access {
            action,
            target: Target::FileOf(id),
            detail: "file",
        };
        self.with_access(access, f)
    }

    /// Like [`Backend::with_note`], for a change that tells sync, which
    /// would leave a guarded note open when `opens` says so (taking a mark
    /// off, moving a note out of a marked folder): refused while the
    /// drawer is closed, so only someone who could open the note can
    /// unguard it.
    pub(crate) fn change_guarded<T>(
        &self,
        opens: impl FnOnce(&Workspace) -> qn_core::Result<bool>,
        access: Access<'_>,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        let out = self.with_guard(false, |ws| opens(ws), access, f);
        self.poke();
        out
    }

    /// An export of note `id` (phase 20, 8b2b): `f` runs under the vault's
    /// lock once the drawer lets it, which it must be open for when the
    /// note itself is guarded or the person asked to put its sensitive
    /// parts in (`guarded`).
    pub(crate) fn export_guarded<T>(
        &self,
        id: &str,
        guarded: bool,
        detail: &'static str,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        self.with_guard(
            false,
            |ws| Ok(guarded || ws.note_guarded(id)?),
            Access::on(AccessAction::Export, id, detail),
            f,
        )
    }

    /// An export of several notes (the site, phase 20, 8b2b): `f` runs
    /// under the vault's lock, once the drawer is open when the person
    /// asked to put the sensitive notes in (`guarded`).
    /// The diary gets a line for each of the notes `ids` that is guarded,
    /// when they go in.
    pub(crate) fn export_asked<T>(
        &self,
        guarded: bool,
        ids: &[String],
        detail: &'static str,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        let mut vault = self.lock_ws();
        let ws = vault.as_mut().ok_or_else(crate::backend::locked)?;
        if guarded {
            self.sensitive_pass(true)?;
            // A note named twice goes out once, so it is one line.
            let mut seen = HashSet::new();
            for id in ids.iter().filter(|id| seen.insert(id.as_str())) {
                if ws.note_guarded(id).map_err(user_error)? {
                    ws.log_access(AccessAction::Export, id, detail)
                        .map_err(user_error)?;
                }
            }
        }
        f(ws).map_err(user_error)
    }

    /// A saved version of manuscript `id` (phase 20, 8b2b): `f` runs once
    /// the drawer lets it, which it must be open for when the manuscript,
    /// or a note that is or was one of its chapters, is guarded now. A
    /// version keeps the chapters' text as it was kept, so a chapter marked
    /// after the version was kept guards it too. `shut`: the window shows
    /// the drawer closed, so such a version is refused even while the
    /// drawer here has not closed yet.
    pub(crate) fn version_guarded<T>(
        &self,
        id: &str,
        shut: bool,
        access: Access<'_>,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        self.with_guard(
            shut,
            |ws| Ok(ws.note_guarded(id)? || ws.manuscript_chapters_guarded(id)?),
            access,
            f,
        )
    }

    /// The vault's lock, then the drawer's: `guarded` is read and `f` runs
    /// under the same hold of the vault, so a mark set in between cannot
    /// slip a note out unguarded. A guarded thing is refused outright when
    /// the window shows the drawer closed (`shut`). `access` is what the
    /// diary writes when it is guarded.
    pub(crate) fn with_guard<T>(
        &self,
        shut: bool,
        guarded: impl FnOnce(&mut Workspace) -> qn_core::Result<bool>,
        access: Access<'_>,
        f: impl FnOnce(&mut Workspace) -> qn_core::Result<T>,
    ) -> CmdResult<T> {
        let mut vault = self.lock_ws();
        let ws = vault.as_mut().ok_or_else(crate::backend::locked)?;
        if guarded(ws).map_err(user_error)? {
            self.pass_and_log(ws, shut, access)?;
        }
        f(ws).map_err(user_error)
    }

    /// Lets a guarded thing through when the drawer is open (and the
    /// window does not show it closed, `shut`), then writes `access` in the
    /// diary: an opening only the first time since the drawer opened.
    /// Under the vault's lock; the drawer's is let go before the diary is
    /// written.
    pub(crate) fn pass_and_log(
        &self,
        ws: &mut Workspace,
        shut: bool,
        access: Access<'_>,
    ) -> CmdResult<()> {
        if shut {
            return Err(sensitive_locked());
        }
        let target = match access.target {
            Target::Item(id) => id.to_owned(),
            Target::FileOf(id) => ws.attachment_owner(id).map_err(user_error)?,
        };
        let first = {
            let now = IdleClock::now();
            let mut g = self.gate();
            if !g.open_at(now) {
                return Err(sensitive_locked());
            }
            g.last = Some(now);
            access.action != AccessAction::Open || g.opened.insert(target.clone())
        };
        if !first {
            return Ok(());
        }
        if let Err(e) = ws.log_access(access.action, &target, access.detail) {
            // Not written: the next opening tries again.
            if access.action == AccessAction::Open {
                self.gate().opened.remove(&target);
            }
            return Err(user_error(e));
        }
        Ok(())
    }

    /// Whether note `id`'s content is to be held back now: it is guarded
    /// and the drawer is closed. For a command that hands out several
    /// things and leaves out a guarded note's part instead of failing.
    /// Called under the vault's lock (the drawer's comes after it).
    pub(crate) fn sensitive_hidden(&self, ws: &Workspace, id: &str) -> qn_core::Result<bool> {
        Ok(ws.note_guarded(id)? && !self.sensitive_open())
    }

    /// Takes the passages out of the guarded notes in a backlinks list
    /// while the drawer is closed: each note stays, by title and count, so
    /// the person knows it links here without reading it.
    pub(crate) fn hide_guarded_passages(&self, found: &mut qn_core::Referrers) {
        if self.sensitive_open() {
            return;
        }
        for r in found.notes.iter_mut().filter(|r| r.note.guarded) {
            r.snippets.clear();
        }
    }

    /// Takes the excerpts out of the guarded notes among a note's link
    /// suggestions while the drawer is closed; see [`hide_guarded_excerpts`].
    pub(crate) fn hide_guarded_suggestions(&self, found: &mut Option<qn_core::Related>) {
        if !self.sensitive_open()
            && let Some(found) = found
        {
            hide_guarded_excerpts(found);
        }
    }

    /// Marks note `id` sensitive, or takes its own mark off; taking a mark
    /// off a guarded note needs the drawer open.
    pub fn note_sensitive_set(&self, id: &str, on: bool) -> CmdResult<qn_core::NoteSummary> {
        self.change_guarded(
            |ws| Ok(!on && ws.note_guarded(id)?),
            Access::on(AccessAction::Unmark, id, ""),
            |ws| ws.set_note_sensitive(id, on),
        )
    }

    /// Marks folder `id` sensitive, or takes its mark off; taking a mark
    /// off a guarded folder needs the drawer open.
    pub fn folder_sensitive_set(&self, id: &str, on: bool) -> CmdResult<crate::backend::FolderDto> {
        self.change_guarded(
            |ws| Ok(!on && ws.folder_guarded(id)?),
            Access::on(AccessAction::Unmark, id, "folder"),
            |ws| ws.set_folder_sensitive(id, on).map(Into::into),
        )
    }
}

/// Empties a comments view stored on note `id` and marks it unread, unless
/// `hidden` says for sure the note may be read: a guard that could not be
/// read hides it as a closed drawer does.
pub(crate) fn hide_comments_unless_open(
    view: &mut qn_core::CommentsView,
    hidden: qn_core::Result<bool>,
) {
    if hidden.unwrap_or(true) {
        view.threads.clear();
        view.suggestions.clear();
        view.unread = true;
    }
}

/// Empties the excerpt of each guarded note among link suggestions: the
/// note stays, by title, so the person can still open it with the
/// password, but none of its words shows.
pub(crate) fn hide_guarded_excerpts(found: &mut qn_core::Related) {
    for r in found.notes.iter_mut().filter(|r| r.note.guarded) {
        r.excerpt.clear();
    }
}

/// Takes out of a conversation each answer drawn from a note that
/// `guarded` says is guarded (phase 20, 8b2), cited or read through an
/// earlier answer: its text, sources and citations go, and `held` tells
/// the window why the answer is not there. For the window while the
/// drawer is closed, and for the earlier turns a question sends with it
/// when they must not reach the model.
pub(crate) fn hold_guarded_answers(
    messages: &mut [qn_core::ChatMessage],
    guarded: impl Fn(&str) -> qn_core::Result<bool>,
) -> qn_core::Result<()> {
    // Each note's mark looked up once, however many answers drew on it.
    let mut known = std::collections::HashMap::new();
    for m in messages.iter_mut() {
        let mut held = false;
        // Recorded or guessed: an old answer that may repeat a guarded
        // note is held as one that surely does.
        for id in m.held_by() {
            let marked = if let Some(&marked) = known.get(id) {
                marked
            } else {
                let marked = guarded(id)?;
                known.insert(id.to_owned(), marked);
                marked
            };
            if marked {
                held = true;
                break;
            }
        }
        if held {
            m.text.clear();
            m.sources.clear();
            m.cited.clear();
            m.inherited.clear();
            m.guessed.clear();
            m.held = true;
        }
    }
    Ok(())
}

/// Every note `messages` drew on, cited or read through an earlier
/// answer, each once, guarded or not: what an answer written from them
/// inherits. Kept whatever the notes' marks are now, so a note marked
/// later holds every answer that passed its words on, like a family tree
/// that keeps every name and not only the famous ones.
pub(crate) fn notes_of<'a>(
    messages: impl IntoIterator<Item = &'a qn_core::ChatMessage>,
) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    messages
        .into_iter()
        .flat_map(qn_core::ChatMessage::drawn_on)
        .filter(|id| seen.insert(*id))
        .map(str::to_owned)
        .collect()
}

/// One line of the access diary, for the window (phase 20, 8c).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AccessLineDto {
    /// Its place in the diary, from 1.
    pub seq: i64,
    /// When, in milliseconds since 1970.
    pub at: i64,
    /// What was done: "drawer", "open", "export", "share", "unmark",
    /// "trash" or "erase".
    pub action: String,
    /// The note or folder; empty for the drawer.
    pub target: String,
    /// Its title then.
    pub title: String,
    /// More about it ("pdf", "site"…), often empty.
    pub detail: String,
}

impl From<qn_core::AccessLine> for AccessLineDto {
    fn from(l: qn_core::AccessLine) -> Self {
        Self {
            seq: l.seq,
            at: l.at,
            action: l.action,
            target: l.target,
            title: l.title,
            detail: l.detail,
        }
    }
}

/// What checking the diary found: how many lines, and the first one that
/// does not hold (one past the last when lines were cut from the end).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AccessCheckDto {
    pub lines: i64,
    pub broken_at: Option<i64>,
}

impl Backend {
    /// Up to `limit` lines of the access diary, newest first, from before
    /// line `before`. Titles only, as the note list shows them with the
    /// drawer closed, so no drawer is asked for.
    pub fn access_log(&self, before: Option<i64>, limit: u32) -> CmdResult<Vec<AccessLineDto>> {
        self.with(|ws| {
            Ok(ws
                .access_log(before, limit.min(500))?
                .into_iter()
                .map(Into::into)
                .collect())
        })
    }

    /// Checks the whole access diary's chain.
    pub fn access_log_check(&self) -> CmdResult<AccessCheckDto> {
        self.with(|ws| {
            let c = ws.access_log_check()?;
            Ok(AccessCheckDto {
                lines: c.lines,
                broken_at: c.broken_at,
            })
        })
    }
}

/// Whether `target`'s note is guarded: for a file, the note it belongs to.
fn target_guarded(ws: &Workspace, target: Target<'_>) -> qn_core::Result<bool> {
    match target {
        Target::Item(id) => ws.note_guarded(id),
        Target::FileOf(id) => ws.attachment_guarded(id),
    }
}

/// Writes `action` on note `id` in the access diary when the note is
/// guarded (phase 20, 8c): for a change that needs no drawer (to the
/// trash, deleted for good), written before it is made, under the vault's
/// lock with it.
pub(crate) fn log_if_guarded(
    ws: &mut Workspace,
    id: &str,
    action: AccessAction,
) -> qn_core::Result<()> {
    if ws.note_guarded(id)? {
        ws.log_access(action, id, "")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{hide_comments_unless_open, hide_guarded_excerpts, hold_guarded_answers, notes_of};
    use crate::backend::{Backend, TEST_PW as PW};
    use qn_core::NoteSummary;
    use std::sync::Arc;

    /// A vault in a folder of its own, with one note marked sensitive and
    /// the drawer closed. The folder lives as long as the first value.
    fn vault_with_a_guarded_note() -> (tempfile::TempDir, Arc<Backend>, NoteSummary) {
        let tmp = tempfile::tempdir().unwrap();
        let b = crate::backend::made_backend_at(&tmp);
        let n = b.create_note(None, "doc").unwrap();
        b.set_note_text(&n.id, "# Prontuário").unwrap();
        b.note_sensitive_set(&n.id, true).unwrap();
        (tmp, b, n)
    }

    /// A diary that cannot be written stops what it would have recorded
    /// (phase 20, 8c): the drawer stays shut, the note stays closed, and an
    /// opening not written is tried again at the next read.
    #[test]
    fn nothing_opens_when_its_line_cannot_be_written() {
        let (tmp, b, n) = vault_with_a_guarded_note();
        let fail = |on: bool| {
            let sql = if on {
                "CREATE TEMP TRIGGER fail_diary BEFORE INSERT ON access_log \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;"
            } else {
                "DROP TRIGGER fail_diary"
            };
            b.lock_ws()
                .as_ref()
                .unwrap()
                .store()
                .run_sql_for_tests(sql)
                .unwrap();
        };
        fail(true);
        assert!(b.sensitive_unlock(PW).is_err());
        assert!(!b.sensitive_open(), "no line, no drawer");
        fail(false);
        b.sensitive_unlock(PW).unwrap();
        fail(true);
        assert!(b.read_note(&n.id).is_err(), "no line, no note");
        fail(false);
        b.read_note(&n.id).unwrap();
        let lines = b.access_log(None, 10).unwrap();
        let actions: Vec<&str> = lines.iter().map(|l| l.action.as_str()).collect();
        assert_eq!(actions, ["open", "drawer"]);
        // A guarded record put in an export of the references, the same:
        // the text is not handed over.
        let added = b
            .import_references(None, "@misc{sigilo, title={Laudo sigiloso}}")
            .unwrap();
        b.note_sensitive_set(&added.added[0].id, true).unwrap();
        fail(true);
        assert!(b.export_references(None, "bibtex", true).is_err());
        fail(false);
        assert!(
            b.export_references(None, "bibtex", true)
                .unwrap()
                .text
                .contains("sigilo")
        );
        // Its abstract in a screening, the same.
        let review = b.create_note(None, "screening").unwrap().id;
        let ris = "TY  - JOUR\nTI  - Relato\nAB  - Resumo sigiloso.\nER  - \n\n";
        b.screening_import(&review, "PubMed", "", ris).unwrap();
        let rec = b.screening_read(&review).unwrap().records.remove(0);
        b.note_sensitive_set(&rec.note, true).unwrap();
        fail(true);
        let asked = [rec.id];
        assert!(b.screening_abstracts(&review, &asked, false).is_err());
        fail(false);
        assert_eq!(
            b.screening_abstracts(&review, &asked, false).unwrap().len(),
            1
        );
        // Exporting everything with the sensitive notes in: nothing goes,
        // and the folder it began is taken away.
        let out = tmp.path().join("baixados");
        std::fs::create_dir(&out).unwrap();
        fail(true);
        assert!(b.export_everything(&out, true).is_err());
        fail(false);
        assert_eq!(
            std::fs::read_dir(&out).unwrap().count(),
            0,
            "a failed export left a folder"
        );
        // To the trash and deleted for good, the same.
        fail(true);
        assert!(b.trash_note(&n.id).is_err());
        assert!(!b.read_note(&n.id).unwrap().note.trashed);
        fail(false);
    }

    /// Text read while the drawer was open and ready only after it closed
    /// stays back, and leaves no line: nobody saw it.
    #[test]
    fn a_drawer_closed_during_the_read_keeps_the_guarded_part_back() {
        let (_tmp, b, n) = vault_with_a_guarded_note();
        let id = n.id.as_str();
        let found = || vec![(None, "aberto"), (Some(id), "sigilo")];
        let release = || {
            let mut vault = b.lock_ws();
            b.release(vault.as_mut().unwrap(), found(), |x| x.0)
                .unwrap()
        };
        let opened = || {
            let lines = b.access_log(None, 10).unwrap();
            lines.iter().filter(|l| l.action == "open").count()
        };
        assert_eq!(release(), [(None, "aberto")]);
        assert_eq!(opened(), 0);
        b.sensitive_unlock(PW).unwrap();
        assert_eq!(release(), found());
        assert_eq!(opened(), 1);
        b.sensitive_lock();
        assert_eq!(release(), [(None, "aberto")]);
        assert_eq!(opened(), 1);
    }

    /// A view of a change already stored: no threads to hand out here, so
    /// `unread` alone tells whether it was hidden.
    fn stored_view() -> qn_core::CommentsView {
        qn_core::CommentsView {
            my_name: "Ana".into(),
            threads: Vec::new(),
            suggestions: Vec::new(),
            version: "v".into(),
            unread: false,
            text_changed: false,
        }
    }

    #[test]
    fn a_guard_that_cannot_be_read_hides_the_comments() {
        let mut open = stored_view();
        hide_comments_unless_open(&mut open, Ok(false));
        assert!(!open.unread, "a note known to be readable shows them");
        let mut failed = stored_view();
        hide_comments_unless_open(
            &mut failed,
            Err(qn_core::CoreError::Invalid("guard unread".into())),
        );
        assert!(failed.unread, "an unknown guard hides them");
    }

    /// A note's line in a list, titled `title`, guarded when `guarded`.
    fn summary(id: &str, title: &str, guarded: bool) -> qn_core::NoteSummary {
        qn_core::NoteSummary {
            id: id.into(),
            folder_id: None,
            kind: "doc",
            title: title.into(),
            excerpt: String::new(),
            pinned: false,
            created_at: 0,
            updated_at: 0,
            trashed: false,
            sensitive: guarded,
            guarded,
        }
    }

    #[test]
    fn a_guarded_suggestion_keeps_its_title_and_loses_its_words() {
        let note = |id: &str, guarded: bool| qn_core::RelatedNote {
            note: summary(id, &format!("Nota {id}"), guarded),
            excerpt: format!("palavras de {id}"),
        };
        let mut found = qn_core::Related {
            notes: vec![note("a", true), note("b", false)],
            indexed: true,
        };
        hide_guarded_excerpts(&mut found);
        assert_eq!(found.notes.len(), 2, "the guarded note stays listed");
        assert_eq!(found.notes[0].note.title, "Nota a");
        assert_eq!(found.notes[0].excerpt, "");
        assert_eq!(found.notes[1].excerpt, "palavras de b");
    }

    #[test]
    fn an_answer_drawn_from_a_guarded_note_is_held_and_the_rest_stay() {
        let answer = |note: &str| {
            let mut m = qn_core::ChatMessage::assistant(&format!("Resposta de {note} [1]."));
            m.sources = vec![qn_core::ChatSource {
                n: 1,
                note_id: note.into(),
                title: note.into(),
                seq: 0,
            }];
            m.cited = vec![1];
            m
        };
        let mut chat = vec![
            qn_core::ChatMessage::user("pergunta"),
            answer("guardada"),
            answer("aberta"),
        ];
        // Drew on the guarded note only through an earlier answer.
        let mut through = answer("aberta");
        through.inherited = vec!["guardada".into()];
        chat.push(through);
        // Only guessed to have read it, as an old answer is.
        let mut guess = answer("aberta");
        guess.guessed = vec!["guardada".into()];
        chat.push(guess);
        assert_eq!(notes_of(&chat), ["guardada", "aberta"]);
        // Each note's mark is looked up once, though answers name them
        // five times.
        let lookups = std::cell::Cell::new(0);
        let read = |id: &str| {
            lookups.set(lookups.get() + 1);
            Ok(id == "guardada")
        };
        hold_guarded_answers(&mut chat, read).unwrap();
        assert_eq!(lookups.get(), 2);
        assert_eq!(chat[0].text, "pergunta");
        assert!(!chat[0].held);
        assert!(chat[1].held && chat[1].text.is_empty());
        assert!(chat[1].sources.is_empty() && chat[1].cited.is_empty());
        assert!(!chat[2].held);
        assert_eq!(chat[2].text, "Resposta de aberta [1].");
        assert!(chat[3].held && chat[3].text.is_empty() && chat[3].inherited.is_empty());
        assert!(chat[4].held && chat[4].text.is_empty() && chat[4].guessed.is_empty());

        // Nothing guarded: nothing held, and a failed check is an error.
        let mut open = vec![answer("aberta")];
        hold_guarded_answers(&mut open, |_| Ok(false)).unwrap();
        assert!(!open[0].held);
        assert_eq!(open[0].text, "Resposta de aberta [1].");
        let failed = hold_guarded_answers(&mut open, |_| {
            Err(qn_core::CoreError::Invalid("guard unread".into()))
        });
        assert!(failed.is_err());
    }
}
