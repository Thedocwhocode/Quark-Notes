//! Retracted articles (phase 15, deliverable 5): the Retraction Watch
//! database, which Crossref publishes openly as one CSV file, read into an
//! index of the articles it flags, so the library can be compared with it
//! on the device.
//!
//! Nothing here touches the network or a file. The CSV comes in as bytes
//! (the app downloads it only after the person says yes) and is read by a
//! small CSV reader of our own, built for this one file: quoted fields with
//! commas, doubled quotes and line breaks inside, CRLF or LF, and an
//! optional byte-order mark. The file is someone else's data, so every
//! field, record and count has a limit, and a row that cannot be read is
//! skipped, never trusted.
//!
//! Only three kinds of notice are kept: retractions, expressions of concern
//! and reinstatements (a retraction later undone). Corrections, which are
//! most of the rest, are left out: a corrected article is still a sound
//! source, and a warning on each would teach people to ignore the warning.
//!
//! The index is saved as JSON of its own shape ([`Retractions::to_json`]),
//! a few megabytes, and read back with the same checks as the CSV.

use std::collections::HashMap;
use std::io::{BufRead, Read};

use serde::{Deserialize, Serialize};

use crate::doi::is_canonical_doi;
use crate::{Reference, normalize_doi, normalize_pmid};

/// The most bytes one field may have (the longest real ones, author lists
/// and affiliations, stay far below).
const MAX_FIELD: usize = 1 << 20;
/// The most bytes one record may have, all fields together.
const MAX_RECORD: usize = 4 << 20;
/// The most fields one record may have (the file has about twenty).
const MAX_FIELDS: usize = 256;
/// The most records read (the file has some tens of thousands).
const MAX_ROWS: usize = 2_000_000;
/// The most reasons kept for one notice, and the longest one kept.
const MAX_REASONS: usize = 20;
const MAX_REASON_CHARS: usize = 200;
/// The format of the saved index; another number is not read.
const INDEX_VERSION: u32 = 1;

/// Why the database could not be read.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RetractionError {
    /// The file does not start with the header the reader knows (the
    /// publisher changed the format, or this is not the file).
    #[error("o arquivo não tem as colunas esperadas: falta {0}")]
    MissingColumn(&'static str),
    /// A field, a record or the file went past a limit.
    #[error("o arquivo passa de um limite: {0}")]
    TooBig(&'static str),
    /// Reading failed (the download was cut, cancelled, or the disk failed).
    #[error("não foi possível ler o arquivo: {0}")]
    Read(String),
    /// The saved index is not one this version wrote.
    #[error("o índice salvo não pôde ser lido")]
    BadIndex,
}

/// What a notice says about the article.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Nature {
    Retraction,
    ExpressionOfConcern,
    /// A retraction undone: the article stands again.
    Reinstatement,
}

impl Nature {
    /// The kind the CSV names, among the three kept.
    fn parse(s: &str) -> Option<Nature> {
        match s.trim().to_ascii_lowercase().as_str() {
            "retraction" => Some(Nature::Retraction),
            "expression of concern" => Some(Nature::ExpressionOfConcern),
            "reinstatement" => Some(Nature::Reinstatement),
            _ => None,
        }
    }
}

/// One notice about one article, as published.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// The article's DOI, canonical, when the database gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    /// The article's PMID, when the database gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pmid: Option<String>,
    pub nature: Nature,
    /// When the notice came out ("2020-10-13"), when the date can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// The reasons, in the database's own words (English).
    #[serde(default)]
    pub reasons: Vec<String>,
    /// The notice's own DOI, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice_doi: Option<String>,
    /// The database's number for the row.
    pub record: u64,
}

/// The articles the database flags, by DOI and by PMID.
#[derive(Clone, Debug, Default)]
pub struct Retractions {
    notices: Vec<Notice>,
    by_doi: HashMap<String, Vec<usize>>,
    by_pmid: HashMap<String, Vec<usize>>,
    /// When the database was downloaded ("2026-12-11"), as the app said.
    fetched: String,
}

