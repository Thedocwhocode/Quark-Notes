//! The structured summary of an article: a fixed outline, chosen by the
//! kind of study, whose fields each point at the page and the words of the
//! PDF they came from.
//!
//! The outlines are the ones evidence-based practice already uses to frame
//! a study, so a reader finds the same boxes in every article:
//! - a trial of an intervention: PICOT (population, intervention,
//!   comparison, outcome, time);
//! - an observational study of an exposure: PECO;
//! - a study of a diagnostic test: PIRD (population, index test, reference
//!   standard, diagnosis);
//! - a qualitative study: SPIDER (sample, phenomenon of interest, design,
//!   evaluation, research type);
//! - a scoping review: PCC (population, concept, context);
//! - a systematic review frames its question as PICOT too, as PRISMA does;
//! - anything else (outside health, a narrative review, a case report):
//!   objective, method, results and conclusion.
//!
//! The summary sits in the note's element map, beside the record, so it
//! is encrypted and synced with the note and the note's text stays the
//! person's. [`SUMMARY_ELEMENT`] names its outline; each field has its own
//! entries under it, one for what the reading found and one for the
//! person's correction (see [`read_key`] and [`mine_key`]). Kept apart, a
//! reading on one device and a correction on another, or corrections of
//! two fields, all survive when the devices sync; a single value for the
//! whole summary would keep only the last one written. A field with no
//! text is "not found": the reader that filled it (the local model, see
//! `qn_ask::summary`) found nothing the pages back up, and nothing is made
//! up in its place. The person can correct any field; a field they
//! corrected is theirs and a new reading of the same outline leaves it as
//! it is.

use serde::{Deserialize, Serialize};

use crate::{CoreError, Result, Workspace};

/// Where a note keeps its structured summary's outline; the fields sit
/// under it (see [`read_key`]).
pub const SUMMARY_ELEMENT: &str = "summary";

/// The entry of what a reading of `outline` found for `key`.
pub fn read_key(outline: Outline, key: &str) -> String {
    format!("{SUMMARY_ELEMENT}/{}/read/{key}", outline.code())
}

/// The entry of the person's correction of `key` in `outline`.
pub fn mine_key(outline: Outline, key: &str) -> String {
    format!("{SUMMARY_ELEMENT}/{}/mine/{key}", outline.code())
}
/// The longest text kept in one field, in characters.
pub const MAX_FIELD_TEXT: usize = 600;
/// The longest excerpt kept for one field, in characters.
pub const MAX_QUOTE: usize = 400;
/// The highest page number a field may point at.
pub const MAX_PAGE: u32 = 10_000;

/// The outline a summary follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outline {
    Picot,
    Peco,
    Pird,
    Spider,
    Pcc,
    /// Objective, method, results and conclusion.
    Omrc,
}

impl Outline {
    pub const ALL: [Outline; 6] = [
        Outline::Picot,
        Outline::Peco,
        Outline::Pird,
        Outline::Spider,
        Outline::Pcc,
        Outline::Omrc,
    ];

    /// The code kept in the note and used by the window.
    pub fn code(self) -> &'static str {
        match self {
            Outline::Picot => "picot",
            Outline::Peco => "peco",
            Outline::Pird => "pird",
            Outline::Spider => "spider",
            Outline::Pcc => "pcc",
            Outline::Omrc => "omrc",
        }
    }

    /// The outline a code names, ignoring case and spaces around it.
    pub fn parse(code: &str) -> Option<Self> {
        let code = code.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|o| o.code() == code)
    }

    /// The fields, in the order the outline names them.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Outline::Picot => &[
                "population",
                "intervention",
                "comparison",
                "outcome",
                "time",
            ],
            Outline::Peco => &["population", "exposure", "comparison", "outcome"],
            Outline::Pird => &[
                "population",
                "index_test",
                "reference_standard",
                "diagnosis",
            ],
            Outline::Spider => &[
                "sample",
                "phenomenon",
                "design",
                "evaluation",
                "research_type",
            ],
            Outline::Pcc => &["population", "concept", "context"],
            Outline::Omrc => &["objective", "method", "results", "conclusion"],
        }
    }

    /// The outline for a kind of study, by its code in the record
    /// ([`crate::STUDY_KEY`]); an unknown or missing kind gets the general
    /// one.
    pub fn for_study(code: Option<&str>) -> Self {
        match code.map(|c| c.trim().to_ascii_lowercase()).as_deref() {
            Some("intervention" | "systematic-review") => Outline::Picot,
            Some("observational") => Outline::Peco,
            Some("diagnostic") => Outline::Pird,
            Some("qualitative") => Outline::Spider,
            Some("scoping-review") => Outline::Pcc,
            _ => Outline::Omrc,
        }
    }
}

