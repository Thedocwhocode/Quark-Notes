//! Alerts for retracted articles (phase 15, deliverable 5): the window's
//! side of the Retraction Watch database.
//!
//! Nothing here runs until the person says yes in the window. Then one
//! public file is downloaded ([`qn_ask::retraction_fetch`]), turned into
//! an index by DOI and PMID, and kept in the models folder, outside
//! the vault: it is the same public list for everyone, so it holds nothing
//! of the person's, and it never travels with the vault or through sync.
//! The comparison with the library runs here, on this computer; which
//! works the person cites never leaves it.
//!
//! Like a pharmacist's list of recalled medicines: the pharmacy downloads
//! the whole list and checks its own shelves, instead of phoning the
//! regulator about each box it holds.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use qn_ask::retraction_fetch::{FetchProblem, RetractionFetch};
use qn_cite::{Notice, Retractions};
use serde::Serialize;

use crate::backend::{Backend, CmdResult};
use crate::msg::Msg;

/// The index's file name, inside [`Backend::retraction_dir`].
const INDEX_FILE: &str = "retraction-watch.json";

/// What the app holds of the database, and the download under way.
#[derive(Default)]
pub struct RetractionState {
    /// The index read from disk: `None` until the first look, then
    /// `Some(None)` when there is none (or it could not be read).
    cache: Option<Option<Arc<Retractions>>>,
    /// The bytes read so far and the file's size, while downloading.
    downloading: Option<(u64, Option<u64>)>,
    /// The number of the latest download: a download stopped by Cancel may
    /// still be waiting on the network, and must not touch the state of
    /// one started after it.
    seq: u64,
    stop: Arc<AtomicBool>,
    /// Why the last download, or the last reading of the saved index,
    /// failed; cleared by the next download.
    error: Option<Msg>,
    /// For tests: where the file comes from, and the fewest notices that
    /// count as the database.
    source: Option<(String, usize)>,
}

/// The saved database, as the window shows it.
#[derive(Debug, Serialize)]
pub struct RetractionBase {
    /// The day it was downloaded ("2026-12-11").
    pub fetched: String,
    /// How many notices it holds.
    pub notices: usize,
}

/// A download under way.
#[derive(Debug, Serialize)]
pub struct RetractionProgress {
    pub done: u64,
    pub total: Option<u64>,
}

/// What the window needs to draw the retraction part of the checker.
#[derive(Debug, Serialize)]
pub struct RetractionStatus {
    pub base: Option<RetractionBase>,
    pub downloading: Option<RetractionProgress>,
    pub error: Option<Msg>,
}

/// What the window says for each way the download can fail.
fn problem(p: FetchProblem) -> Option<Msg> {
    match p {
        FetchProblem::Cancelled => None,
        FetchProblem::Unreachable => Some(Msg::new("retraction_unreachable")),
        FetchProblem::TooBig => Some(Msg::new("retraction_too_big")),
        // What was wrong is in the core's words; the person only needs to
        // know the file was not the database, and that the old one stays.
        FetchProblem::Unreadable(_) => Some(Msg::new("retraction_unreadable")),
    }
}