/// The saved index. Each reason is written once, in `reasons`, and the
/// notices point at it by number: the same few hundred reasons repeat
/// across tens of thousands of notices.
#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    fetched: String,
    reasons: Vec<String>,
    notices: Vec<SavedNotice>,
}

/// One notice as saved, as a list rather than an object (the field names
/// would be most of the file): DOI, PMID, kind, date, reason numbers,
/// notice DOI, record number.
type SavedNotice = (
    Option<String>,
    Option<String>,
    Nature,
    Option<String>,
    Vec<usize>,
    Option<String>,
    u64,
);

impl Retractions {
    /// Reads the Retraction Watch CSV. `fetched` is the day it was
    /// downloaded. Rows of other kinds, or that name no article, are
    /// skipped.
    pub fn read_csv(input: impl Read, fetched: &str) -> Result<Retractions, RetractionError> {
        let mut csv = CsvReader::new(std::io::BufReader::new(input));
        let mut fields = Vec::new();
        if !csv.next_record(&mut fields)? {
            return Err(RetractionError::MissingColumn("Record ID"));
        }
        let columns = Columns::find(&fields)?;
        let mut notices = Vec::new();
        let mut rows = 0usize;
        while csv.next_record(&mut fields)? {
            rows += 1;
            if rows > MAX_ROWS {
                return Err(RetractionError::TooBig("linhas"));
            }
            if let Some(n) = columns.notice(&fields) {
                notices.push(n);
            }
        }
        Ok(Self::index(notices, fetched))
    }

    /// The index as saved on the device.
    pub fn to_json(&self) -> String {
        let mut reasons: Vec<String> = Vec::new();
        let mut number: HashMap<&str, usize> = HashMap::new();
        let notices = self
            .notices
            .iter()
            .map(|n| {
                let at = n
                    .reasons
                    .iter()
                    .map(|r| {
                        *number.entry(r).or_insert_with(|| {
                            reasons.push(r.clone());
                            reasons.len() - 1
                        })
                    })
                    .collect();
                (
                    n.doi.clone(),
                    n.pmid.clone(),
                    n.nature,
                    n.date.clone(),
                    at,
                    n.notice_doi.clone(),
                    n.record,
                )
            })
            .collect();
        let saved = Saved {
            version: INDEX_VERSION,
            fetched: self.fetched.clone(),
            reasons,
            notices,
        };
        // Plain strings and numbers only: writing cannot fail.
        serde_json::to_string(&saved).unwrap_or_default()
    }

    /// Reads a saved index back, with the checks the CSV gets: a notice
    /// whose identifiers are not canonical, or that names no article, is
    /// dropped.
    pub fn from_json(text: &str) -> Result<Retractions, RetractionError> {
        let saved: Saved = serde_json::from_str(text).map_err(|_| RetractionError::BadIndex)?;
        if saved.version != INDEX_VERSION || saved.notices.len() > MAX_ROWS {
            return Err(RetractionError::BadIndex);
        }
        let notices = saved
            .notices
            .into_iter()
            .filter_map(|(doi, pmid, nature, date, at, notice_doi, record)| {
                let n = Notice {
                    // Kept as saved when canonical: decoding a "%23" left in a
                    // DOI again would match a work the CSV did not name.
                    doi: doi.filter(|d| is_canonical_doi(d)),
                    pmid: pmid.as_deref().and_then(normalize_pmid),
                    nature,
                    date: date.filter(|d| iso_date(d)),
                    // A number past the table names no reason.
                    reasons: clean_reasons(
                        at.iter()
                            .filter_map(|&i| saved.reasons.get(i))
                            .map(String::as_str),
                    ),
                    notice_doi: notice_doi.filter(|d| is_canonical_doi(d)),
                    record,
                };
                (n.doi.is_some() || n.pmid.is_some()).then_some(n)
            })
            .collect::<Vec<_>>();
        // An index with nothing in it is no database: it would answer "no
        // retraction" for every work.
        if notices.is_empty() {
            return Err(RetractionError::BadIndex);
        }
        Ok(Self::index(notices, &saved.fetched))
    }

