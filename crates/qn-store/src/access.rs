//! The access diary (phase 20, deliverable 8c; HIPAA 164.312(b), ISO 27001
//! A.8.15, SOC 2 CC7.2): one line for each time a note marked sensitive
//! was opened, exported, shared, unmarked or deleted on this device, and
//! for each time the sensitive notes were opened with the password.
//!
//! Lines are only ever added. The table refuses a change or a removal
//! (two triggers, migration 25), and each line carries a hash of itself
//! chained to the line before it, like the numbered, signed pages of a
//! notary's book: a page rewritten or torn out no longer matches the page
//! after it. The last line's number and hash are also kept apart (in
//! `meta`), so a cut at the end shows too.
//!
//! The diary lives in the vault's encrypted file and never leaves the
//! device. Someone with the vault's password and a database tool could
//! drop the triggers and write a whole new chain: the diary shows a line
//! changed by mistake or by a careless hand, not a forger who rewrites
//! every page after it.

use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::{Result, Store};

/// The `meta` key that keeps the last line's number and hash.
const HEAD_KEY: &str = "access_log_head";

/// One line of the diary, as stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessLine {
    /// Its place in the diary, from 1, with no gaps.
    pub seq: i64,
    /// When it happened, in milliseconds since 1970 (this device's clock).
    pub at: i64,
    /// What was done: a short code the app knows ("open", "export"…).
    pub action: String,
    /// The note or folder it was done to; empty for the drawer itself.
    pub target: String,
    /// Its title then, so a line still says what it was about once the
    /// note is gone.
    pub title: String,
    /// More about it, when there is more ("pdf", "site"…); often empty.
    pub detail: String,
}

/// What checking the diary found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessCheck {
    /// How many lines were checked.
    pub lines: i64,
    /// The first line that does not match the chain (changed, out of
    /// place, or one after a line taken out); `lines + 1` when lines were
    /// cut from the end. None when every line holds.
    pub broken_at: Option<i64>,
}

/// The hash that line `line` gets after the line whose hash is `prev`:
/// every field, each with its length, so no two lines share a text.
fn line_hash(prev: &[u8], line: &AccessLine) -> Vec<u8> {
    let mut h = Sha256::new();
    h.update(b"quark-notes/access-log/v1");
    h.update(prev);
    h.update(line.seq.to_be_bytes());
    h.update(line.at.to_be_bytes());
    for field in [&line.action, &line.target, &line.title, &line.detail] {
        h.update((field.len() as u64).to_be_bytes());
        h.update(field.as_bytes());
    }
    h.finalize().to_vec()
}

/// The hash the first line chains to.
const START: [u8; 32] = [0; 32];

impl Store {
    /// Adds a line to the diary at time `at` and gives it back. The line
    /// and the record of the last line are written together.
    pub fn append_access(
        &self,
        at: i64,
        action: &str,
        target: &str,
        title: &str,
        detail: &str,
    ) -> Result<AccessLine> {
        self.savepoint(|st| {
            let last: Option<(i64, Vec<u8>)> = st
                .conn
                .query_row(
                    "SELECT seq, hash FROM access_log ORDER BY seq DESC LIMIT 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (seq, prev) = match last {
                Some((seq, hash)) => (seq + 1, hash),
                None => (1, START.to_vec()),
            };
            let line = AccessLine {
                seq,
                at,
                action: action.to_owned(),
                target: target.to_owned(),
                title: title.to_owned(),
                detail: detail.to_owned(),
            };
            let hash = line_hash(&prev, &line);
            st.conn.execute(
                "INSERT INTO access_log (seq, at, action, target, title, detail, hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![seq, at, action, target, title, detail, hash],
            )?;
            st.set_meta(HEAD_KEY, &head(seq, &hash))?;
            Ok(line)
        })
    }

