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

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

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
    /// The index read from disk, and the file's modification time and size
    /// when it was read: `None` until the first look. The file is looked at
    /// again on each use, so a copy deleted or replaced by another window
    /// (vaults side by side share the models folder) is never used stale.
    cache: Option<Cached>,
    /// Goes up each time the index in use changes (a download placed, the
    /// file deleted or replaced), so the window can redo a check even when
    /// the day stays the same.
    revision: u64,
    /// The bytes read so far and the file's size, while downloading.
    downloading: Option<(u64, Option<u64>)>,
    /// The number of the latest download: a download stopped by Cancel may
    /// still be waiting on the network, and must not touch the state of
    /// one started after it.
    seq: u64,
    stop: Arc<AtomicBool>,
    /// Why the last download failed; cleared by the next download.
    error: Option<Msg>,
    /// Why the saved index could not be read; cleared only when a good
    /// index takes its place, it is deleted, or it reads well again.
    saved_error: Option<Msg>,
    /// For tests: where the file comes from, and the fewest notices that
    /// count as the database.
    source: Option<(String, usize)>,
}

/// The index as last read, with the file's signature at that time.
struct Cached {
    index: Option<Arc<Retractions>>,
    signature: Option<(SystemTime, u64)>,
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
    /// Changes whenever the index in use changes; see `RetractionState`.
    pub revision: u64,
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

/// A temporary file of its own for one download's index, made with
/// `create_new`, so no other download (in this window or another one using
/// the same folder) can be writing to it: each window counts downloads
/// from 1, so the count alone could repeat.
fn exclusive_tmp(dir: &Path, seq: u64) -> std::io::Result<(PathBuf, std::fs::File)> {
    let pid = std::process::id();
    for n in 0..1000 {
        let path = dir.join(format!("{INDEX_FILE}.{pid}.{seq}.{n}.tmp"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free temporary name"))
}

/// The file's modification time and size; `None` when there is no file.
fn signature(path: &Path) -> std::io::Result<Option<(SystemTime, u64)>> {
    match std::fs::metadata(path) {
        Ok(m) => Ok(Some((m.modified()?, m.len()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl RetractionState {
    /// Puts `index` in use (none after a delete), counting the change.
    fn set(&mut self, index: Option<Arc<Retractions>>, signature: Option<(SystemTime, u64)>) {
        let same = self
            .cache
            .as_ref()
            .is_some_and(|c| match (&c.index, &index) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            });
        if !same {
            self.revision += 1;
        }
        self.cache = Some(Cached { index, signature });
    }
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

    /// The saved index, read again from disk when the file changed since
    /// the last look (or on the first one). `None` when there is no file,
    /// or it cannot be read (the status then says so, and a new download
    /// replaces it). Called with the state's lock held.
    fn loaded(&self, st: &mut RetractionState) -> Option<Arc<Retractions>> {
        let path = self.retraction_dir().join(INDEX_FILE);
        let sig = match signature(&path) {
            Ok(sig) => sig,
            Err(_) => {
                st.saved_error = Some(Msg::new("retraction_saved_unreadable"));
                return st.cache.as_ref().and_then(|c| c.index.clone());
            }
        };
        if let Some(c) = &st.cache
            && c.signature == sig
        {
            return c.index.clone();
        }
        let index = match sig {
            None => {
                st.saved_error = None;
                None
            }
            Some(_) => match std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| Retractions::from_json(&text).ok())
            {
                Some(db) => {
                    st.saved_error = None;
                    Some(Arc::new(db))
                }
                None => {
                    st.saved_error = Some(Msg::new("retraction_saved_unreadable"));
                    None
                }
            },
        };
        st.set(index.clone(), sig);
        index
    }

    /// The saved index (see [`Backend::loaded`]) and the revision it
    /// belongs to, read together so a check can say which database it used.
    pub(crate) fn retractions(&self) -> (Option<Arc<Retractions>>, u64) {
        let mut st = self.retraction_state();
        let index = self.loaded(&mut st);
        (index, st.revision)
    }

    /// The saved database's day and size, the download under way and the
    /// last failure, read in one go so they always agree.
    pub fn retraction_status(&self) -> RetractionStatus {
        let mut st = self.retraction_state();
        let base = self.loaded(&mut st).map(|db| RetractionBase {
            fetched: db.fetched().to_owned(),
            notices: db.len(),
        });
        RetractionStatus {
            base,
            revision: st.revision,
            downloading: st
                .downloading
                .map(|(done, total)| RetractionProgress { done, total }),
            error: st.error.clone().or_else(|| st.saved_error.clone()),
        }
    }

    /// Downloads the database in the background (after the person's yes in
    /// the window) and keeps its index; `today` is the person's day, kept
    /// as the day it was downloaded.
    pub fn retraction_download(self: &Arc<Self>, today: &str) -> CmdResult<()> {
        if !Retractions::is_day(today) {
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
                Ok(db) => b.retraction_place(db, &stop, seq).err(),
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
    /// The file is written beside the old one without the lock, so a
    /// Cancel (or Forget) never waits on the disk; the rename and the
    /// switch happen under the lock, after one last look at `stop`. A
    /// Cancel that takes the lock first keeps the old index; one that comes
    /// while the lock is held for the rename finds the download already
    /// finished, and the new index stays (as if it had come a moment later).
    fn retraction_place(&self, db: Retractions, stop: &AtomicBool, seq: u64) -> Result<(), Msg> {
        let dir = self.retraction_dir();
        let path = dir.join(INDEX_FILE);
        let save_failed =
            |e: std::io::Error| Msg::new("retraction_save_failed").with("detail", e.to_string());
        std::fs::create_dir_all(&dir).map_err(save_failed)?;
        let (tmp, mut file) = exclusive_tmp(&dir, seq).map_err(save_failed)?;
        let failed = |e: std::io::Error| {
            let _ = std::fs::remove_file(&tmp);
            save_failed(e)
        };
        file.write_all(db.to_json().as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(failed)?;
        drop(file);
        let mut st = self.retraction_state();
        if stop.load(Ordering::Relaxed) {
            let _ = std::fs::remove_file(&tmp);
            return Ok(());
        }
        // The signature is the written file's, taken before the rename
        // (which keeps it): if another window deletes or replaces the file
        // right after, the next look sees a different one and reads again,
        // instead of keeping this index for a file that is gone.
        let sig = signature(&tmp).map_err(failed)?;
        // Renamed over the old one, so a crash never leaves half an index
        // where the whole one was.
        std::fs::rename(&tmp, &path).map_err(failed)?;
        st.saved_error = None;
        st.set(Some(Arc::new(db)), sig);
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
        st.set(None, None);
        st.error = None;
        st.saved_error = None;
        Ok(())
    }

    /// The notices the saved database has about the reference in `note`,
    /// for its card; empty when it has none or there is no database. A
    /// guarded note's card is read only with the drawer open, so is this.
    pub fn retraction_notices(&self, note: &str) -> CmdResult<Vec<Notice>> {
        let (Some(db), _) = self.retractions() else {
            return Ok(Vec::new());
        };
        let r = self.with_note(note, |ws| ws.reference(note))?;
        Ok(
            r.map(|r| db.for_reference(&r).into_iter().cloned().collect())
                .unwrap_or_default(),
        )
    }
}
