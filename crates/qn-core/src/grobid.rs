//! Where the user's own GROBID server runs, when they want one.
//!
//! GROBID (Apache-2.0) reads scientific articles and is the optional third
//! layer of an article's record. It is a server the person runs themselves,
//! most often on this computer (its port is 8070), so the app only keeps
//! the address they typed. Nothing is sent until they press the button,
//! and then only the first pages of the PDF.
//!
//! The rules on the address keep the PDF from going anywhere by accident:
//! - plain `http` is accepted only for this computer (`localhost`,
//!   `127.x.x.x`, `[::1]`): anywhere else the pages would cross the
//!   network unencrypted, so another machine needs `https`;
//! - no user name or password in the address, no query and no fragment,
//!   and no "." or ".." in the path, so what is typed is where it goes;
//! - a server on another machine is named to the person every time
//!   before the pages leave (the window asks, as with a DOI lookup).
//!
//! The address lives in the vault's `meta` table, like the cloud key:
//! encrypted at rest and never synced, since a server on this computer
//! means nothing on the next one.

use crate::{CoreError, Result, Workspace};

const URL: &str = "grobid_url";

/// The longest address kept, in bytes.
pub const MAX_GROBID_URL_BYTES: usize = 200;

/// A checked GROBID address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrobidServer {
    /// Scheme, host, port and path, with no slash at the end:
    /// "http://localhost:8070". The services hang under "/api/".
    pub base: String,
    /// The host (and port) as the person is shown it before the pages
    /// leave: "grobid.example.org", "localhost:8070".
    pub host: String,
    /// On this computer: nothing crosses the network.
    pub local: bool,
}

/// Why an address was turned down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrobidUrlProblem {
    /// Not an address the app can use (scheme, characters, length).
    Invalid,
    /// `http` to another machine: it must be `https`.
    NeedsHttps,
}

/// Checks `url` against the rules above.
pub fn parse_grobid_url(url: &str) -> std::result::Result<GrobidServer, GrobidUrlProblem> {
    use GrobidUrlProblem::*;
    let url = url.trim();
    if url.is_empty() || url.len() > MAX_GROBID_URL_BYTES {
        return Err(Invalid);
    }
    let (scheme, rest) = url.split_once("://").ok_or(Invalid)?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(Invalid);
    }
    let (authority, path) = match rest.find('/') {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let authority = authority.to_ascii_lowercase();
    let (host, port) = split_port(&authority).ok_or(Invalid)?;
    if !valid_host(host) {
        return Err(Invalid);
    }
    if let Some(p) = port
        && !p.parse::<u16>().is_ok_and(|n| n > 0)
    {
        return Err(Invalid);
    }
    let path = path.trim_end_matches('/');
    let path_ok = path
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'.' | b'_' | b'~'))
        && !path
            .split('/')
            .skip(1)
            .any(|seg| seg.is_empty() || seg == "." || seg == "..");
    if !path_ok {
        return Err(Invalid);
    }
    let local = is_loopback(host);
    if scheme == "http" && !local {
        return Err(NeedsHttps);
    }
    Ok(GrobidServer {
        base: format!("{scheme}://{authority}{path}"),
        host: authority,
        local,
    })
}

/// "host:port" into its parts; an IPv6 host keeps its brackets.
fn split_port(authority: &str) -> Option<(&str, Option<&str>)> {
    if authority.starts_with('[') {
        let end = authority.find(']')?;
        let (host, after) = authority.split_at(end + 1);
        return match after {
            "" => Some((host, None)),
            _ => after.strip_prefix(':').map(|p| (host, Some(p))),
        };
    }
    match authority.split_once(':') {
        Some((h, p)) => Some((h, Some(p))),
        None => Some((authority, None)),
    }
}

/// A name of letters, digits, '-' and '.', or a bracketed IPv6 address of
/// hex digits and ':'. No '@', so no user name rides along.
fn valid_host(host: &str) -> bool {
    if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return !inner.is_empty()
            && inner.contains(':')
            && inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b':');
    }
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && !host.ends_with('-')
        && !host.contains("..")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
}

