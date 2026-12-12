//! Downloading the list of retracted articles (phase 15, deliverable 5),
//! only when the person says yes.
//!
//! The Retraction Watch database is one public CSV file that Crossref
//! publishes on GitLab and updates every working day. The app asks for the
//! whole file, the same for everyone, and compares it with the library on
//! the device: no DOI, no title, no account and no e-mail address goes
//! out, only a plain request for the file with the app's name and version
//! as the user agent. Anyone watching sees that someone downloaded the
//! list, never which articles they cite.
//!
//! The body is read as it arrives, straight into
//! [`qn_cite::Retractions::read_csv`], so the 70 MB file never lands on
//! the disk; only the index the app keeps does, and that is the caller's
//! job. Cancel, a connection that goes silent, a file larger than any
//! real one, or one that reads as almost empty all stop the download
//! and keep the index the app had.

use std::io::Read;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use qn_cite::{RetractionError, Retractions};

use crate::model::{STALL_LIMIT, read_in_background};

/// Where Crossref publishes the file.
pub const RETRACTION_WATCH_URL: &str = "https://gitlab.com/crossref/retraction-watch-data/-/raw/main/retraction_watch.csv?ref_type=heads&inline=false";
/// The largest file read: the real one is about 70 MB.
const MAX_BYTES: u64 = 512 << 20;
/// Fewer notices than this means the file was not the database (an error
/// page, a truncated copy): it never replaces the index the app has. The
/// real file has tens of thousands.
const MIN_NOTICES: usize = 1_000;

/// Why the download brought nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchProblem {
    /// No answer, or the connection was cut or went silent.
    Unreachable,
    /// An answer, but not the database (its format changed, or it holds
    /// almost nothing); says what was wrong.
    Unreadable(String),
    /// Larger than any real copy of the file.
    TooBig,
    /// The person pressed Cancel.
    Cancelled,
}

/// The HTTP client and where it asks.
pub struct RetractionFetch {
    agent: ureq::Agent,
    url: String,
    min_notices: usize,
    max_bytes: u64,
}

impl Default for RetractionFetch {
    fn default() -> Self {
        Self::new()
    }
}

impl RetractionFetch {
    /// The real file, over HTTPS only.
    pub fn new() -> Self {
        Self::at(RETRACTION_WATCH_URL, true)
    }

