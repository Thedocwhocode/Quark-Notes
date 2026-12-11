//! Looking a DOI up in Crossref or OpenAlex, or a PMID up in PubMed, only
//! when the person asks.
//!
//! A lookup is the one thing in the reference record that leaves the
//! computer, and what leaves is small but telling: the identifier says
//! which article the person is reading. So the window asks first, every
//! time, naming the service and the identifier, and this module sends
//! exactly that identifier and nothing else: no account, no e-mail address (Crossref's
//! "polite pool" asks for one; the app does not give it), no note, no
//! other field of the record, and no cookie (the client keeps none, so one
//! lookup is never tied to the next). The user agent names the app
//! and its version, as the services ask, and nobody; PubMed's E-utilities
//! also get the app's name as `tool` (they ask for an e-mail address too,
//! which the app does not give).
//!
//! The reply is read by [`qn_cite::from_crossref`],
//! [`qn_cite::from_openalex`] or [`qn_cite::from_pubmed`], which keep it
//! only when it speaks of the identifier that was sent. Like the cloud model it reuses the `ureq` client
//! that downloads the models, so the lookup adds no crate to the build.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use qn_cite::Reference;
use serde_json::Value;

const CROSSREF: &str = "https://api.crossref.org/works/";
const OPENALEX: &str = "https://api.openalex.org/works/doi:";
/// PubMed's summary of one article, in JSON; the PMID goes at the end.
const PUBMED: &str = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esummary.fcgi?db=pubmed&retmode=json&tool=QuarkNotes&id=";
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
    /// Knows articles by PMID, not by DOI.
    PubMed,
}

impl Service {
    /// The service a code names (`crossref` or `openalex`), if any.
    pub fn parse(s: &str) -> Option<Service> {
        match s {
            "crossref" => Some(Service::Crossref),
            "openalex" => Some(Service::OpenAlex),
            "pubmed" => Some(Service::PubMed),
            _ => None,
        }
    }

    /// The service's code, as `parse` reads it.
    pub fn code(self) -> &'static str {
        match self {
            Service::Crossref => "crossref",
            Service::OpenAlex => "openalex",
            Service::PubMed => "pubmed",
        }
    }

    /// The service's own name, as messages show it.
    pub fn name(self) -> &'static str {
        match self {
            Service::Crossref => "Crossref",
            Service::OpenAlex => "OpenAlex",
            Service::PubMed => "PubMed",
        }
    }

    /// Whether the service is asked by PMID (PubMed) rather than by DOI.
    pub fn takes_pmid(self) -> bool {
        self == Service::PubMed
    }
}

/// Why a lookup brought nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookupProblem {
    /// What was given is not an identifier the service takes (a DOI, or a
    /// PMID for PubMed) that can be sent as it is.
    BadId,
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
    pubmed: String,
    timeout: Duration,
}

impl Default for Lookup {
    fn default() -> Self {
        Self::new()
    }
}