/// One field of a summary.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryField {
    pub key: String,
    /// What the field says; empty when it was not found.
    #[serde(default)]
    pub text: String,
    /// The page of the PDF the excerpt is printed on (the first is 1).
    #[serde(default)]
    pub page: Option<u32>,
    /// The words of that page the field was taken from.
    #[serde(default)]
    pub quote: String,
    /// The person wrote or corrected this field.
    #[serde(default)]
    pub by_person: bool,
}

impl SummaryField {
    /// A field with nothing found.
    pub fn missing(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            ..Default::default()
        }
    }

    /// Whether the field has any text.
    pub fn found(&self) -> bool {
        !self.text.trim().is_empty()
    }
}

/// A structured summary: its outline and one field for each of the
/// outline's keys, in the outline's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Summary {
    #[serde(serialize_with = "outline_code")]
    pub outline: Outline,
    pub fields: Vec<SummaryField>,
}

// serde's `serialize_with` hands the field by reference, small as it is.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn outline_code<S: serde::Serializer>(o: &Outline, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_str(o.code())
}

/// The outline entry as stored: the outline by its code.
#[derive(Serialize, Deserialize)]
struct StoredOutline {
    outline: String,
}

/// What a reading found for one field, as stored.
#[derive(Serialize, Deserialize)]
struct StoredRead {
    #[serde(default)]
    text: String,
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    quote: String,
}

/// The person's correction of one field, as stored.
#[derive(Serialize, Deserialize)]
struct StoredMine {
    #[serde(default)]
    text: String,
}

impl Summary {
    /// `fields` put in the outline's shape: one field per key, in order,
    /// each value clipped to the limits; a key the outline does not have
    /// is dropped, and a key it has but `fields` lacks is "not found".
    pub fn shaped(outline: Outline, fields: Vec<SummaryField>) -> Self {
        let fields = outline
            .keys()
            .iter()
            .map(|key| {
                fields
                    .iter()
                    .find(|f| f.key == *key)
                    .map(|f| clean(key, f))
                    .unwrap_or_else(|| SummaryField::missing(key))
            })
            .collect();
        Self { outline, fields }
    }

    /// The field with this key, if the outline has it.
    pub fn field(&self, key: &str) -> Option<&SummaryField> {
        self.fields.iter().find(|f| f.key == key)
    }

    /// The summary from the note's element map: the outline its entry
    /// names, and each field from its entries, the person's correction
    /// over what the reading found. An outline this version does not know
    /// (or a damaged entry) counts as no summary; a damaged field entry
    /// counts as not there.
    fn from_elements(elements: &[(String, String)]) -> Option<Self> {
        let get = |k: &str| elements.iter().find(|(id, _)| id == k).map(|(_, v)| v);
        let stored: StoredOutline = serde_json::from_str(get(SUMMARY_ELEMENT)?).ok()?;
        let outline = Outline::parse(&stored.outline)?;
        let fields = outline
            .keys()
            .iter()
            .map(|key| {
                let read: Option<StoredRead> =
                    get(&read_key(outline, key)).and_then(|j| serde_json::from_str(j).ok());
                let mine: Option<StoredMine> =
                    get(&mine_key(outline, key)).and_then(|j| serde_json::from_str(j).ok());
                let read = read.map_or_else(
                    || SummaryField::missing(key),
                    |r| SummaryField {
                        key: (*key).to_owned(),
                        text: r.text,
                        page: r.page,
                        quote: r.quote,
                        by_person: false,
                    },
                );
                match mine {
                    // The person cleared it: "not found", nothing to point at.
                    Some(m) if m.text.trim().is_empty() => SummaryField {
                        by_person: true,
                        ..SummaryField::missing(key)
                    },
                    // Where the reading found it is still shown.
                    Some(m) => SummaryField {
                        text: m.text,
                        by_person: true,
                        ..read
                    },
                    None => read,
                }
            })
            .collect();
        Some(Self::shaped(outline, fields))
    }
}