    /// For tests: the file at another address (a server on this machine,
    /// so `https_only` is false and no proxy is used).
    #[doc(hidden)]
    pub fn at(url: &str, https_only: bool) -> Self {
        let mut config = ureq::Agent::config_builder()
            .https_only(https_only)
            // The request carries nothing of the person's, so a redirect
            // (GitLab moving the file to its storage) may be followed.
            .max_redirects(5)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(STALL_LIMIT))
            // A read that waits this long ends the reading thread, so it
            // never outlives a Cancel on a dead socket.
            .timeout_per_read(Some(STALL_LIMIT))
            .user_agent(concat!("QuarkNotes/", env!("CARGO_PKG_VERSION")));
        if !https_only {
            config = config.proxy(None);
        }
        Self {
            agent: config.build().into(),
            url: url.to_owned(),
            min_notices: MIN_NOTICES,
            max_bytes: MAX_BYTES,
        }
    }

    /// For tests: a smaller file counts as the database, and a file over
    /// `max_bytes` is refused.
    #[doc(hidden)]
    pub fn accepting(mut self, min_notices: usize, max_bytes: u64) -> Self {
        self.min_notices = min_notices;
        self.max_bytes = max_bytes;
        self
    }

    /// Downloads and reads the database. `fetched` is today's date
    /// ("2026-12-11"), kept with the index; `progress` gets the bytes read
    /// and the file's size when the server gives it; `keep_going` turning
    /// false stops the download.
    pub fn fetch(
        &self,
        fetched: &str,
        progress: impl FnMut(u64, Option<u64>),
        keep_going: impl Fn() -> bool,
    ) -> Result<Retractions, FetchProblem> {
        // A Cancel that came before the start sends nothing at all.
        if !keep_going() {
            return Err(FetchProblem::Cancelled);
        }
        let resp = self.agent.get(&self.url).call();
        // Cancel is looked at before the answer, so a request that failed
        // after the person cancelled reports the cancel, not the failure.
        if !keep_going() {
            return Err(FetchProblem::Cancelled);
        }
        let resp = resp.map_err(|e| match e {
            ureq::Error::StatusCode(_) => FetchProblem::Unreadable("resposta de erro".into()),
            _ => FetchProblem::Unreachable,
        })?;
        // Only the whole file will do: a "206 Partial Content" holding the
        // first rows would pass every other check.
        if resp.status().as_u16() != 200 {
            return Err(FetchProblem::Unreadable(format!(
                "resposta {}",
                resp.status().as_u16()
            )));
        }
        let total = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok());
        if total.is_some_and(|n| n > self.max_bytes) {
            return Err(FetchProblem::TooBig);
        }
        // The body's own size cap is ours, not ureq's 10 MB; one byte more
        // so a body over the cap is seen as such, not cut to fit.
        let body = resp
            .into_body()
            .into_with_config()
            .limit(self.max_bytes + 1)
            .reader();
        let mut incoming = Incoming {
            chunks: read_in_background(body),
            buf: Vec::new(),
            pos: 0,
            done: 0,
            total,
            max_bytes: self.max_bytes,
            last_byte: Instant::now(),
            progress,
            keep_going: &keep_going,
            stop: None,
        };
        let read = Retractions::read_csv(&mut incoming, fetched);
        if let Some(stop) = incoming.stop {
            return Err(stop);
        }
        let index = read.map_err(|e| match e {
            RetractionError::Read(_) => FetchProblem::Unreachable,
            other => FetchProblem::Unreadable(other.to_string()),
        })?;
        // A body that ended before its announced size was cut.
        if total.is_some_and(|n| incoming.done < n) {
            return Err(FetchProblem::Unreachable);
        }
        if index.len() < self.min_notices {
            return Err(FetchProblem::Unreadable(format!(
                "só {} avisos no arquivo",
                index.len()
            )));
        }
        // A Cancel during the last piece still wins.
        if !keep_going() {
            return Err(FetchProblem::Cancelled);
        }
        Ok(index)
    }
}

/// The body as it arrives, as a reader: each read waits for the next
/// piece, while checking for Cancel, silence and the size cap. Why it
/// stopped, when it stopped on its own, is kept in `stop`.
struct Incoming<P, K> {
    chunks: Receiver<std::io::Result<Vec<u8>>>,
    buf: Vec<u8>,
    pos: usize,
    done: u64,
    total: Option<u64>,
    max_bytes: u64,
    last_byte: Instant,
    progress: P,
    keep_going: K,
    stop: Option<FetchProblem>,
}

impl<P: FnMut(u64, Option<u64>), K: Fn() -> bool> Incoming<P, K> {
    /// Stops the read for `why`, kept for the caller.
    fn halt(&mut self, why: FetchProblem) -> std::io::Error {
        self.stop = Some(why);
        std::io::Error::other("download stopped")
    }
}