    /// The notices about `r`, by its DOI and by its PMID, each once, oldest
    /// first. Empty when the database has none.
    pub fn for_reference(&self, r: &Reference) -> Vec<&Notice> {
        let mut at: Vec<usize> = Vec::new();
        if let Some(doi) = normalize_doi(&r.doi) {
            at.extend(self.by_doi.get(&doi).into_iter().flatten());
        }
        if let Some(pmid) = r.pmid() {
            at.extend(self.by_pmid.get(&pmid).into_iter().flatten());
        }
        at.sort_unstable();
        at.dedup();
        let mut found: Vec<&Notice> = at.into_iter().map(|i| &self.notices[i]).collect();
        // Undated notices go last; the record number breaks ties.
        found.sort_by(|a, b| {
            (a.date.is_none(), &a.date, a.record).cmp(&(b.date.is_none(), &b.date, b.record))
        });
        found
    }

    /// How many notices the index holds.
    pub fn len(&self) -> usize {
        self.notices.len()
    }

    /// Whether the index holds no notice.
    pub fn is_empty(&self) -> bool {
        self.notices.is_empty()
    }

    /// Whether `s` is a real day written "YYYY-MM-DD" (1900 to 2999), the
    /// form `fetched` takes.
    pub fn is_day(s: &str) -> bool {
        iso_date(s)
    }

    /// The day the database was downloaded.
    pub fn fetched(&self) -> &str {
        &self.fetched
    }

    /// The index over `notices`.
    fn index(notices: Vec<Notice>, fetched: &str) -> Retractions {
        let mut by_doi: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_pmid: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, n) in notices.iter().enumerate() {
            if let Some(doi) = &n.doi {
                by_doi.entry(doi.clone()).or_default().push(i);
            }
            if let Some(pmid) = &n.pmid {
                by_pmid.entry(pmid.clone()).or_default().push(i);
            }
        }
        // Only a plain day is kept, so the screen never shows other text.
        let fetched = if iso_date(fetched) {
            fetched.to_owned()
        } else {
            String::new()
        };
        Retractions {
            notices,
            by_doi,
            by_pmid,
            fetched,
        }
    }
}

/// Where the columns the index reads are, by their header names.
struct Columns {
    record: usize,
    date: usize,
    notice_doi: usize,
    doi: usize,
    pmid: usize,
    nature: usize,
    reason: usize,
}

impl Columns {
    /// Finds each column by name; the file's order may change.
    fn find(header: &[String]) -> Result<Columns, RetractionError> {
        let at = |name: &'static str| {
            header
                .iter()
                .position(|h| h.trim().eq_ignore_ascii_case(name))
                .ok_or(RetractionError::MissingColumn(name))
        };
        Ok(Columns {
            record: at("Record ID")?,
            date: at("RetractionDate")?,
            notice_doi: at("RetractionDOI")?,
            doi: at("OriginalPaperDOI")?,
            pmid: at("OriginalPaperPubMedID")?,
            nature: at("RetractionNature")?,
            reason: at("Reason")?,
        })
    }

    /// The notice a row holds, when it is of a kept kind and names an
    /// article by DOI or PMID.
    fn notice(&self, row: &[String]) -> Option<Notice> {
        let cell = |i: usize| row.get(i).map_or("", String::as_str);
        let nature = Nature::parse(cell(self.nature))?;
        let doi = normalize_doi(cell(self.doi));
        let pmid = normalize_pmid(cell(self.pmid));
        if doi.is_none() && pmid.is_none() {
            return None;
        }
        Some(Notice {
            doi,
            pmid,
            nature,
            date: us_date(cell(self.date)),
            reasons: clean_reasons(cell(self.reason).split(';')),
            notice_doi: normalize_doi(cell(self.notice_doi)),
            record: cell(self.record).trim().parse().unwrap_or(0),
        })
    }
}

/// The reasons, without the database's "+" marks, blanks and repeats,
/// each cut to a sane length.
fn clean_reasons<'a>(reasons: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in reasons {
        let r = r.trim().trim_start_matches('+').trim();
        if r.is_empty() || r.chars().any(char::is_control) {
            continue;
        }
        let r: String = r.chars().take(MAX_REASON_CHARS).collect();
        if !out.contains(&r) {
            out.push(r);
        }
        if out.len() == MAX_REASONS {
            break;
        }
    }
    out
}