/// `f` held to the limits, under `key`. An excerpt with no page, or a page
/// with no excerpt, cannot point anywhere, so both go.
fn clean(key: &str, f: &SummaryField) -> SummaryField {
    let text = clip(&f.text, MAX_FIELD_TEXT);
    let quote = clip(&f.quote, MAX_QUOTE);
    let page = f.page.filter(|p| (1..=MAX_PAGE).contains(p));
    let (page, quote) = match (page, quote.is_empty()) {
        (Some(p), false) if !text.is_empty() => (Some(p), quote),
        _ => (None, String::new()),
    };
    SummaryField {
        key: key.to_owned(),
        text,
        page,
        quote,
        by_person: f.by_person,
    }
}

/// Whitespace runs in a line made one space, blank lines dropped, the
/// lines the person wrote kept, and the whole cut at `max` characters.
fn clip(s: &str, max: usize) -> String {
    let lines: Vec<String> = s
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n").chars().take(max).collect()
}

impl Workspace {
    /// The note's structured summary, if it has one.
    pub fn summary(&mut self, id: &str) -> Result<Option<Summary>> {
        let elements = self.peek_doc(id, |d| {
            d.canvas_elements()
                .into_iter()
                .filter(|(k, _)| {
                    k == SUMMARY_ELEMENT || k.starts_with(&format!("{SUMMARY_ELEMENT}/"))
                })
                .collect::<Vec<_>>()
        })?;
        Ok(Summary::from_elements(&elements))
    }

    /// Keeps a new reading as the note's summary. When the note already
    /// has a summary of the same outline, each field the person corrected
    /// stays as they left it; every other field takes the new reading. A
    /// summary of another outline is replaced whole, the person's
    /// corrections with it. Written as one change. Hands back what is
    /// kept.
    pub fn keep_summary(&mut self, id: &str, read: &Summary) -> Result<Summary> {
        self.ensure_writable(id)?;
        let read = Summary::shaped(read.outline, read.fields.clone());
        let outline = read.outline;
        let mut puts = vec![(
            SUMMARY_ELEMENT.to_owned(),
            serde_json::to_string(&StoredOutline {
                outline: outline.code().to_owned(),
            })?,
        )];
        let mut removes = Vec::new();
        for f in &read.fields {
            let key = read_key(outline, &f.key);
            if f.found() {
                let stored = StoredRead {
                    text: f.text.clone(),
                    page: f.page,
                    quote: f.quote.clone(),
                };
                puts.push((key, serde_json::to_string(&stored)?));
            } else {
                removes.push(key);
            }
        }
        // Another outline's entries (an older summary, corrections
        // included) go.
        let mine = format!("{SUMMARY_ELEMENT}/{}/", outline.code());
        let others: Vec<String> = self.peek_doc(id, |d| {
            d.canvas_elements()
                .into_iter()
                .map(|(k, _)| k)
                .filter(|k| k.starts_with(&format!("{SUMMARY_ELEMENT}/")) && !k.starts_with(&mine))
                .collect()
        })?;
        removes.extend(others);
        self.canvas_apply(id, &puts, &removes)?;
        self.summary(id)?
            .ok_or_else(|| CoreError::NotFound(format!("summary of note {id}")))
    }

