//! Looking a DOI up in Crossref or OpenAlex, only when the person asks.
//!
//! A lookup is the one thing in the reference record that leaves the
//! computer, and what leaves is small but telling: the DOI says which
//! article the person is reading. So the window asks first, every time,
//! naming the service and the DOI, and this module sends exactly that
//! DOI and nothing else: no account, no e-mail address (Crossref's
//! "polite pool" asks for one; the app does not give it), no note, no
//! other field of the record, and no cookie (the client keeps none, so one
//! lookup is never tied to the next). The user agent names the app
//! and its version, as both services ask, and nobody.
//!
//! The reply is read by [`qn_cite::from_crossref`] or
//! [`qn_cite::from_openalex`], which keep it only when it speaks of the
//! DOI that was sent. Like the cloud model it reuses the `ureq` client
//! that downloads the models, so the lookup adds no crate to the build.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use qn_cite::Reference;
use serde_json::Value;

const CROSSREF: &str = "https://api.crossref.org/works/";
const OPENALEX: &str = "https://api.openalex.org/works/doi:";
/// Longest wait for a whole lookup, redirects and the reply's body
/// included: a registry answers in a second or two.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Largest reply read. A work's record is a few kilobytes; Crossref's
/// longest (thousands of references listed) stay well under this.
const MAX_BYTES: u64 = 4 << 20;

/// Who is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    Crossref,
    OpenAlex,
}

impl Service {
    /// The service a code names (`crossref` or `openalex`), if any.
    pub fn parse(s: &str) -> Option<Service> {
        match s {
            "crossref" => Some(Service::Crossref),
            "openalex" => Some(Service::OpenAlex),
            _ => None,
        }
    }

    /// The service's code, as `parse` reads it.
    pub fn code(self) -> &'static str {
        match self {
            Service::Crossref => "crossref",
            Service::OpenAlex => "openalex",
        }
    }

    /// The service's own name, as messages show it.
    pub fn name(self) -> &'static str {
        match self {
            Service::Crossref => "Crossref",
            Service::OpenAlex => "OpenAlex",
        }
    }
}

/// Why a lookup brought nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupProblem {
    /// What was given is not a DOI that can be sent as it is.
    BadDoi,
    /// No answer: offline, a firewall, or the service is down.
    Unreachable,
    /// The service knows no work with this DOI.
    NotFound,
    /// Too many lookups for now; try again later.
    Busy,
    /// An answer, but not one the record can take (an error page, a
    /// reply about another DOI, a reply too large).
    Unreadable,
}

/// The HTTP client and where it sends.
pub struct Lookup {
    agent: ureq::Agent,
    crossref: String,
    openalex: String,
    timeout: Duration,
}

impl Default for Lookup {
    fn default() -> Self {
        Self::new()
    }
}

impl Lookup {
    /// A lookup on the real Crossref and OpenAlex, over HTTPS only.
    pub fn new() -> Self {
        Self::at(CROSSREF, OPENALEX, true)
    }

    /// For tests: the two services at other addresses (a server on this
    /// machine, so `https_only` is false and no proxy is used).
    #[doc(hidden)]
    pub fn at(crossref: &str, openalex: &str, https_only: bool) -> Self {
        let mut config = ureq::Agent::config_builder()
            .https_only(https_only)
            .http_status_as_error(false)
            // A redirect could carry the DOI to another host; one on the
            // same service is followed by hand below.
            .max_redirects(0)
            .user_agent(concat!("QuarkNotes/", env!("CARGO_PKG_VERSION")))
            .accept("application/json");
        if !https_only {
            config = config.proxy(None);
        }
        Self {
            agent: config.build().into(),
            crossref: crossref.to_owned(),
            openalex: openalex.to_owned(),
            timeout: TIMEOUT,
        }
    }

