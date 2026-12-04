//! Reading an article's first pages with the person's own GROBID server.
//!
//! GROBID (Apache-2.0) is the optional third layer of an article's record:
//! a server the person runs (most often on this computer) and names in the
//! app ([`qn_core::GrobidServer`]). When they press the button, this
//! module sends it one file: a copy of the PDF's first pages
//! ([`qn_cite::first_pages_pdf`]), not the article, and nothing else of the
//! vault. It asks for the header only, in BibTeX, which
//! [`qn_cite::from_bibtex`] already reads.
//!
//! GROBID can complete what it reads by asking Crossref itself
//! ("consolidation", on by default). That would send what the person reads
//! to a third party without their say, so every request turns it off:
//! a lookup in Crossref is the app's own button, asked about every time.
//!
//! The reply is a reader's opinion, not a source: the caller holds it to
//! the pages with [`crate::metadata::ground`] before anything is kept.
//! Like the DOI lookup, it reuses the `ureq` client that downloads the
//! models, so it adds no crate to the build.

use std::time::Duration;

use qn_cite::Reference;
use qn_core::GrobidServer;

/// The longest wait for one reading: GROBID reads two pages in a few
/// seconds, but its first request after starting loads its models.
const TIMEOUT: Duration = Duration::from_secs(90);
/// The largest reply read. A header in BibTeX is a few kilobytes.
const MAX_BYTES: u64 = 1 << 20;
/// The service that reads an article's header.
const HEADER: &str = "/api/processHeaderDocument";

/// Why a reading brought nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrobidProblem {
    /// No answer: the server is not running, or not at that address.
    Unreachable,
    /// The server is busy with other files; try again in a moment.
    Busy,
    /// The server read the pages and found no header in them.
    Nothing,
    /// An answer, but not one the record can take (an error, a redirect,
    /// a reply too large or that is not BibTeX).
    Unreadable,
}

/// The HTTP client and the server it sends to.
pub struct Grobid {
    agent: ureq::Agent,
    url: String,
    timeout: Duration,
}

impl Grobid {
    /// A client for this GROBID server: plain HTTP and no proxy only for one on this
    /// computer, no redirects, and BibTeX asked for.
    pub fn new(server: &GrobidServer) -> Self {
        let mut config = ureq::Agent::config_builder()
            // Only this computer may be reached over plain http (the
            // address was checked when it was kept; checked again here).
            .https_only(!server.local)
            .http_status_as_error(false)
            // A redirect would carry the pages to another address.
            .max_redirects(0)
            .user_agent(concat!("QuarkNotes/", env!("CARGO_PKG_VERSION")))
            .accept("application/x-bibtex");
        if server.local {
            // The pages stay on this computer: no proxy in between.
            config = config.proxy(None);
        }
        Self {
            agent: config.build().into(),
            url: format!("{}{HEADER}", server.base),
            timeout: TIMEOUT,
        }
    }

    /// For tests: a shorter wait.
    #[doc(hidden)]
    pub fn within(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// What the server reads in `pdf`'s header.
    pub fn header(&self, pdf: &[u8]) -> Result<Reference, GrobidProblem> {
        let boundary = boundary(pdf).ok_or(GrobidProblem::Unreachable)?;
        let body = form(&boundary, pdf);
        let mut resp = self
            .agent
            .post(&self.url)
            .config()
            .timeout_global(Some(self.timeout))
            .build()
            .header(
                "Content-Type",
                &format!("multipart/form-data; boundary={boundary}"),
            )
            .send(&body[..])
            .map_err(|_| GrobidProblem::Unreachable)?;
        match resp.status().as_u16() {
            200 => {}
            204 => return Err(GrobidProblem::Nothing),
            429 | 503 => return Err(GrobidProblem::Busy),
            _ => return Err(GrobidProblem::Unreadable),
        }
        // The global timeout above bounds the body too.
        let text = resp
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_string()
            .map_err(|_| GrobidProblem::Unreadable)?;
        if text.trim().is_empty() {
            return Err(GrobidProblem::Nothing);
        }
        let refs = qn_cite::from_bibtex(&text).map_err(|_| GrobidProblem::Unreadable)?;
        refs.into_iter().next().ok_or(GrobidProblem::Nothing)
    }
}

/// A random boundary that does not occur in `pdf` (a few tries; a clash
/// is about as likely as guessing a 128-bit key).
fn boundary(pdf: &[u8]) -> Option<String> {
    for _ in 0..4 {
        let mut raw = [0u8; 16];
        getrandom::fill(&mut raw).ok()?;
        let b: String = raw.iter().map(|x| format!("{x:02x}")).collect();
        let b = format!("QuarkNotes{b}");
        if !pdf.windows(b.len()).any(|w| w == b.as_bytes()) {
            return Some(b);
        }
    }
    None
}

/// The form GROBID reads: the file under `input`, consolidation off, and
/// no raw affiliation or copyright strings in the answer.
fn form(boundary: &str, pdf: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pdf.len() + 1024);
    for (name, value) in [
        ("consolidateHeader", "0"),
        ("includeRawAffiliations", "0"),
        ("includeRawCopyrights", "0"),
    ] {
        out.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    out.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"input\"; filename=\"article.pdf\"\r\nContent-Type: application/pdf\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(pdf);
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};
    use std::thread;
    use std::time::Instant;