    /// The person's correction of one field: its new text (empty to mark
    /// it "not found"), its line breaks kept. The page and the excerpt the
    /// reading found stay, so the person still sees where it came from; a
    /// field the reading left empty has none. Hands back the summary as
    /// kept.
    pub fn correct_summary(&mut self, id: &str, key: &str, text: &str) -> Result<Summary> {
        self.ensure_writable(id)?;
        let summary = self
            .summary(id)?
            .ok_or_else(|| CoreError::NotFound(format!("summary of note {id}")))?;
        if summary.field(key).is_none() {
            return Err(CoreError::Invalid(format!(
                "the summary has no field {key:?}"
            )));
        }
        let stored = StoredMine {
            text: clip(text, MAX_FIELD_TEXT),
        };
        self.canvas_put(
            id,
            &mine_key(summary.outline, key),
            &serde_json::to_string(&stored)?,
        )?;
        self.summary(id)?
            .ok_or_else(|| CoreError::NotFound(format!("summary of note {id}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(key: &str, text: &str, page: Option<u32>, quote: &str) -> SummaryField {
        SummaryField {
            key: key.into(),
            text: text.into(),
            page,
            quote: quote.into(),
            by_person: false,
        }
    }

    #[test]
    fn each_kind_of_study_gets_its_outline() {
        assert_eq!(Outline::for_study(Some("intervention")), Outline::Picot);
        assert_eq!(Outline::for_study(Some("observational")), Outline::Peco);
        assert_eq!(Outline::for_study(Some("diagnostic")), Outline::Pird);
        assert_eq!(Outline::for_study(Some("qualitative")), Outline::Spider);
        assert_eq!(Outline::for_study(Some("scoping-review")), Outline::Pcc);
        assert_eq!(
            Outline::for_study(Some("systematic-review")),
            Outline::Picot
        );
        assert_eq!(Outline::for_study(Some("other")), Outline::Omrc);
        assert_eq!(Outline::for_study(Some("nonsense")), Outline::Omrc);
        assert_eq!(Outline::for_study(None), Outline::Omrc);
        for o in Outline::ALL {
            assert_eq!(Outline::parse(o.code()), Some(o));
        }
        assert_eq!(Outline::keys(Outline::Picot).len(), 5);
        assert_eq!(Outline::parse("PICOT "), Some(Outline::Picot));
        assert_eq!(Outline::parse("pico"), None);
    }

    #[test]
    fn a_summary_takes_its_outlines_shape() {
        let s = Summary::shaped(
            Outline::Pcc,
            vec![
                f("context", "  primary\n care  ", Some(2), "in primary care"),
                f("intervention", "not a PCC field", Some(1), "x"),
                f("population", "adults", None, "adults aged"),
                f("concept", "", Some(3), "an excerpt with no text"),
                f("population", "a second one", Some(1), "ignored"),
            ],
        );
        let keys: Vec<&str> = s.fields.iter().map(|f| f.key.as_str()).collect();
        assert_eq!(keys, ["population", "concept", "context"]);
        // An excerpt with no page points nowhere: it goes.
        assert_eq!(s.fields[0], f("population", "adults", None, ""));
        // No text: "not found", with nothing to point at.
        assert_eq!(s.fields[1], SummaryField::missing("concept"));
        assert!(!s.fields[1].found());
        assert_eq!(
            s.fields[2],
            // The lines written are kept, their spaces made one.
            f("context", "primary\ncare", Some(2), "in primary care")
        );
        let long = Summary::shaped(
            Outline::Pcc,
            vec![f("context", &"a".repeat(2000), Some(99_999), "b")],
        );
        assert_eq!(long.fields[2].text.chars().count(), MAX_FIELD_TEXT);
        assert_eq!(long.fields[2].page, None);
    }

    #[test]
    fn a_stored_summary_that_no_longer_reads_counts_as_none() {
        let e = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert_eq!(Summary::from_elements(&e(&[("summary", "not json")])), None);
        assert_eq!(
            Summary::from_elements(&e(&[("summary", r#"{"outline":"future"}"#)])),
            None
        );
        assert_eq!(Summary::from_elements(&e(&[("csl", "{}")])), None);
        let s = Summary::from_elements(&e(&[
            ("summary", r#"{"outline":"omrc"}"#),
            ("summary/omrc/read/method", "damaged"),
            (
                "summary/omrc/read/results",
                r#"{"text":"Lower","page":2,"quote":"was lower"}"#,
            ),
            ("summary/omrc/mine/conclusion", r#"{"text":""}"#),
            // Another outline's entries are not this summary's.
            (
                "summary/pcc/read/objective",
                r#"{"text":"x","page":1,"quote":"x"}"#,
            ),
        ]))
        .unwrap();
        assert_eq!(s.fields.len(), 4);
        assert!(!s.field("objective").unwrap().found());
        assert!(!s.field("method").unwrap().found());
        assert_eq!(
            s.field("results").unwrap(),
            &f("results", "Lower", Some(2), "was lower")
        );
        let cleared = s.field("conclusion").unwrap();
        assert!(cleared.by_person && !cleared.found());
    }
}
