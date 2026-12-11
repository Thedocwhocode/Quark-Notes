//! Reading the Zotero library already on this computer, through the local
//! API of Zotero 7.
//!
//! The person turns that API on in Zotero (Settings → Advanced, "Allow
//! other applications on this computer to communicate with Zotero"); it
//! answers only on this computer, at port 23119, and only to reads. This
//! module asks it for two things: the list of collections, and the items
//! of the collections the person picked, each with its record in CSL-JSON
//! (which [`qn_cite::from_csl_json`] already reads) and its key, marked
//! with a fingerprint of that record, so a second import can tell which
//! notes Zotero changed and bring them up to date
//! ([`qn_core::Workspace::import_from_zotero`]). Zotero's own item version
//! is no use for that: it moves only when Zotero syncs, so an item edited
//! in a library that never syncs keeps version 0.
//!
//! The items are read in two steps, so an edit made in Zotero while they
//! are read cannot make one be skipped: first the keys of each
//! collection's items (one short answer), then the records by those keys.
//! Reading the records page by page instead would follow Zotero's order,
//! which is the time of the last edit, and an item edited between two
//! pages would move to a page already read.
//!
//! Nothing leaves the computer: the address is fixed to 127.0.0.1, no
//! proxy is used and no redirect is followed. Zotero's code is AGPL, so
//! only its public API format is used here, as documented by Zotero.
//! Like the DOI lookup, this reuses the `ureq` client that downloads the
//! models, so it adds no crate to the build.

use std::time::Duration;

use qn_cite::Reference;
use qn_core::{MAX_IMPORT_REFS, ZOTERO_KEY, ZOTERO_SOURCE};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Where Zotero's local API answers.
pub const LOCAL_API: &str = "http://127.0.0.1:23119/api";
/// The longest wait for one page: Zotero answers from its own database on
/// this computer, but a page of a large collection takes a moment.
const TIMEOUT: Duration = Duration::from_secs(30);
/// Collections asked for per page (the Web API's largest page; the local
/// API takes it too).
const PAGE: usize = 100;
/// Item keys asked for at once (the Web API's limit for `itemKey`, which
/// keeps the address short).
const BATCH: usize = 50;
/// The largest page read. A hundred records with abstracts are well under
/// this.
const MAX_BYTES: u64 = 16 << 20;
/// The most collections listed. A library with more is not one a person
/// picks from a list.
pub const MAX_COLLECTIONS: usize = 5000;
/// The letters Zotero writes keys with (no 0, 1, O).
const KEY_LETTERS: &str = "23456789ABCDEFGHIJKLMNPQRSTUVWXYZ";

/// Why Zotero brought nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoteroProblem {
    /// No answer on the port: Zotero is closed, or too old to have the
    /// local API.
    NotRunning,
    /// Zotero answered that its local API is off.
    Disabled,
    /// An answer this module does not recognize (another version of the
    /// API, or another program on the port): the exported file is the way.
    Unrecognized,
    /// The chosen collections hold more items than one import takes.
    TooMany,
    /// The library has more collections than the picker lists.
    TooManyCollections,
}

/// One collection, as the picker lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ZoteroCollection {
    pub key: String,
    pub name: String,
    /// The collection it sits in, if any.
    pub parent: Option<String>,
    /// How many items Zotero says it holds (not counting the ones inside
    /// the collections within it).
    pub items: u64,
}

/// The HTTP client and the address it reads.
pub struct Zotero {
    agent: ureq::Agent,
    base: String,
    timeout: Duration,
}

impl Zotero {
    /// The client for the Zotero on this computer.
    pub fn local() -> Self {
        Self::at(LOCAL_API)
    }

    /// For tests: a stand-in server at `base` (on this computer too).
    #[doc(hidden)]
    pub fn at(base: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            // A redirect could carry the request off this computer.
            .max_redirects(0)
            // The library stays on this computer: no proxy in between.
            .proxy(None)
            .user_agent(concat!("QuarkNotes/", env!("CARGO_PKG_VERSION")))
            .accept("application/json");
        Self {
            agent: config.build().into(),
            base: base.trim_end_matches('/').to_owned(),
            timeout: TIMEOUT,
        }
    }