    /// Up to `limit` lines of the diary, newest first, from before line
    /// `before` (all of them when it is None).
    pub fn access_lines(&self, before: Option<i64>, limit: u32) -> Result<Vec<AccessLine>> {
        let mut st = self.conn.prepare(
            "SELECT seq, at, action, target, title, detail FROM access_log
             WHERE ?1 IS NULL OR seq < ?1 ORDER BY seq DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![before, limit], line_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Checks every line against the one before it and the last one
    /// against the record kept apart, oldest first, reading one line at a
    /// time.
    pub fn check_access_log(&self) -> Result<AccessCheck> {
        let mut st = self.conn.prepare(
            "SELECT seq, at, action, target, title, detail, hash FROM access_log ORDER BY seq",
        )?;
        let mut rows = st.query([])?;
        let mut prev = START.to_vec();
        let mut lines = 0;
        while let Some(r) = rows.next()? {
            let line = line_of(r)?;
            let hash: Vec<u8> = r.get(6)?;
            lines += 1;
            if line.seq != lines || line_hash(&prev, &line) != hash {
                return Ok(AccessCheck {
                    lines,
                    broken_at: Some(lines),
                });
            }
            prev = hash;
        }
        // No record is kept before the first line: an empty diary with no
        // record holds.
        let kept = self.meta(HEAD_KEY)?;
        let holds = match kept {
            Some(kept) => lines > 0 && kept == head(lines, &prev),
            None => lines == 0,
        };
        Ok(AccessCheck {
            lines,
            broken_at: (!holds).then_some(lines + 1),
        })
    }
}

/// A line read from a row whose first six columns are, in order, `seq`,
/// `at`, `action`, `target`, `title` and `detail`.
fn line_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<AccessLine> {
    Ok(AccessLine {
        seq: r.get(0)?,
        at: r.get(1)?,
        action: r.get(2)?,
        target: r.get(3)?,
        title: r.get(4)?,
        detail: r.get(5)?,
    })
}

/// The record of the last line: its number, then its hash.
fn head(seq: i64, hash: &[u8]) -> Vec<u8> {
    let mut out = seq.to_be_bytes().to_vec();
    out.extend_from_slice(hash);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use qn_crypto::Key32;

    /// A new store in memory, with its diary empty.
    fn store() -> Store {
        Store::open_in_memory(&Key32::random().unwrap()).unwrap()
    }

    /// Writes three lines.
    fn three(s: &Store) {
        s.append_access(10, "drawer", "", "", "").unwrap();
        s.append_access(20, "open", "n1", "Prontuário", "").unwrap();
        s.append_access(30, "export", "n1", "Prontuário", "pdf")
            .unwrap();
    }

    #[test]
    fn lines_are_numbered_listed_newest_first_and_hold() {
        let s = store();
        assert_eq!(
            s.check_access_log().unwrap(),
            AccessCheck {
                lines: 0,
                broken_at: None
            }
        );
        three(&s);
        let all = s.access_lines(None, 10).unwrap();
        assert_eq!(
            all.iter()
                .map(|l| (l.seq, l.action.as_str()))
                .collect::<Vec<_>>(),
            [(3, "export"), (2, "open"), (1, "drawer")]
        );
        assert_eq!(all[0].detail, "pdf");
        let older = s.access_lines(Some(3), 1).unwrap();
        assert_eq!(older.len(), 1);
        assert_eq!(older[0].seq, 2);
        assert_eq!(
            s.check_access_log().unwrap(),
            AccessCheck {
                lines: 3,
                broken_at: None
            }
        );
    }

    #[test]
    fn the_table_refuses_a_change_or_a_removal() {
        let s = store();
        three(&s);
        assert!(
            s.conn
                .execute("UPDATE access_log SET title = 'outro' WHERE seq = 2", [])
                .is_err()
        );
        assert!(
            s.conn
                .execute("DELETE FROM access_log WHERE seq = 3", [])
                .is_err()
        );
        assert_eq!(s.check_access_log().unwrap().broken_at, None);
    }

    /// A diary of three lines whose triggers were dropped (by someone with
    /// a database tool) and `sql` run on it.
    fn tampered(sql: &str) -> Store {
        let s = store();
        three(&s);
        s.conn
            .execute_batch("DROP TRIGGER access_log_no_update; DROP TRIGGER access_log_no_delete;")
            .unwrap();
        s.conn.execute_batch(sql).unwrap();
        s
    }

    /// Past the triggers (dropped by someone with a database tool), a
    /// changed line, a line taken out of the middle and lines cut from the
    /// end all show.
    #[test]
    fn a_line_changed_taken_out_or_cut_from_the_end_shows() {
        let changed = tampered("UPDATE access_log SET title = 'Outra nota' WHERE seq = 2");
        assert_eq!(changed.check_access_log().unwrap().broken_at, Some(2));
        let middle = tampered("DELETE FROM access_log WHERE seq = 2");
        assert_eq!(middle.check_access_log().unwrap().broken_at, Some(2));
        let end = tampered("DELETE FROM access_log WHERE seq = 3");
        assert_eq!(
            end.check_access_log().unwrap(),
            AccessCheck {
                lines: 2,
                broken_at: Some(3)
            }
        );
        // Every line gone, its record kept: the cut shows too.
        let all = tampered("DELETE FROM access_log");
        assert_eq!(all.check_access_log().unwrap().broken_at, Some(1));
    }

    /// The line after one that was rewritten whole, with a hash made the
    /// same way, no longer matches: a forger has to rewrite every page
    /// after it, and the record kept apart.
    #[test]
    fn a_line_rewritten_with_its_own_hash_breaks_the_next() {
        let s = store();
        three(&s);
        s.conn
            .execute_batch("DROP TRIGGER access_log_no_update;")
            .unwrap();
        let prev: Vec<u8> = s
            .conn
            .query_row("SELECT hash FROM access_log WHERE seq = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        let forged = AccessLine {
            seq: 2,
            at: 20,
            action: "open".into(),
            target: "n2".into(),
            title: "Outra".into(),
            detail: String::new(),
        };
        s.conn
            .execute(
                "UPDATE access_log SET target = 'n2', title = 'Outra', hash = ?1 WHERE seq = 2",
                [line_hash(&prev, &forged)],
            )
            .unwrap();
        assert_eq!(s.check_access_log().unwrap().broken_at, Some(3));
    }
}