/// This computer: "localhost", 127.0.0.0/8 or "[::1]".
fn is_loopback(host: &str) -> bool {
    if host == "localhost" || host == "[::1]" {
        return true;
    }
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4
        && parts[0] == "127"
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok())
}

impl Workspace {
    /// The GROBID server the person set on this device, if any. An
    /// address kept by an older version that the rules now turn down
    /// counts as none.
    pub fn grobid_server(&self) -> Result<Option<GrobidServer>> {
        let Some(raw) = self.store.meta(URL)? else {
            return Ok(None);
        };
        Ok(std::str::from_utf8(&raw)
            .ok()
            .and_then(|s| parse_grobid_url(s).ok()))
    }

    /// Keeps `url` as the GROBID server (checked first), or forgets the
    /// server when `url` is `None` or blank.
    pub fn set_grobid_server(&self, url: Option<&str>) -> Result<Option<GrobidServer>> {
        let Some(url) = url.filter(|u| !u.trim().is_empty()) else {
            self.store.delete_meta(URL)?;
            return Ok(None);
        };
        let server = parse_grobid_url(url).map_err(|p| {
            CoreError::Invalid(match p {
                GrobidUrlProblem::Invalid => "that is not a GROBID address the app can use".into(),
                GrobidUrlProblem::NeedsHttps => {
                    "a GROBID server on another computer needs https".into()
                }
            })
        })?;
        self.store.set_meta(URL, server.base.as_bytes())?;
        Ok(Some(server))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(url: &str) -> GrobidServer {
        parse_grobid_url(url).unwrap_or_else(|e| panic!("{url}: {e:?}"))
    }

    #[test]
    fn this_computer_may_use_plain_http() {
        let s = ok("http://localhost:8070");
        assert_eq!(s.base, "http://localhost:8070");
        assert_eq!(s.host, "localhost:8070");
        assert!(s.local);
        assert!(ok("http://127.0.0.1:8070/").local);
        assert_eq!(ok("http://127.0.0.1:8070/").base, "http://127.0.0.1:8070");
        assert!(ok("http://127.1.2.3").local);
        assert!(ok("http://[::1]:8070").local);
        assert_eq!(
            ok("  HTTP://LocalHost:8070/grobid/ ").base,
            "http://localhost:8070/grobid"
        );
    }

    #[test]
    fn another_machine_needs_https() {
        assert_eq!(
            parse_grobid_url("http://grobid.example.org"),
            Err(GrobidUrlProblem::NeedsHttps)
        );
        assert_eq!(
            parse_grobid_url("http://192.168.0.10:8070"),
            Err(GrobidUrlProblem::NeedsHttps)
        );
        // Looks like this computer, is not: a name that only starts so.
        assert_eq!(
            parse_grobid_url("http://localhost.example.org"),
            Err(GrobidUrlProblem::NeedsHttps)
        );
        assert_eq!(
            parse_grobid_url("http://127.0.0.1.example.org"),
            Err(GrobidUrlProblem::NeedsHttps)
        );
        let s = ok("https://grobid.example.org/svc");
        assert!(!s.local);
        assert_eq!(s.host, "grobid.example.org");
        assert_eq!(s.base, "https://grobid.example.org/svc");
    }

    #[test]
    fn nothing_rides_along_in_the_address() {
        for bad in [
            "",
            "localhost:8070",
            "ftp://localhost",
            "http://user:pw@localhost:8070",
            "https://evil.example@grobid.example.org",
            "http://localhost:8070/api?x=1",
            "http://localhost:8070/#top",
            "http://localhost:8070/../x",
            "http://localhost:8070/a/./b",
            "http://localhost:0",
            "http://localhost:70000",
            "http://localhost:80a",
            "http://[::1",
            "http://[zz::1]",
            "http://local host",
            "http://-bad.example",
            "https://a..b",
            "https://",
        ] {
            assert_eq!(
                parse_grobid_url(bad),
                Err(GrobidUrlProblem::Invalid),
                "{bad}"
            );
        }
        let long = format!("https://{}.org", "a".repeat(MAX_GROBID_URL_BYTES));
        assert_eq!(parse_grobid_url(&long), Err(GrobidUrlProblem::Invalid));
    }
}