    /// A server on this machine that answers one request with `head` and
    /// `body`, and hands back the whole request it read.
    fn serve(head: &str, body: &str) -> (GrobidServer, Receiver<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = channel();
        let (head, body) = (head.to_owned(), body.to_owned());
        thread::spawn(move || {
            let Ok((mut c, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(c.try_clone().unwrap());
            let mut request = Vec::new();
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap_or(0);
                }
                request.extend_from_slice(line.as_bytes());
                if line == "\r\n" {
                    break;
                }
            }
            let mut rest = vec![0; length];
            let _ = reader.read_exact(&mut rest);
            request.extend_from_slice(&rest);
            let _ = tx.send(request);
            let _ = write!(
                c,
                "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        });
        let server = qn_core::parse_grobid_url(&base).unwrap();
        (server, rx)
    }

    const BIBTEX: &str = "@article{-1,\n\tauthor = {Silva, Maria and Souza, Jo{\\~a}o},\n\ttitle = {Early Vasopressin in Septic Shock},\n\tjournal = {Journal of Emergency Medicine},\n\tyear = {2021},\n\tdoi = {10.1016/j.jemermed.2021.01.002}\n}\n";

    #[test]
    fn the_header_is_read_from_the_bibtex_answer() {
        let (server, rx) = serve(
            "HTTP/1.1 200 OK\r\nContent-Type: application/x-bibtex",
            BIBTEX,
        );
        let r = Grobid::new(&server).header(b"%PDF-1.5 two pages").unwrap();
        assert_eq!(r.title, "Early Vasopressin in Septic Shock");
        assert_eq!(r.authors.len(), 2);
        assert_eq!(r.authors[1].given, "João");
        assert_eq!(r.container, "Journal of Emergency Medicine");
        assert_eq!(r.doi, "10.1016/j.jemermed.2021.01.002");

        let request = String::from_utf8_lossy(&rx.recv().unwrap()).into_owned();
        assert!(
            request.starts_with("POST /api/processHeaderDocument HTTP/1.1\r\n"),
            "{request}"
        );
        let lower = request.to_ascii_lowercase();
        assert!(lower.contains("accept: application/x-bibtex"), "{request}");
        assert!(
            lower.contains("content-type: multipart/form-data; boundary=quarknotes"),
            "{request}"
        );
        // GROBID is told not to ask Crossref on its own.
        assert!(
            request.contains("name=\"consolidateHeader\"\r\n\r\n0\r\n"),
            "{request}"
        );
        assert!(request.contains("filename=\"article.pdf\""), "{request}");
        assert!(request.contains("%PDF-1.5 two pages"), "{request}");
        assert!(!lower.contains("cookie"), "{request}");
    }

    #[test]
    fn each_answer_maps_to_what_the_person_is_told() {
        for (head, body, want) in [
            ("HTTP/1.1 204 No Content", "", GrobidProblem::Nothing),
            ("HTTP/1.1 200 OK", "   ", GrobidProblem::Nothing),
            (
                "HTTP/1.1 200 OK",
                "not bibtex at all",
                GrobidProblem::Nothing,
            ),
            ("HTTP/1.1 503 Service Unavailable", "", GrobidProblem::Busy),
            (
                "HTTP/1.1 500 Internal Server Error",
                "boom",
                GrobidProblem::Unreadable,
            ),
            ("HTTP/1.1 400 Bad Request", "", GrobidProblem::Unreadable),
            // A redirect is not followed: it would carry the pages elsewhere.
            (
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://example.org/api",
                "",
                GrobidProblem::Unreadable,
            ),
        ] {
            let (server, _rx) = serve(head, body);
            assert_eq!(
                Grobid::new(&server).header(b"%PDF").unwrap_err(),
                want,
                "{head}"
            );
        }
    }

    #[test]
    fn a_server_that_is_not_running_is_unreachable() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        let server = qn_core::parse_grobid_url(&base).unwrap();
        assert_eq!(
            Grobid::new(&server).header(b"%PDF").unwrap_err(),
            GrobidProblem::Unreachable
        );
    }

    #[test]
    fn a_reply_too_slow_is_given_up() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            let Ok((c, _)) = listener.accept() else {
                return;
            };
            thread::sleep(Duration::from_millis(1500));
            drop(c);
        });
        let server = qn_core::parse_grobid_url(&base).unwrap();
        let started = Instant::now();
        let got = Grobid::new(&server)
            .within(Duration::from_millis(300))
            .header(b"%PDF");
        assert_eq!(got.unwrap_err(), GrobidProblem::Unreachable);
        assert!(started.elapsed() < Duration::from_millis(1200));
    }

    #[test]
    fn the_boundary_never_occurs_in_the_file() {
        let b = boundary(b"%PDF").unwrap();
        assert!(b.starts_with("QuarkNotes") && b.len() == 42);
        let form = form(&b, b"x");
        assert!(form.ends_with(format!("\r\n--{b}--\r\n").as_bytes()));
    }
}