    /// For tests: a shorter wait for the whole lookup.
    #[doc(hidden)]
    pub fn within(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// What `service` records for `doi`.
    pub fn find(&self, service: Service, doi: &str) -> Result<Reference, LookupProblem> {
        let doi = qn_cite::normalize_doi(doi).ok_or(LookupProblem::BadDoi)?;
        let path = encode(&doi).ok_or(LookupProblem::BadDoi)?;
        let base = match service {
            Service::Crossref => &self.crossref,
            Service::OpenAlex => &self.openalex,
        };
        let body = self.get(base, &format!("{base}{path}"))?;
        let value: Value = serde_json::from_str(&body).map_err(|_| LookupProblem::Unreadable)?;
        match service {
            Service::Crossref => qn_cite::from_crossref(&value, &doi),
            Service::OpenAlex => qn_cite::from_openalex(&value, &doi),
        }
        .ok_or(LookupProblem::Unreadable)
    }

    /// The body at `url`, following at most two redirects that stay on
    /// the service (`base`'s scheme and host). OpenAlex answers a merged
    /// work's old address that way.
    fn get(&self, base: &str, url: &str) -> Result<String, LookupProblem> {
        let home = origin(base).ok_or(LookupProblem::Unreachable)?;
        let mut url = url.to_owned();
        // One budget for the whole lookup: each request (and its body) gets
        // what is left of it, so redirects cannot stretch the wait.
        let deadline = Instant::now() + self.timeout;
        for _ in 0..3 {
            let left = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or(LookupProblem::Unreachable)?;
            let mut resp = self
                .agent
                .get(&url)
                .config()
                .timeout_global(Some(left))
                .build()
                .call()
                .map_err(|_| LookupProblem::Unreachable)?;
            match resp.status().as_u16() {
                200 => {
                    return resp
                        .body_mut()
                        .with_config()
                        .limit(MAX_BYTES)
                        .read_to_string()
                        .map_err(|_| LookupProblem::Unreadable);
                }
                301 | 302 | 303 | 307 | 308 => {
                    let next = resp
                        .headers()
                        .get("location")
                        .and_then(|v| v.to_str().ok())
                        .ok_or(LookupProblem::Unreadable)?;
                    let next = if next.starts_with('/') {
                        format!("{home}{next}")
                    } else {
                        next.to_owned()
                    };
                    if origin(&next).as_deref() != Some(home.as_str()) {
                        return Err(LookupProblem::Unreadable);
                    }
                    url = next;
                }
                404 | 410 => return Err(LookupProblem::NotFound),
                429 | 503 => return Err(LookupProblem::Busy),
                _ => return Err(LookupProblem::Unreadable),
            }
        }
        Err(LookupProblem::Unreadable)
    }
}

/// "https://api.crossref.org" out of an address on it.
fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    if host.is_empty() || host.contains('@') {
        return None;
    }
    Some(format!(
        "{}://{}",
        scheme.to_ascii_lowercase(),
        host.to_ascii_lowercase()
    ))
}