    /// For tests: a shorter wait.
    #[doc(hidden)]
    pub fn within(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Every collection of the person's library, in Zotero's order.
    /// Refused whole when the library has more than [`MAX_COLLECTIONS`]:
    /// a list cut short would hide collections without saying so.
    pub fn collections(&self) -> Result<Vec<ZoteroCollection>, ZoteroProblem> {
        let mut out = Vec::new();
        let mut start = 0;
        loop {
            let page = self.json(&format!(
                "/users/0/collections?format=json&limit={PAGE}&start={start}"
            ))?;
            let n = page.len();
            for c in page {
                out.push(collection(&c).ok_or(ZoteroProblem::Unrecognized)?);
            }
            if out.len() > MAX_COLLECTIONS {
                return Err(ZoteroProblem::TooManyCollections);
            }
            if n < PAGE {
                return Ok(out);
            }
            start += PAGE;
        }
    }

    /// The items at the top of each collection in `keys` (not the notes and
    /// files under them, and not the items of collections inside), each
    /// once, in the collections' order, as records marked with their
    /// Zotero key and the fingerprint of their record. Refused whole when
    /// they are more than one import takes. An item deleted in Zotero
    /// while they are read is simply not among them.
    pub fn items(&self, keys: &[String]) -> Result<Vec<Reference>, ZoteroProblem> {
        if keys.iter().any(|k| !is_key(k)) {
            return Err(ZoteroProblem::Unrecognized);
        }
        // First the keys, each once: what an edit in Zotero cannot reorder.
        let mut seen = std::collections::HashSet::new();
        let mut wanted = Vec::new();
        for key in keys {
            let text = self.text(&format!("/users/0/collections/{key}/items/top?format=keys"))?;
            for k in text.lines().map(str::trim).filter(|k| !k.is_empty()) {
                if !is_key(k) {
                    return Err(ZoteroProblem::Unrecognized);
                }
                if seen.insert(k.to_owned()) {
                    wanted.push(k.to_owned());
                }
            }
        }
        // Then the records, by key, put back in the keys' order.
        let mut out = Vec::new();
        for batch in wanted.chunks(BATCH) {
            let page = self.json(&format!(
                "/users/0/items?format=json&include=data,csljson&itemKey={}",
                batch.join(",")
            ))?;
            let mut found = std::collections::HashMap::new();
            for v in page {
                let (key, r) = record(&v)?;
                if !batch.contains(&key) {
                    return Err(ZoteroProblem::Unrecognized);
                }
                found.insert(key, r);
            }
            out.extend(batch.iter().filter_map(|k| found.remove(k).flatten()));
            if out.len() > MAX_IMPORT_REFS {
                return Err(ZoteroProblem::TooMany);
            }
        }
        Ok(out)
    }

    /// One answer that must be a JSON array.
    fn json(&self, path: &str) -> Result<Vec<Value>, ZoteroProblem> {
        match serde_json::from_str(&self.text(path)?) {
            Ok(Value::Array(items)) => Ok(items),
            _ => Err(ZoteroProblem::Unrecognized),
        }
    }

    /// One answer's text.
    fn text(&self, path: &str) -> Result<String, ZoteroProblem> {
        let mut resp = self
            .agent
            .get(format!("{}{path}", self.base))
            .config()
            .timeout_global(Some(self.timeout))
            .build()
            .header("Zotero-API-Version", "3")
            .call()
            .map_err(|_| ZoteroProblem::NotRunning)?;
        match resp.status().as_u16() {
            200 => {}
            403 => return Err(ZoteroProblem::Disabled),
            _ => return Err(ZoteroProblem::Unrecognized),
        }
        // The global timeout above bounds the body too.
        resp.body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_string()
            .map_err(|_| ZoteroProblem::Unrecognized)
    }
}

/// Whether `k` is written as a Zotero key: eight of its letters. Checked
/// before a key goes into an address, so no key can change the path.
pub fn is_key(k: &str) -> bool {
    k.len() == 8 && k.chars().all(|c| KEY_LETTERS.contains(c))
}

/// One collection of the list, or `None` when it is not shaped as the API
/// documents it.
fn collection(v: &Value) -> Option<ZoteroCollection> {
    let key = v.get("key")?.as_str().filter(|k| is_key(k))?;
    let data = v.get("data")?;
    let name = data.get("name")?.as_str()?;
    // Zotero writes `false` for a collection at the top.
    let parent = match data.get("parentCollection") {
        Some(Value::String(p)) if is_key(p) => Some(p.clone()),
        Some(Value::String(_)) => return None,
        _ => None,
    };
    let items = v
        .get("meta")
        .and_then(|m| m.get("numItems"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(ZoteroCollection {
        key: key.to_owned(),
        name: name.trim().to_owned(),
        parent,
        items,
    })
}

/// One item's key and its record, marked with that key and the record's
/// fingerprint; no record for a note or a file at the top of a
/// collection, which is no work to cite. An item not shaped as the API
/// documents it stops the import, since the rest may not be read right
/// either.
fn record(v: &Value) -> Result<(String, Option<Reference>), ZoteroProblem> {
    let bad = ZoteroProblem::Unrecognized;
    let key = v
        .get("key")
        .and_then(Value::as_str)
        .filter(|k| is_key(k))
        .ok_or(bad)?
        .to_owned();
    let kind = v
        .get("data")
        .and_then(|d| d.get("itemType"))
        .and_then(Value::as_str)
        .ok_or(bad)?;
    if matches!(kind, "note" | "attachment" | "annotation") {
        return Ok((key, None));
    }
    // Zotero writes the CSL-JSON export as text (an array of one item).
    let csl = v.get("csljson").and_then(Value::as_str).ok_or(bad)?;
    let mut items = qn_cite::from_csl_json(csl).map_err(|_| bad)?;
    if items.len() != 1 {
        return Err(bad);
    }
    let mut r = items.remove(0);
    // Zotero's own id ("1/AB23CD45") is no citation key; the vault makes
    // one, unless the item has a citation key of its own.
    r.id.clear();
    let source = fingerprint(&r);
    r.extra
        .insert(ZOTERO_KEY.into(), Value::String(key.clone()));
    r.extra.insert(ZOTERO_SOURCE.into(), Value::String(source));
    Ok((key, Some(r)))
}

/// A fingerprint of the record as Zotero gave it (SHA-256 of its CSL-JSON
/// as the vault would keep it): the same record gives the same
/// fingerprint, and any change to what it says gives another.
fn fingerprint(r: &Reference) -> String {
    crate::model::hex(&Sha256::digest(qn_cite::to_csl_item(r).as_bytes()))
}

#[cfg(test)]
mod tests;