/// "10/13/2020 0:00" (month first, as the file writes it) as "2020-10-13";
/// none when it is no real day.
fn us_date(s: &str) -> Option<String> {
    let day_part = s.trim().split(' ').next()?;
    let mut parts = day_part.split('/');
    let (m, d, y) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let (m, d, y): (u32, u32, u32) = (m.parse().ok()?, d.parse().ok()?, y.parse().ok()?);
    let iso = format!("{y:04}-{m:02}-{d:02}");
    iso_date(&iso).then_some(iso)
}

/// Whether `s` is a real day written "YYYY-MM-DD", from 1900 to 2999.
fn iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| s.get(r).and_then(|p| p.parse::<u32>().ok());
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1900..3000).contains(&y) && (1..=days).contains(&d)
}

/// A CSV reader for one file of someone else's: RFC 4180 fields (quoted
/// ones may hold commas, doubled quotes and line breaks), CRLF or LF line
/// ends, an optional byte-order mark, and limits on every size. Bytes that
/// are not UTF-8 are read with the replacement character.
struct CsvReader<R> {
    input: R,
    /// Whether the start of the file was passed (the byte-order mark check).
    started: bool,
    /// Bytes read while looking for the byte-order mark that turned out
    /// not to be one; they are read again before the input.
    pending: std::collections::VecDeque<u8>,
}

impl<R: BufRead> CsvReader<R> {
    /// A reader at the start of `input`.
    fn new(input: R) -> Self {
        CsvReader {
            input,
            started: false,
            pending: std::collections::VecDeque::new(),
        }
    }

    /// Reads the next record into `fields`; false at the end of the file.
    /// Blank lines are skipped.
    fn next_record(&mut self, fields: &mut Vec<String>) -> Result<bool, RetractionError> {
        if !self.started {
            self.started = true;
            self.skip_bom()?;
        }
        loop {
            fields.clear();
            let mut field: Vec<u8> = Vec::new();
            let mut record_bytes = 0usize;
            let mut quoted = false;
            // Whether the field was quoted and the closing quote was seen.
            let mut after_quote = false;
            let mut any = false;
            loop {
                let Some(b) = self.byte()? else {
                    // A quote still open means the file was cut: refuse it
                    // rather than keep a half record as if it were whole.
                    if quoted {
                        return Err(RetractionError::Read("aspas sem fechar".into()));
                    }
                    if !any {
                        return Ok(false);
                    }
                    push_field(fields, &mut field)?;
                    break;
                };
                any = true;
                record_bytes += 1;
                if record_bytes > MAX_RECORD {
                    return Err(RetractionError::TooBig("registro"));
                }
                if quoted {
                    if b == b'"' {
                        if self.peek()? == Some(b'"') {
                            self.byte()?;
                            // Both bytes of the doubled quote were read.
                            record_bytes += 1;
                            field.push(b'"');
                        } else {
                            quoted = false;
                            after_quote = true;
                        }
                    } else {
                        field.push(b);
                    }
                } else {
                    match b {
                        b',' => {
                            push_field(fields, &mut field)?;
                            after_quote = false;
                        }
                        b'\n' => {
                            push_field(fields, &mut field)?;
                            break;
                        }
                        b'\r' if self.peek()? == Some(b'\n') => {}
                        b'"' if field.is_empty() && !after_quote => quoted = true,
                        _ => field.push(b),
                    }
                }
                if field.len() > MAX_FIELD {
                    return Err(RetractionError::TooBig("campo"));
                }
            }
            // A line with nothing on it is no record.
            if fields.len() == 1 && fields[0].is_empty() {
                continue;
            }
            return Ok(true);
        }
    }

    /// The buffered bytes, reading more when none are left.
    fn fill(&mut self) -> Result<&[u8], RetractionError> {
        self.input
            .fill_buf()
            .map_err(|e| RetractionError::Read(e.to_string()))
    }