impl Lookup {
    /// A lookup on the real Crossref, OpenAlex and PubMed, over HTTPS only.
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
            pubmed: PUBMED.to_owned(),
            timeout: TIMEOUT,
        }
    }

    /// For tests: PubMed at another address (the PMID is put at its end).
    #[doc(hidden)]
    pub fn with_pubmed(mut self, pubmed: &str) -> Self {
        pubmed.clone_into(&mut self.pubmed);
        self
    }

    /// For tests: a shorter wait for the whole lookup.
    #[doc(hidden)]
    pub fn within(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// What `service` records for `id`: a DOI for Crossref and OpenAlex, a
    /// PMID for PubMed.
    pub fn find(&self, service: Service, id: &str) -> Result<Reference, LookupProblem> {
        let (base, id, url) = match service {
            Service::Crossref | Service::OpenAlex => {
                let doi = qn_cite::normalize_doi(id).ok_or(LookupProblem::BadId)?;
                let path = encode(&doi).ok_or(LookupProblem::BadId)?;
                let base = match service {
                    Service::Crossref => &self.crossref,
                    _ => &self.openalex,
                };
                (base, doi, format!("{base}{path}"))
            }
            Service::PubMed => {
                // Digits only, so nothing needs encoding.
                let pmid = qn_cite::normalize_pmid(id).ok_or(LookupProblem::BadId)?;
                let url = format!("{}{pmid}", self.pubmed);
                (&self.pubmed, pmid, url)
            }
        };
        let body = self.get(base, &url)?;
        let value: Value = serde_json::from_str(&body).map_err(|_| LookupProblem::Unreadable)?;
        match service {
            Service::Crossref => qn_cite::from_crossref(&value, &id),
            Service::OpenAlex => qn_cite::from_openalex(&value, &id),
            // PubMed answers 200 for a PMID it does not know, and says so
            // inside the summary.
            Service::PubMed if pubmed_lacks(&value, &id) => return Err(LookupProblem::NotFound),
            Service::PubMed => qn_cite::from_pubmed(&value, &id),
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

/// Whether PubMed's summary says it has no article `pmid`: an "error" in
/// the article's place, or a list of found ids without it.
fn pubmed_lacks(body: &Value, pmid: &str) -> bool {
    let Some(result) = body.get("result") else {
        return false;
    };
    match result.get(pmid) {
        Some(doc) => doc.get("error").is_some(),
        None => result
            .get("uids")
            .and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().all(|i| i.as_str() != Some(pmid))),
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
    use std::sync::mpsc::Receiver;

    /// A server on this machine that answers each request with the next
    /// of `replies` (status line and headers, then body), and hands back
    /// each request's first line and headers.
    fn serve(replies: Vec<(String, String)>) -> (String, Receiver<String>) {
        serve_after(replies, Duration::ZERO)
    }

    /// Like [`serve`], each reply sent `delay` after its request.
    fn serve_after(replies: Vec<(String, String)>, delay: Duration) -> (String, Receiver<String>) {
        crate::test_support::serve_http(replies, delay, "")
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
        .with_pubmed(&format!("{base}/esummary.fcgi?db=pubmed&id="))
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
                LookupProblem::BadId,
                "{bad}"
            );
        }
        assert!(seen.try_recv().is_err(), "no request was made");
    }

    const SUMMARY: &str = r#"{"result":{"uids":["4242"],"4242":{"uid":"4242","title":"Obra inventada.","volume":"7"}}}"#;

    #[test]
    fn pubmed_gets_only_the_pmid_and_fills_a_record() {
        let (base, seen) = serve(vec![ok(SUMMARY)]);
        let r = lookup(&base).find(Service::PubMed, "PMID: 004242").unwrap();
        assert_eq!(
            (r.title.as_str(), r.volume.as_str()),
            ("Obra inventada", "7")
        );
        assert_eq!(r.pmid().as_deref(), Some("4242"));
        let request = seen.recv().unwrap();
        let first = request.lines().next().unwrap();
        assert_eq!(
            first, "GET /esummary.fcgi?db=pubmed&id=4242 HTTP/1.1",
            "{request}"
        );
        let lower = request.to_lowercase();
        for leak in ["cookie", "email", "authorization", "@"] {
            assert!(!lower.contains(leak), "{leak} in {request}");
        }
    }

    #[test]
    fn pubmed_says_when_it_has_no_such_article() {
        for body in [
            r#"{"result":{"uids":[],"4242":{"uid":"4242","error":"cannot get document summary"}}}"#,
            r#"{"result":{"uids":[]}}"#,
        ] {
            let (base, _seen) = serve(vec![ok(body)]);
            assert_eq!(
                lookup(&base).find(Service::PubMed, "4242").unwrap_err(),
                LookupProblem::NotFound,
                "{body}"
            );
        }
        // An answer about another article is not this one.
        let other = r#"{"result":{"uids":["4243"],"4242":{"uid":"4243","title":"Outra."}}}"#;
        let (base, _seen) = serve(vec![ok(other)]);
        assert_eq!(
            lookup(&base).find(Service::PubMed, "4242").unwrap_err(),
            LookupProblem::Unreadable
        );
    }

    #[test]
    fn each_service_takes_only_its_own_identifier() {
        let (base, seen) = serve(vec![ok(SUMMARY)]);
        let l = lookup(&base);
        assert_eq!(
            l.find(Service::PubMed, "10.5555/x").unwrap_err(),
            LookupProblem::BadId
        );
        assert_eq!(
            l.find(Service::PubMed, "42&db=x").unwrap_err(),
            LookupProblem::BadId
        );
        assert_eq!(
            l.find(Service::Crossref, "4242").unwrap_err(),
            LookupProblem::BadId
        );
        assert!(seen.try_recv().is_err(), "no request was made");
    }

    #[test]
    fn nobody_answering_reads_as_unreachable() {
        let l = lookup(&crate::test_support::dead_address());
        assert_eq!(
            l.find(Service::OpenAlex, "10.5555/x").unwrap_err(),
            LookupProblem::Unreachable
        );
    }

    #[test]
    fn the_app_asks_https_only() {
        let l = Lookup::new();
        assert!(l.crossref.starts_with("https://") && l.openalex.starts_with("https://"));
        assert!(l.pubmed.starts_with("https://eutils.ncbi.nlm.nih.gov/"));
        assert_eq!(Service::parse("pubmed"), Some(Service::PubMed));
        assert!(Service::PubMed.takes_pmid() && !Service::Crossref.takes_pmid());
        assert_eq!(Service::parse("crossref"), Some(Service::Crossref));
        assert_eq!(Service::parse("openalex"), Some(Service::OpenAlex));
        assert_eq!(Service::parse("google"), None);
        assert_eq!(Service::OpenAlex.code(), "openalex");
        assert_eq!(Service::OpenAlex.name(), "OpenAlex");
    }
}