/// The DOI as a path: its slashes kept (both services read
/// "10.1056/abc"), every other character outside the unreserved set
/// percent-encoded, so nothing in a DOI ("#", "?", "<") changes what is
/// asked. A part that is "." or ".." would climb out of the path and is
/// refused.
fn encode(doi: &str) -> Option<String> {
    if doi.split('/').any(|part| part == "." || part == "..") {
        return None;
    }
    let mut out = String::with_capacity(doi.len());
    for b in doi.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};
    use std::thread;

    /// A server on this machine that answers each request with the next
    /// of `replies` (status line and headers, then body), and hands back
    /// each request's first line and headers.
    fn serve(replies: Vec<(String, String)>) -> (String, Receiver<String>) {
        serve_after(replies, Duration::ZERO)
    }

    /// Like [`serve`], each reply sent `delay` after its request.
    fn serve_after(replies: Vec<(String, String)>, delay: Duration) -> (String, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tx, rx) = channel();
        thread::spawn(move || {
            for (head, body) in replies {
                let Ok((mut c, _)) = listener.accept() else {
                    return;
                };
                let mut reader = BufReader::new(c.try_clone().unwrap());
                let mut request = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    request.push_str(&line);
                }
                let _ = tx.send(request);
                thread::sleep(delay);
                let _ = write!(
                    c,
                    "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (base, rx)
    }

    fn ok(body: &str) -> (String, String) {
        (
            "HTTP/1.1 200 OK\r\nContent-Type: application/json".into(),
            body.into(),
        )
    }

    fn lookup(base: &str) -> Lookup {
        Lookup::at(
            &format!("{base}/works/"),
            &format!("{base}/alex/doi:"),
            false,
        )
    }

    const WORK: &str = r#"{"message":{"DOI":"10.5555/a#b","title":["T"],"volume":"4"}}"#;

    #[test]
    fn only_the_doi_is_sent_and_the_reply_fills_a_record() {
        let (base, seen) = serve(vec![ok(WORK)]);
        let r = lookup(&base)
            .find(Service::Crossref, "https://doi.org/10.5555/A#B")
            .unwrap();
        assert_eq!((r.title.as_str(), r.volume.as_str()), ("T", "4"));
        let request = seen.recv().unwrap();
        let first = request.lines().next().unwrap();
        assert_eq!(first, "GET /works/10.5555/a%23b HTTP/1.1", "{request}");
        let lower = request.to_lowercase();
        assert!(lower.contains("user-agent: quarknotes/"), "{request}");
        for leak in ["cookie", "mailto", "authorization", "@"] {
            assert!(!lower.contains(leak), "{leak} in {request}");
        }
    }

    #[test]
    fn openalex_is_asked_at_its_own_address() {
        let body = r#"{"doi":"https://doi.org/10.5555/x","title":"Alex"}"#;
        let (base, seen) = serve(vec![ok(body)]);
        let r = lookup(&base).find(Service::OpenAlex, "10.5555/x").unwrap();
        assert_eq!(r.title, "Alex");
        assert!(seen.recv().unwrap().starts_with("GET /alex/doi:10.5555/x "));
    }

    #[test]
    fn each_kind_of_failure_says_what_happened() {
        let cases = [
            (
                "HTTP/1.1 404 Not Found",
                "Resource not found.",
                LookupProblem::NotFound,
            ),
            ("HTTP/1.1 429 Too Many Requests", "", LookupProblem::Busy),
            ("HTTP/1.1 500 Oops", "", LookupProblem::Unreadable),
            (
                "HTTP/1.1 200 OK",
                "<html>not json</html>",
                LookupProblem::Unreadable,
            ),
            (
                "HTTP/1.1 200 OK",
                r#"{"message":{"DOI":"10.5555/other","title":["T"]}}"#,
                LookupProblem::Unreadable,
            ),
        ];
        for (head, body, problem) in cases {
            let (base, _seen) = serve(vec![(head.into(), body.into())]);
            assert_eq!(
                lookup(&base)
                    .find(Service::Crossref, "10.5555/a#b")
                    .unwrap_err(),
                problem,
                "{head} {body}"
            );
        }
    }

    #[test]
    fn a_redirect_is_followed_only_on_the_same_service() {
        let (base, seen) = serve(vec![
            (
                "HTTP/1.1 301 Moved\r\nLocation: /works/10.5555/a%23b".into(),
                String::new(),
            ),
            ok(WORK),
        ]);
        assert!(lookup(&base).find(Service::Crossref, "10.5555/a#b").is_ok());
        assert_eq!(seen.iter().take(2).count(), 2);

        let (base, seen) = serve(vec![(
            "HTTP/1.1 302 Found\r\nLocation: http://example.org/works/10.5555/a%23b".into(),
            String::new(),
        )]);
        assert_eq!(
            lookup(&base)
                .find(Service::Crossref, "10.5555/a#b")
                .unwrap_err(),
            LookupProblem::Unreadable
        );
        assert_eq!(seen.iter().count(), 1, "nothing is sent to the other host");
    }

    #[test]
    fn redirects_share_one_wait() {
        // Each answer comes well within the wait; the two together do not.
        let (base, _seen) = serve_after(
            vec![
                (
                    "HTTP/1.1 301 Moved\r\nLocation: /works/10.5555/a%23b".into(),
                    String::new(),
                ),
                ok(WORK),
            ],
            Duration::from_millis(800),
        );
        let started = Instant::now();
        assert_eq!(
            lookup(&base)
                .within(Duration::from_millis(1300))
                .find(Service::Crossref, "10.5555/a#b")
                .unwrap_err(),
            LookupProblem::Unreachable
        );
        assert!(started.elapsed() < Duration::from_millis(1550));
    }

    #[test]
    fn a_reply_too_large_is_not_read() {
        let big = format!(
            r#"{{"message":{{"DOI":"10.5555/a#b","title":["{}"]}}}}"#,
            "x".repeat(MAX_BYTES as usize)
        );
        let (base, _seen) = serve(vec![ok(&big)]);
        assert_eq!(
            lookup(&base)
                .find(Service::Crossref, "10.5555/a#b")
                .unwrap_err(),
            LookupProblem::Unreadable
        );
    }

    #[test]
    fn what_is_not_a_doi_is_never_sent() {
        let (base, seen) = serve(vec![ok(WORK)]);
        let l = lookup(&base);
        for bad in ["", "not a doi", "10.5555/../../admin", "10.5555/./x"] {
            assert_eq!(
                l.find(Service::Crossref, bad).unwrap_err(),
                LookupProblem::BadDoi,
                "{bad}"
            );
        }
        assert!(seen.try_recv().is_err(), "no request was made");
    }

    #[test]
    fn nobody_answering_reads_as_unreachable() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let l = lookup(&format!("http://127.0.0.1:{port}"));
        assert_eq!(
            l.find(Service::OpenAlex, "10.5555/x").unwrap_err(),
            LookupProblem::Unreachable
        );
    }

    #[test]
    fn the_app_asks_https_only() {
        let l = Lookup::new();
        assert!(l.crossref.starts_with("https://") && l.openalex.starts_with("https://"));
        assert_eq!(Service::parse("crossref"), Some(Service::Crossref));
        assert_eq!(Service::parse("openalex"), Some(Service::OpenAlex));
        assert_eq!(Service::parse("google"), None);
        assert_eq!(Service::OpenAlex.code(), "openalex");
        assert_eq!(Service::OpenAlex.name(), "OpenAlex");
    }
}
