//! The access diary of the sensitive notes (phase 20, deliverable 8c;
//! HIPAA 164.312(b), ISO 27001 A.8.15, SOC 2 CC7.2, GDPR art. 5(2)).
//!
//! The app writes a line each time a note marked sensitive is opened,
//! exported, shared, unmarked or deleted on this device, and each time the
//! sensitive notes are opened with the password; the store keeps the lines
//! chained by hash, only ever added (see `qn_store`'s `access` module).
//! Like the sign-in book at a records room: who came in is written as they
//! come, never rubbed out, and a torn page shows.

use qn_store::{AccessCheck, AccessLine};

use crate::{Result, Workspace, now_ms};

/// What was done, as the diary writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessAction {
    /// The sensitive notes were opened with the password.
    Drawer,
    /// A sensitive note's content was opened (the first time since the
    /// drawer opened).
    Open,
    /// A sensitive note, or the sensitive parts of a note, written out.
    Export,
    /// A sensitive note shared with someone.
    Share,
    /// A protection taken off: a note's or folder's mark, or a note moved
    /// out of a marked folder.
    Unmark,
    /// A sensitive note moved to the trash.
    Trash,
    /// A sensitive note deleted for good.
    Erase,
}

impl AccessAction {
    /// Its code in the diary.
    pub fn code(self) -> &'static str {
        match self {
            Self::Drawer => "drawer",
            Self::Open => "open",
            Self::Export => "export",
            Self::Share => "share",
            Self::Unmark => "unmark",
            Self::Trash => "trash",
            Self::Erase => "erase",
        }
    }
}

impl Workspace {
    /// Writes a line for `action` on note or folder `target` (empty for
    /// none), with its title as it is now and `detail`, at this moment.
    pub fn log_access(
        &mut self,
        action: AccessAction,
        target: &str,
        detail: &str,
    ) -> Result<AccessLine> {
        let title = self.access_title(target)?;
        Ok(self
            .store
            .append_access(now_ms(), action.code(), target, &title, detail)?)
    }

    /// The title a line about `target` keeps: the note's, else the
    /// folder's name, else nothing (none named, or gone already).
    fn access_title(&self, target: &str) -> Result<String> {
        if target.is_empty() {
            return Ok(String::new());
        }
        if let Ok(note) = self.store.note(target) {
            return Ok(note.title);
        }
        Ok(self
            .store
            .folders()?
            .into_iter()
            .find(|f| f.id == target)
            .map(|f| f.name)
            .unwrap_or_default())
    }

    /// Up to `limit` lines of the diary, newest first, from before line
    /// `before`.
    pub fn access_log(&self, before: Option<i64>, limit: u32) -> Result<Vec<AccessLine>> {
        Ok(self.store.access_lines(before, limit)?)
    }

    /// Checks the whole diary's chain.
    pub fn access_log_check(&self) -> Result<AccessCheck> {
        Ok(self.store.check_access_log()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KdfParams, NoteKind};

    /// The diary keeps a note's title as it was, and outlives the note;
    /// a folder's line keeps its name.
    #[test]
    fn a_line_keeps_the_title_of_its_note_or_folder() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, _) =
            Workspace::create(d.path(), "senha-de-teste-longa", KdfParams::insecure_fast())
                .unwrap();
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.set_note_text(&n.id, "Prontuário\ncorpo").unwrap();
        let f = w.create_folder("Pacientes", None).unwrap();
        w.log_access(AccessAction::Drawer, "", "").unwrap();
        w.log_access(AccessAction::Open, &n.id, "").unwrap();
        w.log_access(AccessAction::Unmark, &f.id, "").unwrap();
        w.trash_note(&n.id).unwrap();
        w.purge_note(&n.id).unwrap();
        w.log_access(AccessAction::Erase, &n.id, "").unwrap();
        let lines = w.access_log(None, 10).unwrap();
        let seen: Vec<(&str, &str)> = lines
            .iter()
            .map(|l| (l.action.as_str(), l.title.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                ("erase", ""),
                ("unmark", "Pacientes"),
                ("open", "Prontuário"),
                ("drawer", "")
            ]
        );
        assert_eq!(w.access_log_check().unwrap().broken_at, None);
        // Kept when the vault opens again.
        drop(w);
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert_eq!(w.access_log(None, 10).unwrap().len(), 4);
        assert_eq!(w.access_log_check().unwrap().lines, 4);
    }
}