    /// Drops a UTF-8 byte-order mark at the start, even when it arrives
    /// over several reads; other bytes read on the way are kept.
    fn skip_bom(&mut self) -> Result<(), RetractionError> {
        const BOM: &[u8] = b"\xEF\xBB\xBF";
        let mut seen = Vec::new();
        while seen.len() < BOM.len() {
            let Some(b) = self.fill()?.first().copied() else {
                break;
            };
            self.input.consume(1);
            seen.push(b);
            if b != BOM[seen.len() - 1] {
                break;
            }
        }
        if seen != BOM {
            self.pending.extend(seen);
        }
        Ok(())
    }

    /// The next byte, without taking it.
    fn peek(&mut self) -> Result<Option<u8>, RetractionError> {
        if let Some(&b) = self.pending.front() {
            return Ok(Some(b));
        }
        Ok(self.fill()?.first().copied())
    }

    /// Takes the next byte.
    fn byte(&mut self) -> Result<Option<u8>, RetractionError> {
        if let Some(b) = self.pending.pop_front() {
            return Ok(Some(b));
        }
        let b = self.peek()?;
        if b.is_some() {
            self.input.consume(1);
        }
        Ok(b)
    }
}

/// Ends the field being read: adds it to `fields` and starts a new one.
fn push_field(fields: &mut Vec<String>, field: &mut Vec<u8>) -> Result<(), RetractionError> {
    if fields.len() == MAX_FIELDS {
        return Err(RetractionError::TooBig("colunas"));
    }
    fields.push(String::from_utf8_lossy(field).into_owned());
    field.clear();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in the database's format, with invented articles.
    const SAMPLE: &str = "\u{feff}Record ID,Title,Subject,RetractionDate,RetractionDOI,RetractionPubMedID,OriginalPaperDate,OriginalPaperDOI,OriginalPaperPubMedID,RetractionNature,Reason,Notes,\r\n\
1,\"Sono, memória e \"\"café\"\"\",(BLS) Biology;,3/7/2021 0:00,10.5555/notice.1,,1/2/2020 0:00,10.5555/SONO.2020,31234567,Retraction,+Concerns/Issues About Data;+Error in Analyses;,\"linha um\nlinha dois\",\r\n\
2,Outro,,4/1/2022 0:00,,,,10.5555/sono.2020,,Reinstatement,+Investigation by Journal/Publisher;,,\r\n\
3,Corrigido,,5/5/2022 0:00,10.5555/c,,,10.5555/corrigido,,Correction,+Error in Text;,,\r\n\
4,Preocupação,,13/40/2022 0:00,unavailable,,,unavailable,40000001,Expression of concern,,,\r\n\
\r\n\
5,Sem artigo,,1/1/2022 0:00,,,,unavailable,0,Retraction,,,\r\n";

    /// The sample file, read.
    fn sample() -> Retractions {
        Retractions::read_csv(SAMPLE.as_bytes(), "2026-12-11").unwrap()
    }

    /// A reference with only this DOI and PMID.
    fn with(doi: &str, pmid: Option<&str>) -> Reference {
        let mut r = Reference {
            doi: doi.into(),
            ..Default::default()
        };
        if let Some(p) = pmid {
            r.extra.insert("PMID".into(), p.into());
        }
        r
    }

    #[test]
    fn reads_the_kinds_kept_and_skips_the_rest() {
        let idx = sample();
        // The correction and the row with no article are left out.
        assert_eq!(idx.len(), 3);
        assert_eq!(idx.fetched(), "2026-12-11");
        let found = idx.for_reference(&with("https://doi.org/10.5555/Sono.2020", None));
        assert_eq!(found.len(), 2);
        let first = found[0];
        assert_eq!(first.nature, Nature::Retraction);
        assert_eq!(first.date.as_deref(), Some("2021-03-07"));
        assert_eq!(
            first.reasons,
            ["Concerns/Issues About Data", "Error in Analyses"]
        );
        assert_eq!(first.notice_doi.as_deref(), Some("10.5555/notice.1"));
        assert_eq!(first.pmid.as_deref(), Some("31234567"));
        assert_eq!(first.record, 1);
        assert_eq!(found[1].nature, Nature::Reinstatement);
        assert!(
            idx.for_reference(&with("10.5555/corrigido", None))
                .is_empty()
        );
    }

    #[test]
    fn finds_by_pmid_once_and_reads_no_bad_date() {
        let idx = sample();
        // Both identifiers point at the same notice: it is listed once.
        let r = with("10.5555/sono.2020", Some("31234567"));
        assert_eq!(idx.for_reference(&r).len(), 2);
        let concern = idx.for_reference(&with("", Some("PMID: 40000001")));
        assert_eq!(concern.len(), 1);
        assert_eq!(concern[0].nature, Nature::ExpressionOfConcern);
        assert_eq!(concern[0].date, None);
        assert_eq!(concern[0].notice_doi, None);
        assert!(idx.for_reference(&with("", None)).is_empty());
    }

    #[test]
    fn the_saved_index_reads_back_the_same() {
        let idx = sample();
        let back = Retractions::from_json(&idx.to_json()).unwrap();
        assert_eq!(back.len(), idx.len());
        assert_eq!(back.fetched(), "2026-12-11");
        let r = with("10.5555/sono.2020", None);
        assert_eq!(back.for_reference(&r), idx.for_reference(&r));
        assert_eq!(
            Retractions::from_json("{}").unwrap_err(),
            RetractionError::BadIndex
        );
        let other = idx.to_json().replace("\"version\":1", "\"version\":9");
        assert_eq!(
            Retractions::from_json(&other).unwrap_err(),
            RetractionError::BadIndex
        );
    }

    /// Hands out its bytes one at a time, like a slow network.
    struct Trickle<'a>(&'a [u8]);

    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let Some((&b, rest)) = self.0.split_first() else {
                return Ok(0);
            };
            if buf.is_empty() {
                return Ok(0);
            }
            buf[0] = b;
            self.0 = rest;
            Ok(1)
        }
    }

    #[test]
    fn a_byte_order_mark_split_across_reads_is_still_dropped() {
        let idx = Retractions::read_csv(Trickle(SAMPLE.as_bytes()), "2026-12-11").unwrap();
        assert_eq!(idx.len(), sample().len());
        // Bytes that only start like the mark are kept.
        let header = "\u{ef}Record ID";
        assert!(Retractions::read_csv(Trickle(header.as_bytes()), "2026-12-11").is_err());
    }

    #[test]
    fn a_saved_doi_keeps_its_escape_and_an_empty_index_is_refused() {
        let csv = "Record ID,RetractionDate,RetractionDOI,OriginalPaperDOI,OriginalPaperPubMedID,RetractionNature,Reason\n\
                   1,1/1/2020,,10.5555/x%2523y,,Retraction,a\n";
        let idx = Retractions::read_csv(csv.as_bytes(), "2026-12-11").unwrap();
        let back = Retractions::from_json(&idx.to_json()).unwrap();
        // The CSV named "x%23y"; "x#y" is another work, before and after.
        for db in [&idx, &back] {
            assert_eq!(db.for_reference(&with("10.5555/x#y", None)).len(), 0);
            assert_eq!(db.notices[0].doi.as_deref(), Some("10.5555/x%23y"));
        }
        let empty = r#"{"version":1,"fetched":"2026-12-11","reasons":[],"notices":[]}"#;
        assert_eq!(
            Retractions::from_json(empty).unwrap_err(),
            RetractionError::BadIndex
        );
        assert!(Retractions::is_day("2024-02-29"));
        assert!(!Retractions::is_day("2026-02-30"));
    }

    #[test]
    fn a_saved_index_is_checked_like_the_file() {
        let text = r#"{"version":1,"fetched":"ontem","reasons":["","x\u0007","+ok"],"notices":[
            ["não é DOI",null,"retraction",null,[],null,1],
            ["10.5555/B",null,"retraction",null,[],null,3],
            ["10.5555/a",null,"retraction","2021-02-30",[0,1,2,99],"10.12/x",2],
            ["10.1000/",null,"retraction",null,[],null,4],
            ["10.12/x",null,"retraction",null,[],null,5],
            ["10.5555/c",null,"retraction",null,[],"10.1000/",6],
            ["10.5555/d",null,"retraction",null,[],"10.5555/n",7]
        ]}"#;
        let idx = Retractions::from_json(text).unwrap();
        // "10.1000/" (no suffix) and "10.12/x" (registrant too short) are
        // refused as normalize_doi refuses them, in either field.
        assert_eq!(idx.len(), 3);
        assert_eq!(idx.fetched(), "");
        let found = idx.for_reference(&with("10.5555/a", None));
        assert_eq!(found[0].date, None);
        assert_eq!(found[0].reasons, ["ok"]);
        assert_eq!(found[0].notice_doi, None);
        let c = idx.for_reference(&with("10.5555/c", None));
        assert_eq!(c[0].notice_doi, None);
        let d = idx.for_reference(&with("10.5555/d", None));
        assert_eq!(d[0].notice_doi.as_deref(), Some("10.5555/n"));
    }

    #[test]
    fn a_file_without_the_columns_is_refused() {
        let err = Retractions::read_csv(&b"a,b\n1,2\n"[..], "2026-12-11").unwrap_err();
        assert_eq!(err, RetractionError::MissingColumn("Record ID"));
        let err = Retractions::read_csv(&b""[..], "2026-12-11").unwrap_err();
        assert_eq!(err, RetractionError::MissingColumn("Record ID"));
    }

    #[test]
    fn limits_hold_on_a_hostile_file() {
        let header = "Record ID,RetractionDate,RetractionDOI,OriginalPaperDOI,OriginalPaperPubMedID,RetractionNature,Reason\n";
        let long = format!("{header}1,\"{}", "a".repeat(MAX_FIELD + 1));
        assert_eq!(
            Retractions::read_csv(long.as_bytes(), "2026-12-11").unwrap_err(),
            RetractionError::TooBig("campo")
        );
        let wide = format!("{header}{}\n", ",".repeat(MAX_FIELDS + 1));
        assert_eq!(
            Retractions::read_csv(wide.as_bytes(), "2026-12-11").unwrap_err(),
            RetractionError::TooBig("colunas")
        );
        // A quote still open at the end means a cut file: refused, even
        // after good rows.
        let cut = format!(
            "{header}1,1/1/2020,,10.5555/x,,Retraction,a\n2,1/1/2020,,10.5555/y,,Retraction,\"sem fim"
        );
        assert!(matches!(
            Retractions::read_csv(cut.as_bytes(), "2026-12-11"),
            Err(RetractionError::Read(_))
        ));
        // Invalid UTF-8 is read with the replacement character, and a last
        // record without a line break counts.
        let mut odd = format!("{header}1,1/1/2020,,10.5555/x,,Retraction,\"fim\"").into_bytes();
        odd.extend_from_slice(b"\xff\xfe");
        let idx = Retractions::read_csv(odd.as_slice(), "2026-12-11").unwrap();
        assert_eq!(idx.len(), 1);
        assert_eq!(
            idx.for_reference(&with("10.5555/x", None))[0].reasons.len(),
            1
        );
        // Doubled quotes count both bytes toward the record limit.
        let quotes = format!(
            "{header}1,\"{}\",\"{}\",\"{}\"\n",
            "\"\"".repeat(MAX_RECORD / 6 + 1),
            "\"\"".repeat(MAX_RECORD / 6 + 1),
            "\"\"".repeat(MAX_RECORD / 6 + 1)
        );
        assert_eq!(
            Retractions::read_csv(quotes.as_bytes(), "2026-12-11").unwrap_err(),
            RetractionError::TooBig("registro")
        );
    }

    #[test]
    fn dates_are_read_month_first_and_checked() {
        assert_eq!(us_date("10/13/2020 0:00").as_deref(), Some("2020-10-13"));
        assert_eq!(us_date("2/29/2024").as_deref(), Some("2024-02-29"));
        assert_eq!(us_date("2/29/2023"), None);
        assert_eq!(us_date("13/1/2020"), None);
        assert_eq!(us_date("1/1/2020/1"), None);
        assert_eq!(us_date(""), None);
        assert!(!iso_date("2020-1-01"));
    }
}