impl<P: FnMut(u64, Option<u64>), K: Fn() -> bool> Read for Incoming<P, K> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if !(self.keep_going)() {
                return Err(self.halt(FetchProblem::Cancelled));
            }
            if self.pos < self.buf.len() {
                let n = out.len().min(self.buf.len() - self.pos);
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            match self.chunks.recv_timeout(Duration::from_millis(250)) {
                Ok(Ok(chunk)) => {
                    self.done += chunk.len() as u64;
                    if self.done > self.max_bytes {
                        return Err(self.halt(FetchProblem::TooBig));
                    }
                    self.last_byte = Instant::now();
                    (self.progress)(self.done, self.total);
                    self.buf = chunk;
                    self.pos = 0;
                }
                Ok(Err(_)) => return Err(self.halt(FetchProblem::Unreachable)),
                Err(RecvTimeoutError::Timeout) => {
                    if self.last_byte.elapsed() > STALL_LIMIT {
                        return Err(self.halt(FetchProblem::Unreachable));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    if !(self.keep_going)() {
                        return Err(self.halt(FetchProblem::Cancelled));
                    }
                    return Ok(0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    use std::sync::atomic::{AtomicBool, Ordering};

    const HEADER: &str = "Record ID,Title,RetractionDate,RetractionDOI,OriginalPaperDOI,OriginalPaperPubMedID,RetractionNature,Reason\n";

    /// A database of `n` invented retractions.
    fn csv(n: usize) -> String {
        let mut s = HEADER.to_owned();
        for i in 0..n {
            let _ = writeln!(
                s,
                "{i},Artigo {i},1/2/2024 0:00,,10.5555/rw.{i},,Retraction,+Fake Peer Review;"
            );
        }
        s
    }

    fn ok(body: String) -> (String, String) {
        ("HTTP/1.1 200 OK\r\nContent-Type: text/csv".into(), body)
    }

    fn fetch_from(replies: Vec<(String, String)>) -> (RetractionFetch, Receiver<String>) {
        let (base, asked) = crate::test_support::serve_http(replies, Duration::ZERO, "");
        let f = RetractionFetch::at(&format!("{base}/retraction_watch.csv"), false)
            .accepting(3, 1 << 20);
        (f, asked)
    }

    #[test]
    fn reads_the_file_and_sends_nothing_of_the_person() {
        let (f, asked) = fetch_from(vec![ok(csv(5))]);
        let mut seen = Vec::new();
        let idx = f
            .fetch(
                "2026-12-11",
                |done, total| seen.push((done, total)),
                || true,
            )
            .unwrap();
        assert_eq!(idx.len(), 5);
        assert_eq!(idx.fetched(), "2026-12-11");
        let request = asked.recv().unwrap();
        // A plain GET for the file, with the app's name and nothing else
        // of the person's.
        assert!(
            request.starts_with("GET /retraction_watch.csv HTTP/1.1"),
            "{request}"
        );
        assert!(request.contains("QuarkNotes/"), "{request}");
        assert!(
            !request.to_ascii_lowercase().contains("cookie"),
            "{request}"
        );
        let size = csv(5).len() as u64;
        assert_eq!(seen.last(), Some(&(size, Some(size))));
    }

    #[test]
    fn an_almost_empty_or_strange_file_is_refused() {
        let replies = [
            ok(csv(2)),
            ok("<html>erro</html>".into()),
            ("HTTP/1.1 404 Not Found".into(), String::new()),
            // Part of the file, however well formed, is not the database.
            (
                "HTTP/1.1 206 Partial Content\r\nContent-Type: text/csv".into(),
                csv(5),
            ),
        ];
        for reply in replies {
            let (f, _) = fetch_from(vec![reply]);
            assert!(matches!(
                f.fetch("2026-12-11", |_, _| {}, || true),
                Err(FetchProblem::Unreadable(_))
            ));
        }
    }

    #[test]
    fn cancel_stops_the_download() {
        let (f, _) = fetch_from(vec![ok(csv(50))]);
        let stop = AtomicBool::new(false);
        let got = f.fetch(
            "2026-12-11",
            |_, _| stop.store(true, Ordering::SeqCst),
            || !stop.load(Ordering::SeqCst),
        );
        assert_eq!(got.unwrap_err(), FetchProblem::Cancelled);
        // A Cancel before the start sends no request.
        let (f, asked) = fetch_from(vec![ok(csv(5))]);
        assert_eq!(
            f.fetch("2026-12-11", |_, _| {}, || false).unwrap_err(),
            FetchProblem::Cancelled
        );
        assert!(asked.recv_timeout(Duration::from_millis(300)).is_err());
    }

    #[test]
    fn a_size_past_the_cap_or_a_dead_server_brings_nothing() {
        let (base, _) = crate::test_support::serve_http(vec![ok(csv(50))], Duration::ZERO, "");
        let f = RetractionFetch::at(&format!("{base}/f.csv"), false).accepting(3, 100);
        assert_eq!(
            f.fetch("2026-12-11", |_, _| {}, || true).unwrap_err(),
            FetchProblem::TooBig
        );
        let f = RetractionFetch::at(&crate::test_support::dead_address(), false);
        assert_eq!(
            f.fetch("2026-12-11", |_, _| {}, || true).unwrap_err(),
            FetchProblem::Unreachable
        );
        // Cancelled while the request was out, which then failed: the
        // cancel is what is reported.
        let asked = AtomicBool::new(false);
        assert_eq!(
            f.fetch(
                "2026-12-11",
                |_, _| {},
                || !asked.swap(true, Ordering::SeqCst)
            )
            .unwrap_err(),
            FetchProblem::Cancelled
        );
    }
}