/// Whether `s` has the shape of a day ("2026-12-11"); the index checks
/// that the day exists.
fn day_shaped(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

impl Backend {
    /// The retraction state behind its lock; a panic elsewhere never
    /// poisons it for good.
    fn retraction_state(&self) -> std::sync::MutexGuard<'_, RetractionState> {
        self.retraction
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// For tests: download from `url` (a server on this computer), and
    /// take a file with at least `min_notices` notices as the database.
    pub fn use_retraction_source(&self, url: &str, min_notices: usize) {
        self.retraction_state().source = Some((url.to_owned(), min_notices));
    }

    /// The index's folder, in the models folder: like a model, it is
    /// public data the app downloads, kept outside the vault.
    fn retraction_dir(&self) -> PathBuf {
        self.models_root().join("retratacoes")
    }

    /// The saved index, read from disk on the first call. `None` when the
    /// person has not downloaded it, or the saved copy cannot be read (the
    /// status then says so, and a new download replaces it).
    pub(crate) fn retractions(&self) -> Option<Arc<Retractions>> {
        let mut st = self.retraction_state();
        if let Some(cached) = &st.cache {
            return cached.clone();
        }
        let path = self.retraction_dir().join(INDEX_FILE);
        let loaded = match std::fs::read_to_string(&path) {
            Ok(text) => match Retractions::from_json(&text) {
                Ok(db) => Some(Arc::new(db)),
                Err(_) => {
                    st.error = Some(Msg::new("retraction_saved_unreadable"));
                    None
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => {
                st.error = Some(Msg::new("retraction_saved_unreadable"));
                None
            }
        };
        st.cache = Some(loaded.clone());
        loaded
    }

    /// The saved database's day and size, the download under way and the
    /// last failure.
    pub fn retraction_status(&self) -> RetractionStatus {
        let base = self.retractions().map(|db| RetractionBase {
            fetched: db.fetched().to_owned(),
            notices: db.len(),
        });
        let st = self.retraction_state();
        RetractionStatus {
            base,
            downloading: st
                .downloading
                .map(|(done, total)| RetractionProgress { done, total }),
            error: st.error.clone(),
        }
    }

    /// Downloads the database in the background (after the person's yes in
    /// the window) and keeps its index; `today` is the person's day, kept
    /// as the day it was downloaded.
    pub fn retraction_download(self: &Arc<Self>, today: &str) -> CmdResult<()> {
        if !day_shaped(today) {
            return Err(Msg::new("invalid_input").with("detail", "today"));
        }
        let (stop, source, seq) = {
            let mut st = self.retraction_state();
            if st.downloading.is_some() {
                return Err(Msg::new("retraction_already_downloading"));
            }
            st.downloading = Some((0, None));
            st.error = None;
            st.seq += 1;
            st.stop = Arc::new(AtomicBool::new(false));
            (Arc::clone(&st.stop), st.source.clone(), st.seq)
        };
        let fetch = match source {
            Some((url, min)) => RetractionFetch::at(&url, false).accepting(min, 1 << 30),
            None => RetractionFetch::new(),
        };
        let b = Arc::clone(self);
        let today = today.to_owned();
        std::thread::spawn(move || {
            let got = fetch.fetch(
                &today,
                |done, total| {
                    let mut st = b.retraction_state();
                    if st.seq == seq && st.downloading.is_some() {
                        st.downloading = Some((done, total));
                    }
                },
                || !stop.load(Ordering::Relaxed),
            );
            let error = match got {
                Ok(db) => b.retraction_place(db, &stop).err(),
                Err(p) => problem(p),
            };
            // A stopped download reports nothing: the person asked for it.
            let mut st = b.retraction_state();
            if st.seq == seq && !stop.load(Ordering::Relaxed) {
                st.error = error;
                st.downloading = None;
            }
        });
        Ok(())
    }

    /// Saves the new index in place of the old one and starts using it.
    /// Done under the state lock, which Cancel and Forget also take: a
    /// cancel that lands first keeps the old index.
    fn retraction_place(&self, db: Retractions, stop: &AtomicBool) -> Result<(), Msg> {
        let dir = self.retraction_dir();
        let json = db.to_json();
        let mut st = self.retraction_state();
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let saved = std::fs::create_dir_all(&dir).and_then(|()| {
            // Written beside, then renamed over, so a crash never leaves
            // half an index where the whole one was.
            let tmp = dir.join(format!("{INDEX_FILE}.tmp"));
            std::fs::write(&tmp, json.as_bytes())?;
            std::fs::rename(&tmp, dir.join(INDEX_FILE))
        });
        if let Err(e) = saved {
            return Err(Msg::new("retraction_save_failed").with("detail", e.to_string()));
        }
        st.cache = Some(Some(Arc::new(db)));
        Ok(())
    }

    /// Stops the download; the index the app had stays. The window sees
    /// it stopped at once, even if the connection takes a while to let go,
    /// and may start another.
    pub fn retraction_cancel(&self) {
        let mut st = self.retraction_state();
        st.stop.store(true, Ordering::Relaxed);
        st.downloading = None;
    }

    /// Deletes the saved index (and stops a download under way): the
    /// checker stops flagging retractions until the person downloads it
    /// again.
    pub fn retraction_forget(&self) -> CmdResult<()> {
        let mut st = self.retraction_state();
        st.stop.store(true, Ordering::Relaxed);
        st.downloading = None;
        let path = self.retraction_dir().join(INDEX_FILE);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(Msg::new("retraction_save_failed").with("detail", e.to_string()));
            }
        }
        st.cache = Some(None);
        st.error = None;
        Ok(())
    }

    /// The notices the saved database has about the reference in `note`,
    /// for its card; empty when it has none or there is no database.
    pub fn retraction_notices(&self, note: &str) -> CmdResult<Vec<Notice>> {
        let Some(db) = self.retractions() else {
            return Ok(Vec::new());
        };
        let r = self.with(|ws| ws.reference(note))?;
        Ok(
            r.map(|r| db.for_reference(&r).into_iter().cloned().collect())
                .unwrap_or_default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_day_is_taken_as_today() {
        assert!(day_shaped("2026-12-11"));
        for bad in ["2026-1-11", "2026/12/11", "", "2026-12-1a", "20261211xx"] {
            assert!(!day_shaped(bad), "{bad}");
        }
    }
}
