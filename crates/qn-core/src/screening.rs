//! The screening of a systematic review (phase 16, deliverable 3): the
//! records a search found, brought in from the files the databases export
//! (RIS or BibTeX), with the duplicates left out, each record included or
//! excluded, first by title and abstract and then by its full text, and
//! the PRISMA 2020 flow diagram with the count of every step.
//!
//! A screening lives in the note's element map, one value per field, as
//! the matrix does ([`crate::matrix`]), so two devices that decide
//! different records keep both:
//!
//! - `title`: the screening's title;
//! - `s:<src>:name`, `s:<src>:date`, `s:<src>:format`, `s:<src>:found`,
//!   `s:<src>:at`: a search (a database and the day it was run), the
//!   file's format, how many records the file held and its place in the
//!   list; `s:<src>:gone` once removed for good;
//! - `r:<rec>:note`, `r:<rec>:at`: a record and the article note of the
//!   library it is for, with its place; `r:<rec>:dup` when the person
//!   marked it a duplicate the import missed;
//! - `h:<src>:<rec>`: search `src` found record `rec` (a record found by
//!   two searches has two of these, and counts once);
//! - `x:<reason>:label`, `x:<reason>:rank`: a reason for excluding,
//!   `x:<reason>:gone` once removed;
//! - `d:<reviewer>:<stage>:<rec>`: a reviewer's decision on a record at a
//!   stage (`ta`, title and abstract; `ft`, full text), as `{v, why}`.
//!
//! Each decision is kept under the reviewer who made it, so two people
//! who screen the same records keep their own decisions; the outcome of
//! a record is what they agree on (deliverable 3b adds the blind screening,
//! the agreement index and the resolution of a disagreement).
//!
//! Analogy: the sorting table of a review. Every search pours its cards
//! onto the table; a card that is already there goes on the pile of
//! repeats. Each remaining card then passes two gates, the title and
//! abstract first and the full text after, and every card turned away
//! carries a slip with the reason. The PRISMA diagram is the count of each
//! pile, and the piles always add up to the cards poured.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use crate::keyed::prelude::*;
use crate::keyed::{Items, MAX_ID};
use crate::matrix::{MatrixArticle, valid_note};
use crate::sheet::{Cell, csv};

/// Most searches a screening holds.
pub const MAX_SCREENING_SOURCES: usize = 50;
/// Most records a screening holds: several large searches.
pub const MAX_SCREENING_RECORDS: usize = 10_000;
/// Most reasons for excluding.
pub const MAX_SCREENING_REASONS: usize = 40;
/// Longest title, in characters.
pub const MAX_SCREENING_TITLE: usize = 200;
/// Longest name of a search (the database), in characters.
pub const MAX_SOURCE_NAME: usize = 120;
/// Longest reason for excluding, in characters.
pub const MAX_REASON_LABEL: usize = 120;
/// Most changes one save may carry: an import's records, and some room.
pub const MAX_SCREENING_OPS: usize = crate::library::MAX_IMPORT_REFS + 100;
/// Longest label of a diagram or a file heading, in characters: the window
/// sends them, and a longer one would only break the drawing.
const MAX_LABEL: usize = 120;

/// The two stages of the screening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// Title and abstract.
    Ta,
    /// Full text.
    Ft,
}

impl Stage {
    /// The stage as its key writes it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Ta => "ta",
            Self::Ft => "ft",
        }
    }

    /// The stage a key names, if any.
    fn parse(s: &str) -> Option<Self> {
        match s {
            "ta" => Some(Self::Ta),
            "ft" => Some(Self::Ft),
            _ => None,
        }
    }
}

/// What a reviewer decided on a record at one stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Include,
    Exclude,
    /// Not sure yet: the record waits.
    Maybe,
    /// The full text could not be had (full-text stage only).
    Missing,
}

/// One reviewer's decision, with the reason when it excludes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Vote {
    pub verdict: Verdict,
    /// The id of the reason for excluding; empty otherwise.
    pub reason: String,
}

/// A decision as stored, in short keys: many thousands of them may be kept.
#[derive(Serialize, Deserialize)]
struct Stored {
    v: Verdict,
    #[serde(default)]
    why: String,
}

impl Vote {
    /// The decision's stored JSON.
    fn json(&self) -> Result<String> {
        let stored = Stored {
            v: self.verdict,
            why: self.reason.clone(),
        };
        Ok(serde_json::to_string(&stored)?)
    }
}

/// Where a record stands at one stage, all reviewers taken together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Nobody decided yet.
    Pending,
    Include,
    Exclude,
    Maybe,
    Missing,
    /// The reviewers do not agree.
    Conflict,
}

/// One stage of one record as the editor shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StageState {
    /// This reviewer's decision, if they made one.
    pub mine: Option<Vote>,
    /// What all the reviewers' decisions come to.
    pub outcome: Outcome,
    /// The reason of an exclusion all agree on (the first reviewer's when
    /// they give different reasons); empty otherwise.
    pub reason: String,
    /// How many reviewers decided.
    pub voters: usize,
}

/// One record as the editor shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreeningRecord {
    pub id: String,
    pub note: String,
    pub article: MatrixArticle,
    /// The searches that found it, in their order.
    pub sources: Vec<String>,
    /// Marked a duplicate by the person: out of the screening.
    pub duplicate: bool,
    pub ta: StageState,
    /// The full-text stage, once the record passed the first.
    pub ft: Option<StageState>,
}

/// One search as the editor shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreeningSource {
    pub id: String,
    pub name: String,
    /// The day the search was run (`YYYY-MM-DD`), if given.
    pub date: String,
    /// "bibtex", "ris" or "csl-json".
    pub format: String,
    /// How many records the file held.
    pub found: u32,
}

/// One reason for excluding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreeningReason {
    pub id: String,
    pub label: String,
}

/// One database of the diagram and what it found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PrismaSource {
    pub name: String,
    pub found: u32,
}

/// One reason of the full-text exclusions and how many it excluded. An
/// empty id is for exclusions whose reason was removed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PrismaReason {
    pub id: String,
    pub label: String,
    pub count: u32,
}

/// The counts of the PRISMA 2020 flow diagram. They always close:
/// `identified - duplicates = screened`,
/// `screened - ta_excluded - ta_pending = sought`,
/// `sought - not_retrieved = assessed`,
/// `assessed - ft_excluded_total - ft_pending = included`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Prisma {
    pub sources: Vec<PrismaSource>,
    /// Records the searches found, all files together.
    pub identified: u32,
    /// Records left out as repeats, by the import or by the person.
    pub duplicates: u32,
    pub screened: u32,
    /// Excluded by title and abstract.
    pub ta_excluded: u32,
    /// Not yet past the first stage: undecided, "maybe" or in conflict.
    pub ta_pending: u32,
    /// Full texts sought: records included by title and abstract.
    pub sought: u32,
    pub not_retrieved: u32,
    pub assessed: u32,
    pub ft_excluded: Vec<PrismaReason>,
    pub ft_excluded_total: u32,
    pub ft_pending: u32,
    pub included: u32,
}

/// A whole screening.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreeningView {
    pub title: String,
    /// This vault's reviewer id: the key its decisions are kept under.
    pub me: String,
    pub sources: Vec<ScreeningSource>,
    pub reasons: Vec<ScreeningReason>,
    pub records: Vec<ScreeningRecord>,
    pub prisma: Prisma,
}

/// One change to a screening. `after` places a reason after the one it
/// names; without it, it goes first.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ScreeningOp {
    SetTitle {
        title: String,
    },
    AddReason {
        id: String,
        label: String,
        #[serde(default)]
        after: Option<String>,
    },
    SetReason {
        id: String,
        label: String,
    },
    MoveReason {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    /// Removes a reason for good; exclusions that gave it count under
    /// "no reason".
    RemoveReason {
        id: String,
    },
    /// This reviewer's decision on `record` at `stage`, or none to take it
    /// back. The reviewer is the vault's own (see [`Workspace::screening_apply`]),
    /// never read from a window's JSON, so no window can decide as someone
    /// else.
    Decide {
        stage: Stage,
        record: String,
        #[serde(default)]
        verdict: Option<Verdict>,
        #[serde(default)]
        reason: String,
        #[serde(skip_deserializing)]
        reviewer: String,
    },
    /// Marks a record a duplicate the import missed, or takes the mark off.
    MarkDuplicate {
        record: String,
        duplicate: bool,
    },
    /// Renames a search or changes its day.
    SetSource {
        id: String,
        name: String,
        #[serde(default)]
        date: String,
    },
    /// Removes a search for good, and the records only it found, with
    /// their decisions. The articles stay in the library.
    RemoveSource {
        id: String,
    },
    /// A search brought in by an import. Only the app writes it (see
    /// [`Workspace::screening_import`]): the counts of the diagram rest on
    /// it, so no window may write its own.
    #[serde(skip_deserializing)]
    AddSource {
        id: String,
        name: String,
        date: String,
        format: String,
        found: u32,
    },
    /// A record an import brought for article `note`, found by search
    /// `source`. Only the app writes it, as [`ScreeningOp::AddSource`].
    #[serde(skip_deserializing)]
    AddRecord {
        id: String,
        note: String,
        source: String,
    },
    /// Search `source` found record `record` again: one record, counted
    /// once. Only the app writes it.
    #[serde(skip_deserializing)]
    Found {
        source: String,
        record: String,
    },
}

/// A search as read from the element map.
#[derive(Clone, Debug)]
struct Source {
    name: String,
    date: String,
    format: String,
    found: u32,
    at: u64,
}

/// A record as read from the element map.
#[derive(Clone, Debug)]
struct Record {
    note: String,
    at: u64,
    dup: bool,
}

/// A reason as read from the element map.
#[derive(Clone, Debug)]
struct Reason {
    label: String,
    rank: String,
}

/// Where a decision is and who made it: record, stage and reviewer, in
/// that order so a record's decisions sit together, sorted by reviewer.
type DecisionKey = (String, Stage, String);

/// A screening read from its element map, changed op by op while a save
/// is checked, so every op sees the ones before it.
#[derive(Debug, Default)]
struct Model {
    title: String,
    sources: HashMap<String, Source>,
    gone_sources: HashSet<String>,
    /// Every stored record, found by a live search or not.
    records: HashMap<String, Record>,
    /// Which searches found each record, by record.
    hits: HashMap<String, BTreeSet<String>>,
    reasons: HashMap<String, Reason>,
    gone_reasons: HashSet<String>,
    decisions: BTreeMap<DecisionKey, Vote>,
}

/// The works an import has seen, each with what stands for it (a note,
/// or nothing), to tell whether a reference is one of them: the same
/// DOI, or the same title, year and first author when one of the two
/// copies has no DOI, as databases often leave it out. Two copies with
/// different DOIs stay two works.
struct Works<T> {
    /// By fingerprint: the DOI, or the title key without one.
    by_print: HashMap<String, T>,
    /// By title key, each copy with whether it had a DOI.
    by_title: HashMap<String, Vec<(bool, T)>>,
}

impl<T> Default for Works<T> {
    /// No work seen yet.
    fn default() -> Self {
        Self {
            by_print: HashMap::new(),
            by_title: HashMap::new(),
        }
    }
}

impl<T: Clone> Works<T> {
    /// What stands for the work `r` is a copy of, if seen. A reference
    /// with neither a DOI nor a title is never taken for another.
    fn find(&self, r: &qn_cite::Reference) -> Option<T> {
        if let Some(t) = self.by_print.get(&r.fingerprint()?) {
            return Some(t.clone());
        }
        let doi = qn_cite::normalize_doi(&r.doi).is_some();
        self.by_title
            .get(&r.title_key()?)?
            .iter()
            .find(|(other, _)| !doi || !other)
            .map(|(_, t)| t.clone())
    }

    /// Remembers `r` as a copy of the work `t` stands for. Always true,
    /// so it can end a filter that keeps the first copy.
    fn add(&mut self, r: &qn_cite::Reference, t: T) -> bool {
        let doi = qn_cite::normalize_doi(&r.doi).is_some();
        if let Some(title) = r.title_key() {
            self.by_title
                .entry(title)
                .or_default()
                .push((doi, t.clone()));
        }
        if let Some(print) = r.fingerprint() {
            self.by_print.entry(print).or_insert(t);
        }
        true
    }
}

/// Refuses an op with a short reason, the same way for every check.
fn bad(why: &str) -> CoreError {
    CoreError::Invalid(format!("{}: {why}", Model::NAME))
}

/// Whether `s` is a real day as `YYYY-MM-DD` (or empty: no day given),
/// read as the planner reads a task's day, so no 31 of February.
fn valid_date(s: &str) -> bool {
    s.is_empty() || s.parse::<qn_planner::Date>().is_ok()
}

/// What `votes` (every reviewer's decision at one stage) come to: the
/// verdict all share, with the first reviewer's reason when they exclude,
/// or a conflict.
fn outcome_of(votes: &[&Vote]) -> (Outcome, String) {
    let Some(first) = votes.first() else {
        return (Outcome::Pending, String::new());
    };
    if votes.iter().any(|v| v.verdict != first.verdict) {
        return (Outcome::Conflict, String::new());
    }
    let outcome = match first.verdict {
        Verdict::Include => Outcome::Include,
        Verdict::Exclude => Outcome::Exclude,
        Verdict::Maybe => Outcome::Maybe,
        Verdict::Missing => Outcome::Missing,
    };
    (outcome, first.reason.clone())
}

impl Model {
    /// Reads a screening from its element map. Anything malformed is left
    /// out, so a screening written by a newer version, or damaged, still
    /// opens.
    fn read(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        let mut srcs: HashMap<String, HashMap<String, Value>> = HashMap::new();
        let mut recs: HashMap<String, HashMap<String, Value>> = HashMap::new();
        let mut reasons = Items::default();
        for (parts, value) in entries(elements) {
            match parts.as_slice() {
                ["title"] => {
                    if let Value::String(s) = value {
                        m.title = s;
                    }
                }
                ["s", id, "gone"] if valid_id(id) => {
                    m.gone_sources.insert((*id).to_owned());
                }
                ["s", id, field] if valid_id(id) => {
                    srcs.entry((*id).to_owned())
                        .or_default()
                        .insert((*field).to_owned(), value);
                }
                ["r", id, field] if valid_id(id) => {
                    recs.entry((*id).to_owned())
                        .or_default()
                        .insert((*field).to_owned(), value);
                }
                ["h", src, rec] if valid_id(src) && valid_id(rec) => {
                    m.hit(src, rec);
                }
                ["x", id, field] if valid_id(id) => reasons.take(id, field, value),
                ["d", who, stage, rec] if valid_id(who) && valid_id(rec) => {
                    let vote = serde_json::from_value::<Stored>(value).ok().map(|s| Vote {
                        verdict: s.v,
                        reason: s.why,
                    });
                    if let (Some(stage), Some(vote)) = (Stage::parse(stage), vote) {
                        m.decisions
                            .insert(((*rec).to_owned(), stage, (*who).to_owned()), vote);
                    }
                }
                _ => {}
            }
        }
        let text = |f: &HashMap<String, Value>, k: &str| {
            f.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let number = |f: &HashMap<String, Value>, k: &str| f.get(k).and_then(Value::as_u64);
        for (id, f) in srcs {
            // A search with no count cannot be told in the diagram.
            let found = number(&f, "found").and_then(|n| u32::try_from(n).ok());
            if let (Some(found), false) = (found, m.gone_sources.contains(&id)) {
                let source = Source {
                    name: text(&f, "name"),
                    date: Some(text(&f, "date"))
                        .filter(|d| valid_date(d))
                        .unwrap_or_default(),
                    format: text(&f, "format"),
                    found,
                    at: number(&f, "at").unwrap_or_default(),
                };
                m.sources.insert(id, source);
            }
        }
        // A record with no article cannot say what it is for: left out.
        for (id, f) in recs {
            let note = text(&f, "note");
            if valid_note(&note) {
                let at = number(&f, "at").unwrap_or_default();
                let dup = f.get("dup").and_then(Value::as_bool).unwrap_or_default();
                m.records.insert(id, Record { note, at, dup });
            }
        }
        for (id, rank) in reasons.live() {
            let label = reasons.text(id, "label").unwrap_or_default().to_owned();
            let rank = rank.clone();
            m.reasons.insert(id.clone(), Reason { label, rank });
        }
        m.gone_reasons = reasons.gone;
        m
    }

    /// Records that search `src` found record `rec`.
    fn hit(&mut self, src: &str, rec: &str) {
        self.hits
            .entry(rec.to_owned())
            .or_default()
            .insert(src.to_owned());
    }

    /// The live searches that found record `id`, in id order.
    fn found_by(&self, id: &str) -> impl Iterator<Item = &String> {
        self.hits
            .get(id)
            .into_iter()
            .flatten()
            .filter(|s| self.sources.contains_key(*s))
    }

    /// Whether record `id` is in the screening: stored, and found by a
    /// search not removed.
    fn live(&self, id: &str) -> bool {
        self.records.contains_key(id) && self.found_by(id).next().is_some()
    }

    /// The searches in their order, as `(id, source)`.
    fn source_order(&self) -> Vec<(&String, &Source)> {
        let mut v: Vec<_> = self.sources.iter().collect();
        v.sort_by(|a, b| (a.1.at, a.0).cmp(&(b.1.at, b.0)));
        v
    }

    /// The live records in their order, as `(id, record)`.
    fn record_order(&self) -> Vec<(&String, &Record)> {
        let mut v: Vec<_> = self
            .records
            .iter()
            .filter(|(id, _)| self.live(id))
            .collect();
        v.sort_by(|a, b| (a.1.at, a.0).cmp(&(b.1.at, b.0)));
        v
    }

    /// The reasons in their order, as `(id, rank)`.
    fn reason_order(&self) -> Vec<(String, String)> {
        ordered(self.reasons.iter().map(|(id, r)| (id, &r.rank)))
    }

    /// The place after the last search or record, for one more.
    fn next_at(&self) -> u64 {
        let last = self.sources.values().map(|s| s.at);
        let last = last.chain(self.records.values().map(|r| r.at)).max();
        last.map_or(0, |a| a + 1)
    }

    /// Every reviewer's decision on `rec` at `stage`, the reviewers in
    /// order, as `(reviewer, vote)`.
    fn votes(&self, stage: Stage, rec: &str) -> Vec<(&String, &Vote)> {
        self.decisions
            .range((rec.to_owned(), stage, String::new())..)
            .take_while(|((r, s, _), _)| r == rec && *s == stage)
            .map(|((_, _, who), vote)| (who, vote))
            .collect()
    }

    /// Where `rec` stands at `stage`, seen by reviewer `me`.
    fn stage(&self, stage: Stage, rec: &str, me: &str) -> StageState {
        let votes = self.votes(stage, rec);
        let all: Vec<&Vote> = votes.iter().map(|(_, v)| *v).collect();
        let (outcome, reason) = outcome_of(&all);
        StageState {
            mine: votes
                .iter()
                .find(|(w, _)| *w == me)
                .map(|(_, v)| (*v).clone()),
            outcome,
            reason,
            voters: votes.len(),
        }
    }

    /// The screening as the editor shows it, seen by reviewer `me`, every
    /// article named by `name`.
    fn view(&self, me: &str, mut name: impl FnMut(&str) -> MatrixArticle) -> ScreeningView {
        let sources: Vec<ScreeningSource> = self
            .source_order()
            .into_iter()
            .map(|(id, s)| ScreeningSource {
                id: id.clone(),
                name: s.name.clone(),
                date: s.date.clone(),
                format: s.format.clone(),
                found: s.found,
            })
            .collect();
        let reasons: Vec<ScreeningReason> = self
            .reason_order()
            .into_iter()
            .map(|(id, _)| ScreeningReason {
                label: self.reasons[&id].label.clone(),
                id,
            })
            .collect();
        let place: HashMap<&str, usize> = sources
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.as_str(), i))
            .collect();
        let records: Vec<ScreeningRecord> = self
            .record_order()
            .into_iter()
            .map(|(id, r)| {
                let mut found: Vec<&String> = self.found_by(id).collect();
                found.sort_by_key(|s| place.get(s.as_str()));
                let ta = self.stage(Stage::Ta, id, me);
                let ft = (ta.outcome == Outcome::Include).then(|| self.stage(Stage::Ft, id, me));
                ScreeningRecord {
                    id: id.clone(),
                    note: r.note.clone(),
                    article: name(&r.note),
                    sources: found.into_iter().cloned().collect(),
                    duplicate: r.dup,
                    ta,
                    ft,
                }
            })
            .collect();
        let prisma = Self::prisma(&sources, &reasons, &records);
        ScreeningView {
            title: self.title.clone(),
            me: me.to_owned(),
            sources,
            reasons,
            records,
            prisma,
        }
    }

    /// The diagram's counts from the records as shown. Duplicates are what
    /// the searches found and did not become a record to screen, so the
    /// counts close whatever the imports or the syncs did.
    fn prisma(
        sources: &[ScreeningSource],
        reasons: &[ScreeningReason],
        records: &[ScreeningRecord],
    ) -> Prisma {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        // A count synced from elsewhere may be anything: the sum saturates.
        let identified = sources.iter().fold(0u32, |n, s| n.saturating_add(s.found));
        let screening: Vec<&ScreeningRecord> = records.iter().filter(|r| !r.duplicate).collect();
        let screened = count(screening.len());
        let ta_of = |o| count(screening.iter().filter(|r| r.ta.outcome == o).count());
        let (ta_excluded, sought) = (ta_of(Outcome::Exclude), ta_of(Outcome::Include));
        let full: Vec<&StageState> = screening.iter().filter_map(|r| r.ft.as_ref()).collect();
        let ft_of = |o| count(full.iter().filter(|s| s.outcome == o).count());
        let (not_retrieved, included) = (ft_of(Outcome::Missing), ft_of(Outcome::Include));
        // Full-text exclusions by reason, in the reasons' order; those
        // whose reason was removed (or never given) last, under no name.
        let mut by_reason: HashMap<&str, u32> = HashMap::new();
        for s in full.iter().filter(|s| s.outcome == Outcome::Exclude) {
            let known = reasons.iter().any(|r| r.id == s.reason);
            *by_reason
                .entry(if known { s.reason.as_str() } else { "" })
                .or_default() += 1;
        }
        let mut ft_excluded: Vec<PrismaReason> = reasons
            .iter()
            .filter_map(|r| {
                let n = *by_reason.get(r.id.as_str())?;
                Some(PrismaReason {
                    id: r.id.clone(),
                    label: r.label.clone(),
                    count: n,
                })
            })
            .collect();
        if let Some(n) = by_reason.get("") {
            ft_excluded.push(PrismaReason {
                id: String::new(),
                label: String::new(),
                count: *n,
            });
        }
        let ft_excluded_total = ft_excluded.iter().map(|r| r.count).sum();
        let assessed = sought - not_retrieved;
        Prisma {
            sources: sources
                .iter()
                .map(|s| PrismaSource {
                    name: s.name.clone(),
                    found: s.found,
                })
                .collect(),
            identified,
            duplicates: identified.saturating_sub(screened),
            // Records the files never counted (a sync that merged two
            // imports of one file) still close the boxes below.
            screened,
            ta_excluded,
            ta_pending: screened - ta_excluded - sought,
            sought,
            not_retrieved,
            assessed,
            ft_excluded,
            ft_excluded_total,
            ft_pending: assessed - included - ft_excluded_total,
            included,
        }
    }

    /// A live record, refused if unknown.
    fn record(&self, id: &str) -> Result<&Record> {
        if !self.live(id) {
            return Err(bad("unknown record"));
        }
        Ok(&self.records[id])
    }

    /// Refuses a reason that is not live, unless it is empty and `optional`.
    fn check_reason(&self, reason: &str, optional: bool) -> Result<()> {
        if reason.is_empty() && optional {
            return Ok(());
        }
        if !self.reasons.contains_key(reason) {
            return Err(bad("unknown reason"));
        }
        Ok(())
    }

    /// Checks a decision against the stage it is for: the full text is
    /// only screened past the first stage, "missing" is only for the full
    /// text, a full-text exclusion needs its reason, and a reason goes only
    /// with an exclusion.
    fn check_vote(&self, stage: Stage, rec: &str, vote: &Vote) -> Result<()> {
        let record = self.record(rec)?;
        if record.dup {
            return Err(bad("a duplicate is not screened"));
        }
        if stage == Stage::Ft {
            let votes: Vec<&Vote> = self
                .votes(Stage::Ta, rec)
                .into_iter()
                .map(|v| v.1)
                .collect();
            if outcome_of(&votes).0 != Outcome::Include {
                return Err(bad("the record did not pass title and abstract"));
            }
        }
        match vote.verdict {
            Verdict::Missing if stage == Stage::Ta => Err(bad("only a full text can be missing")),
            Verdict::Exclude => self.check_reason(&vote.reason, stage == Stage::Ta),
            _ if !vote.reason.is_empty() => Err(bad("a reason goes only with an exclusion")),
            _ => Ok(()),
        }
    }

    /// Removes every decision on `rec`, from the model and on disk.
    fn drop_decisions(&mut self, rec: &str, edits: &mut Edits) {
        let picked: Vec<DecisionKey> = self
            .decisions
            .range((rec.to_owned(), Stage::Ta, String::new())..)
            .take_while(|((r, _, _), _)| r == rec)
            .map(|(k, _)| k.clone())
            .collect();
        for k in picked {
            edits.insert(format!("d:{}:{}:{}", k.2, k.1.as_str(), k.0), None);
            self.decisions.remove(&k);
        }
    }

    /// Checks one op against the screening as the earlier ops left it,
    /// then records it in the model and in `edits`.
    fn apply(&mut self, op: &ScreeningOp, edits: &mut Edits) -> Result<()> {
        match op {
            ScreeningOp::SetTitle { title } => {
                check_label(Self::NAME, title, MAX_SCREENING_TITLE, "title")?;
                edits.insert("title".into(), Some(json_str(title)));
                self.title.clone_from(title);
            }
            ScreeningOp::AddReason { id, label, after } => {
                let used = (
                    self.reasons.contains_key(id),
                    self.gone_reasons.contains(id),
                );
                let room = (self.reasons.len(), MAX_SCREENING_REASONS);
                check_new_item(Self::NAME, id, used, room, "reasons")?;
                check_label(Self::NAME, label, MAX_REASON_LABEL, "reason")?;
                if label.trim().is_empty() {
                    return Err(bad("a reason needs its words"));
                }
                let ranks = self.move_reason(id, after.as_deref(), edits)?;
                edits.insert(format!("x:{id}:label"), Some(json_str(label)));
                for (i, rank) in ranks {
                    let label = self
                        .reasons
                        .get(&i)
                        .map_or_else(|| label.clone(), |r| r.label.clone());
                    self.reasons.insert(i, Reason { label, rank });
                }
            }
            ScreeningOp::SetReason { id, label } => {
                check_label(Self::NAME, label, MAX_REASON_LABEL, "reason")?;
                if label.trim().is_empty() {
                    return Err(bad("a reason needs its words"));
                }
                let r = self
                    .reasons
                    .get_mut(id)
                    .ok_or_else(|| bad("unknown reason"))?;
                edits.insert(format!("x:{id}:label"), Some(json_str(label)));
                r.label.clone_from(label);
            }
            ScreeningOp::MoveReason { id, after } => {
                if !self.reasons.contains_key(id) {
                    return Err(bad("unknown reason"));
                }
                for (i, rank) in self.move_reason(id, after.as_deref(), edits)? {
                    if let Some(r) = self.reasons.get_mut(&i) {
                        r.rank = rank;
                    }
                }
            }
            ScreeningOp::RemoveReason { id } => {
                let items = (&mut self.reasons, &mut self.gone_reasons);
                remove_item(
                    Self::NAME,
                    items,
                    edits,
                    ("x", id, "reason"),
                    &["label", "rank"],
                )?;
            }
            ScreeningOp::Decide {
                stage,
                record,
                verdict,
                reason,
                reviewer,
            } => {
                if !valid_id(reviewer) {
                    return Err(bad("unknown reviewer"));
                }
                let key = format!("d:{reviewer}:{}:{record}", stage.as_str());
                let place = (record.clone(), *stage, reviewer.clone());
                match verdict {
                    Some(v) => {
                        let vote = Vote {
                            verdict: *v,
                            reason: reason.clone(),
                        };
                        self.check_vote(*stage, record, &vote)?;
                        edits.insert(key, Some(vote.json()?));
                        self.decisions.insert(place, vote);
                    }
                    None => {
                        self.record(record)?;
                        edits.insert(key, None);
                        self.decisions.remove(&place);
                    }
                }
            }
            ScreeningOp::MarkDuplicate { record, duplicate } => {
                self.record(record)?;
                let key = format!("r:{record}:dup");
                edits.insert(key, duplicate.then(|| "true".to_owned()));
                if let Some(r) = self.records.get_mut(record) {
                    r.dup = *duplicate;
                }
            }
            ScreeningOp::SetSource { id, name, date } => {
                Self::check_source(name, date)?;
                let s = self
                    .sources
                    .get_mut(id)
                    .ok_or_else(|| bad("unknown search"))?;
                edits.insert(format!("s:{id}:name"), Some(json_str(name)));
                edits.insert(format!("s:{id}:date"), Some(json_str(date)));
                s.name.clone_from(name);
                s.date.clone_from(date);
            }
            ScreeningOp::RemoveSource { id } => self.remove_source(id, edits)?,
            ScreeningOp::AddSource {
                id,
                name,
                date,
                format,
                found,
            } => {
                let used = (
                    self.sources.contains_key(id),
                    self.gone_sources.contains(id),
                );
                let room = (self.sources.len(), MAX_SCREENING_SOURCES);
                check_new_item(Self::NAME, id, used, room, "searches")?;
                Self::check_source(name, date)?;
                let at = self.next_at();
                edits.insert(format!("s:{id}:name"), Some(json_str(name)));
                edits.insert(format!("s:{id}:date"), Some(json_str(date)));
                edits.insert(format!("s:{id}:format"), Some(json_str(format)));
                edits.insert(format!("s:{id}:found"), Some(found.to_string()));
                edits.insert(format!("s:{id}:at"), Some(at.to_string()));
                let source = Source {
                    name: name.clone(),
                    date: date.clone(),
                    format: format.clone(),
                    found: *found,
                    at,
                };
                self.sources.insert(id.clone(), source);
            }
            ScreeningOp::AddRecord { id, note, source } => {
                if !self.sources.contains_key(source) {
                    return Err(bad("unknown search"));
                }
                if !valid_id(id) || self.records.contains_key(id) {
                    return Err(bad("malformed or used record id"));
                }
                if self.records.len() >= MAX_SCREENING_RECORDS {
                    return Err(bad("too many records"));
                }
                if !valid_note(note) {
                    return Err(bad("malformed note id"));
                }
                let at = self.next_at();
                edits.insert(format!("r:{id}:note"), Some(json_str(note)));
                edits.insert(format!("r:{id}:at"), Some(at.to_string()));
                edits.insert(format!("h:{source}:{id}"), Some("true".into()));
                let (note, dup) = (note.clone(), false);
                self.records.insert(id.clone(), Record { note, at, dup });
                self.hit(source, id);
            }
            ScreeningOp::Found { source, record } => {
                if !self.sources.contains_key(source) {
                    return Err(bad("unknown search"));
                }
                // A stored record no live search keeps may be taken up
                // again by a new search.
                if !self.records.contains_key(record) {
                    return Err(bad("unknown record"));
                }
                edits.insert(format!("h:{source}:{record}"), Some("true".into()));
                self.hit(source, record);
            }
        }
        Ok(())
    }

    /// Refuses a search name or day that does not fit.
    fn check_source(name: &str, date: &str) -> Result<()> {
        check_label(Self::NAME, name, MAX_SOURCE_NAME, "search name")?;
        if name.trim().is_empty() {
            return Err(bad("a search needs its name"));
        }
        if !valid_date(date) {
            return Err(bad("the day is not YYYY-MM-DD"));
        }
        Ok(())
    }

    /// New ranks for moving reason `id` after `after`, recorded in the
    /// save. The reason may already be in place (a move) or not yet.
    fn move_reason(
        &self,
        id: &str,
        after: Option<&str>,
        edits: &mut Edits,
    ) -> Result<Vec<(String, String)>> {
        let ranks = reorder(Self::NAME, self.reason_order(), id, after)?;
        for (i, r) in &ranks {
            edits.insert(format!("x:{i}:rank"), Some(json_str(r)));
        }
        Ok(ranks)
    }

    /// Removes search `id` for good, and the decisions on every record no
    /// other search found. Such a record leaves the screening but stays
    /// stored (one per article, so the count stays bounded): a new import
    /// of the article takes it up again, even one made on another device
    /// before this removal reached it.
    fn remove_source(&mut self, id: &str, edits: &mut Edits) -> Result<()> {
        if self.sources.remove(id).is_none() {
            return Err(bad("unknown search"));
        }
        self.gone_sources.insert(id.to_owned());
        for field in ["name", "date", "format", "found", "at"] {
            edits.insert(format!("s:{id}:{field}"), None);
        }
        edits.insert(format!("s:{id}:gone"), Some("true".into()));
        let found: Vec<String> = self
            .hits
            .iter_mut()
            .filter_map(|(rec, srcs)| srcs.remove(id).then(|| rec.clone()))
            .collect();
        for rec in found {
            edits.insert(format!("h:{id}:{rec}"), None);
            if self.live(&rec) {
                continue;
            }
            // No search left found it: it leaves the screening with its
            // decisions and its duplicate mark, and comes back screened
            // afresh if found again.
            self.drop_decisions(&rec, edits);
            if let Some(r) = self.records.get_mut(&rec) {
                r.dup = false;
            }
            edits.insert(format!("r:{rec}:dup"), None);
        }
        Ok(())
    }
}

/// A screening's title, excerpt and search text, for the note list and the
/// search index: the title (or, untitled, the first search's name), the
/// names of the searches as the excerpt, and the reasons for excluding.
pub(crate) fn screening_summary(elements: &[(String, String)]) -> (String, String, String) {
    let model = Model::read(elements);
    let names: Vec<&str> = model
        .source_order()
        .into_iter()
        .map(|(_, s)| s.name.as_str())
        .collect();
    let (title, excerpt, mut index) = grid_heading(&model.title, &names);
    for (id, _) in model.reason_order() {
        index.add(&model.reasons[&id].label);
    }
    (title, excerpt, index.finish())
}

impl KeyedNote for Model {
    type Op = ScreeningOp;
    const KIND: NoteKind = NoteKind::Screening;
    const NAME: &'static str = "screening";
    const MAX_OPS: usize = MAX_SCREENING_OPS;

    fn from_elements(elements: &[(String, String)]) -> Self {
        Model::read(elements)
    }

    fn check(&mut self, op: &ScreeningOp, edits: &mut Edits) -> Result<()> {
        self.apply(op, edits)
    }
}

/// What a screening import did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreeningImport {
    /// "bibtex", "ris" or "csl-json".
    pub format: &'static str,
    /// How many records the file held.
    pub found: u32,
    /// How many became records to screen.
    pub added: u32,
    /// How many were left out as repeats: within the file, or already a
    /// record of the screening.
    pub duplicates: u32,
    /// How many articles were new to the library, and got a note.
    pub new_articles: u32,
}

/// The words of the PRISMA diagram, in the person's language: the window
/// sends them. Each count goes after its words as "(n = 12)".
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrismaLabels {
    pub identification: String,
    pub screening: String,
    pub included_phase: String,
    pub identified: String,
    pub databases: String,
    pub removed: String,
    pub duplicates: String,
    pub screened: String,
    pub excluded: String,
    pub sought: String,
    pub not_retrieved: String,
    pub assessed: String,
    pub reports_excluded: String,
    pub no_reason: String,
    pub included: String,
    pub pending: String,
}

/// The headings of a screening's CSV file, in the person's language.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreeningLabels {
    pub article: String,
    pub key: String,
    pub year: String,
    pub doi: String,
    pub sources: String,
    pub duplicate: String,
    pub title_abstract: String,
    pub full_text: String,
    pub reason: String,
    pub include: String,
    pub exclude: String,
    pub maybe: String,
    pub missing: String,
    pub conflict: String,
    pub pending: String,
    pub yes: String,
}

/// `s` held to [`MAX_LABEL`] characters, on one line.
fn label(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_LABEL)
        .collect()
}

/// `s` written safely inside an SVG text: the five XML specials escaped
/// (labels are already on one line, with no control characters).
fn xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    qn_cite::escape_markup(&mut out, s);
    out
}

/// One box of the diagram: where it is and its lines of text.
struct Panel {
    x: u32,
    y: u32,
    w: u32,
    lines: Vec<String>,
}

/// Height of one line of the diagram's text, and the box's padding.
const LINE: u32 = 18;
const PAD: u32 = 12;

impl Panel {
    /// The box's height: its lines and the padding above and below.
    fn h(&self) -> u32 {
        PAD * 2 + LINE * u32::try_from(self.lines.len()).unwrap_or(1)
    }

    /// The box and its text as SVG.
    fn svg(&self, out: &mut String) {
        let (x, y, w, h) = (self.x, self.y, self.w, self.h());
        let _ = write!(
            out,
            r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="#fff" stroke="#333"/>"##
        );
        for (i, line) in self.lines.iter().enumerate() {
            let ty = y + PAD + LINE * u32::try_from(i).unwrap_or(0) + 13;
            let _ = write!(out, r#"<text x="{}" y="{ty}">{}</text>"#, x + 10, xml(line));
        }
    }
}

/// `words (n = count)`.
fn counted(words: &str, count: u32) -> String {
    format!("{} (n = {count})", label(words))
}

/// The PRISMA 2020 flow diagram of `p` as an SVG image, in the words of
/// `l`: identification, screening and inclusion, each box with its count,
/// and the full-text exclusions by reason. Every text is escaped, so a
/// search's name cannot become markup.
pub fn prisma_svg(p: &Prisma, l: &PrismaLabels) -> String {
    let (left, right, lw, rw) = (20, 440, 380, 300);
    let pending = |n: u32| (n > 0).then(|| counted(&l.pending, n));
    let mut boxes: Vec<(String, Panel, Option<Panel>)> = Vec::new();
    let mut identified = vec![label(&l.identified), counted(&l.databases, p.identified)];
    identified.extend(
        p.sources
            .iter()
            .map(|s| format!("  {}", counted(&s.name, s.found))),
    );
    let removed = vec![label(&l.removed), counted(&l.duplicates, p.duplicates)];
    boxes.push((
        label(&l.identification),
        Panel {
            x: left,
            y: 0,
            w: lw,
            lines: identified,
        },
        Some(Panel {
            x: right,
            y: 0,
            w: rw,
            lines: removed,
        }),
    ));
    let mut excluded = vec![counted(&l.excluded, p.ta_excluded)];
    excluded.extend(pending(p.ta_pending));
    boxes.push((
        label(&l.screening),
        Panel {
            x: left,
            y: 0,
            w: lw,
            lines: vec![counted(&l.screened, p.screened)],
        },
        Some(Panel {
            x: right,
            y: 0,
            w: rw,
            lines: excluded,
        }),
    ));
    boxes.push((
        String::new(),
        Panel {
            x: left,
            y: 0,
            w: lw,
            lines: vec![counted(&l.sought, p.sought)],
        },
        Some(Panel {
            x: right,
            y: 0,
            w: rw,
            lines: vec![counted(&l.not_retrieved, p.not_retrieved)],
        }),
    ));
    let mut reports = vec![label(&l.reports_excluded)];
    reports.extend(p.ft_excluded.iter().map(|r| {
        let words = if r.label.trim().is_empty() {
            &l.no_reason
        } else {
            &r.label
        };
        format!("  {}", counted(words, r.count))
    }));
    reports.extend(pending(p.ft_pending));
    boxes.push((
        String::new(),
        Panel {
            x: left,
            y: 0,
            w: lw,
            lines: vec![counted(&l.assessed, p.assessed)],
        },
        Some(Panel {
            x: right,
            y: 0,
            w: rw,
            lines: reports,
        }),
    ));
    boxes.push((
        label(&l.included_phase),
        Panel {
            x: left,
            y: 0,
            w: lw,
            lines: vec![counted(&l.included, p.included)],
        },
        None,
    ));

    // Lays the rows out top to bottom: a phase heading where one starts,
    // then the main box and its side box, the taller setting the row.
    let mut body = String::new();
    let mut y = 10;
    let mut last_bottom: Option<u32> = None;
    for (phase, mut main, side) in boxes {
        if !phase.is_empty() {
            y += 8;
            let _ = write!(
                body,
                r#"<text x="{left}" y="{}" font-weight="bold">{}</text>"#,
                y + 14,
                xml(&phase)
            );
            y += 26;
        }
        main.y = y;
        if let Some(top) = last_bottom {
            arrow(&mut body, (left + lw / 2, top), (left + lw / 2, y));
        }
        main.svg(&mut body);
        let mut row_h = main.h();
        if let Some(mut side) = side {
            side.y = y;
            row_h = row_h.max(side.h());
            let mid = y + main.h() / 2;
            arrow(&mut body, (left + lw, mid), (right, mid));
            side.svg(&mut body);
        }
        last_bottom = Some(y + main.h());
        y += row_h + 30;
    }
    let (width, height) = (right + rw + 20, y);
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" "##,
            r##"viewBox="0 0 {w} {h}" font-family="sans-serif" font-size="13" fill="#111">"##,
            r##"<defs><marker id="a" viewBox="0 0 10 10" refX="9" refY="5" "##,
            r##"markerWidth="7" markerHeight="7" orient="auto"><path d="M0 0L10 5L0 10z" fill="#333"/>"##,
            r##"</marker></defs><rect width="100%" height="100%" fill="#fff"/>{body}</svg>"##
        ),
        w = width,
        h = height,
        body = body
    )
}

/// An arrow from `from` to `to`.
fn arrow(out: &mut String, from: (u32, u32), to: (u32, u32)) {
    let _ = write!(
        out,
        r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#333" marker-end="url(#a)"/>"##,
        from.0, from.1, to.0, to.1
    );
}

/// The screening as a grid: a heading row, then one row per record with
/// its article, the searches that found it, whether it is a duplicate and
/// where it stands at each stage, with the reason of an exclusion.
fn grid(view: &ScreeningView, l: &ScreeningLabels) -> Vec<Vec<Cell>> {
    let head = [
        &l.article,
        &l.key,
        &l.year,
        &l.doi,
        &l.sources,
        &l.duplicate,
        &l.title_abstract,
        &l.reason,
        &l.full_text,
        &l.reason,
    ];
    let mut out = vec![head.iter().map(|h| Cell::Text(label(h))).collect()];
    let names: BTreeMap<&str, &str> = view
        .sources
        .iter()
        .map(|s| (s.id.as_str(), s.name.as_str()))
        .collect();
    let reasons: BTreeMap<&str, &str> = view
        .reasons
        .iter()
        .map(|r| (r.id.as_str(), r.label.as_str()))
        .collect();
    let word = |o: Outcome| {
        label(match o {
            Outcome::Pending => &l.pending,
            Outcome::Include => &l.include,
            Outcome::Exclude => &l.exclude,
            Outcome::Maybe => &l.maybe,
            Outcome::Missing => &l.missing,
            Outcome::Conflict => &l.conflict,
        })
    };
    let stage = |s: Option<&StageState>| match s {
        Some(s) => [
            Cell::Text(word(s.outcome)),
            Cell::Text(
                reasons
                    .get(s.reason.as_str())
                    .copied()
                    .unwrap_or_default()
                    .to_owned(),
            ),
        ],
        None => [Cell::Empty, Cell::Empty],
    };
    for r in &view.records {
        let found: Vec<&str> = r
            .sources
            .iter()
            .filter_map(|s| names.get(s.as_str()).copied())
            .collect();
        let mut line = r.article.cells().to_vec();
        line.push(Cell::Text(found.join("; ")));
        line.push(Cell::Text(if r.duplicate {
            label(&l.yes)
        } else {
            String::new()
        }));
        if r.duplicate {
            line.extend([Cell::Empty, Cell::Empty, Cell::Empty, Cell::Empty]);
        } else {
            line.extend(stage(Some(&r.ta)));
            line.extend(stage(r.ft.as_ref()));
        }
        out.push(line);
    }
    out
}

/// The record id for article note `note`: its id's first 24 hex digits,
/// so two devices that import the same article of the vault make the same
/// record, which then counts once. A note id that is not a UUID gets a
/// fresh random id.
fn record_id(note: &str) -> String {
    let hex: String = note
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|c| c.to_ascii_lowercase())
        .take(MAX_ID)
        .collect();
    if hex.len() == MAX_ID { hex } else { fresh_id() }
}

/// A random id for a search.
fn fresh_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..MAX_ID].to_owned()
}

impl Workspace {
    /// This vault's reviewer id: the first 24 hex digits of its public
    /// identity's fingerprint. Every device of one person has it, and two
    /// people have different ones.
    fn reviewer(&self) -> String {
        let print = self.public_identity().fingerprint().replace(' ', "");
        print.chars().take(MAX_ID).collect()
    }

    /// A screening note as the editor shows it: the searches, the reasons,
    /// each record with where it stands, and the diagram's counts.
    pub fn screening_read(&mut self, id: &str) -> Result<ScreeningView> {
        let model = self.read_keyed::<Model>(id)?;
        let me = self.reviewer();
        Ok(model.view(&me, |note| self.matrix_article(note)))
    }

    /// Checks `ops` in order against the screening and saves them all as
    /// one change, or none of them. Every decision is this vault's own.
    pub fn screening_apply(&mut self, id: &str, ops: &[ScreeningOp]) -> Result<NoteSummary> {
        let me = self.reviewer();
        let ops: Vec<ScreeningOp> = ops
            .iter()
            .cloned()
            .map(|mut op| {
                if let ScreeningOp::Decide { reviewer, .. } = &mut op {
                    reviewer.clone_from(&me);
                }
                op
            })
            .collect();
        self.apply_keyed::<Model>(id, &ops)
    }

    /// Brings a search's file (RIS, BibTeX or CSL-JSON) into screening
    /// `id` as search `name` run on `date` (`YYYY-MM-DD`, or empty).
    /// Repeats within the file are left out; an article the library
    /// already has is used as it is, and a new one gets a note in the
    /// screening's folder; an article already in the screening counts as a
    /// duplicate. The search, its records and the new notes come all or
    /// none.
    pub fn screening_import(
        &mut self,
        id: &str,
        name: &str,
        date: &str,
        text: &str,
    ) -> Result<ScreeningImport> {
        self.ensure_kind(id, NoteKind::Screening)?;
        Model::check_source(name, date)?;
        let (format, parsed) = crate::library::read_reference_file(text)?;
        let model = self.read_keyed::<Model>(id)?;
        if model.sources.len() >= MAX_SCREENING_SOURCES {
            return Err(bad("too many searches"));
        }
        let found = u32::try_from(parsed.len()).unwrap_or(u32::MAX);
        // Repeats within the file, matched the way the library is below.
        let mut in_file = Works::default();
        let unique: Vec<qn_cite::Reference> = parsed
            .into_iter()
            .filter(|r| in_file.find(r).is_none() && in_file.add(r, ()))
            .collect();
        if model.records.len() + unique.len() > MAX_SCREENING_RECORDS {
            return Err(bad("too many records"));
        }
        // The library's articles, so a work the vault has is screened as
        // its own note, even when one database gave its DOI and another
        // did not.
        let library = self.references(None)?;
        let mut known = Works::default();
        for (note, r) in &library {
            known.add(r, note.clone());
        }
        let mut notes: Vec<Option<String>> = Vec::with_capacity(unique.len());
        let mut fresh = Vec::new();
        for r in unique {
            let note = known.find(&r);
            if note.is_none() {
                fresh.push(r);
            }
            notes.push(note);
        }
        let folder = self.store.note(id)?.folder_id;
        let existing: Vec<qn_cite::Reference> = library.into_iter().map(|(_, r)| r).collect();
        let wanted = fresh.len();
        let (added, _) = self.add_new_references(folder.as_deref(), &existing, fresh)?;
        if added.len() != wanted {
            self.trash_all(&added);
            return Err(bad("the library refused some of the new articles"));
        }
        let mut added_ids = added.iter().map(|n| n.id.clone());
        let notes: Vec<String> = notes
            .into_iter()
            .filter_map(|n| n.or_else(|| added_ids.next()))
            .collect();

        let source = fresh_id();
        let mut ops = vec![ScreeningOp::AddSource {
            id: source.clone(),
            name: name.to_owned(),
            date: date.to_owned(),
            format: format.name().to_owned(),
            found,
        }];
        let by_note: HashMap<&str, &String> = model
            .records
            .iter()
            .filter(|(r, _)| model.live(r))
            .map(|(r, rec)| (rec.note.as_str(), r))
            .collect();
        let mut seen = HashSet::new();
        let mut new_records = 0u32;
        for note in &notes {
            if !seen.insert(note.as_str()) {
                continue;
            }
            match by_note.get(note.as_str()) {
                Some(rec) => ops.push(ScreeningOp::Found {
                    source: source.clone(),
                    record: (*rec).clone(),
                }),
                None => {
                    // A stored record of this article no search keeps
                    // (its search was removed) is taken up again.
                    let rec = record_id(note);
                    let op = if model.records.contains_key(&rec) {
                        ScreeningOp::Found {
                            source: source.clone(),
                            record: rec,
                        }
                    } else {
                        ScreeningOp::AddRecord {
                            id: rec,
                            note: note.clone(),
                            source: source.clone(),
                        }
                    };
                    ops.push(op);
                    new_records += 1;
                }
            }
        }
        // Kept: once the records are stored they point at the new notes,
        // so only a write that stored nothing may trash them.
        if let Err(e) = self.apply_keyed_kept::<Model>(id, &ops) {
            self.trash_all(&added);
            return Err(e);
        }
        Ok(ScreeningImport {
            format: format.name(),
            found,
            added: new_records,
            duplicates: found - new_records,
            new_articles: u32::try_from(added.len()).unwrap_or(u32::MAX),
        })
    }

    /// Sends the notes an import made to the trash after the import failed
    /// (best effort: a note that stays is still a whole reference).
    fn trash_all(&mut self, notes: &[NoteSummary]) {
        for n in notes {
            let _ = self.trash_note(&n.id);
        }
    }

    /// The PRISMA 2020 diagram of screening `id` as an SVG image, in the
    /// words of `labels`, and the screening's title for naming the file.
    pub fn screening_prisma_svg(
        &mut self,
        id: &str,
        labels: &PrismaLabels,
    ) -> Result<(String, String)> {
        let view = self.screening_read(id)?;
        Ok((view.title, prisma_svg(&view.prisma, labels)))
    }

    /// The screening as a CSV file, with the headings in `labels`, and its
    /// title for naming the file.
    pub fn screening_csv(
        &mut self,
        id: &str,
        labels: &ScreeningLabels,
    ) -> Result<(String, String)> {
        let view = self.screening_read(id)?;
        let text = csv(&grid(&view, labels));
        Ok((view.title, text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyed::{built, elements, stored};

    /// A search `id` that found `found` records.
    fn source(id: &str, found: u32) -> ScreeningOp {
        ScreeningOp::AddSource {
            id: id.into(),
            name: format!("base {id}"),
            date: String::new(),
            format: "ris".into(),
            found,
        }
    }

    /// Record `id` of article `note`, found by search `src`.
    fn rec(id: &str, note: &str, src: &str) -> ScreeningOp {
        ScreeningOp::AddRecord {
            id: id.into(),
            note: note.into(),
            source: src.into(),
        }
    }

    /// Reviewer `who`'s decision on `record` at `stage`.
    fn decide(who: &str, stage: Stage, record: &str, v: Option<Verdict>, why: &str) -> ScreeningOp {
        ScreeningOp::Decide {
            stage,
            record: record.into(),
            verdict: v,
            reason: why.into(),
            reviewer: who.into(),
        }
    }

    /// A screening of one search with records `a` and `b`, and reason `pop`.
    fn base() -> Vec<ScreeningOp> {
        vec![
            source("s", 3),
            rec("a", "note-a", "s"),
            rec("b", "note-b", "s"),
            ScreeningOp::AddReason {
                id: "pop".into(),
                label: "População".into(),
                after: None,
            },
        ]
    }

    /// The view of `ops` applied to nothing, seen by reviewer `me`.
    fn view(ops: &[ScreeningOp], me: &str) -> ScreeningView {
        let (_, edits) = built::<Model>(ops).unwrap();
        Model::read(&stored(&edits)).view(me, |_| MatrixArticle::default())
    }

    #[test]
    fn two_reviewers_who_disagree_hold_the_record_back() {
        let mut ops = base();
        ops.push(decide("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        ops.push(decide("rui", Stage::Ta, "a", Some(Verdict::Exclude), "pop"));
        ops.push(decide("ana", Stage::Ta, "b", Some(Verdict::Include), ""));
        ops.push(decide("rui", Stage::Ta, "b", Some(Verdict::Include), ""));
        let v = view(&ops, "ana");
        assert_eq!(v.records[0].ta.outcome, Outcome::Conflict);
        assert_eq!(v.records[0].ta.voters, 2);
        assert_eq!(
            v.records[0].ta.mine.as_ref().map(|m| m.verdict),
            Some(Verdict::Include)
        );
        assert!(v.records[0].ft.is_none(), "no full text while in conflict");
        assert_eq!(v.records[1].ta.outcome, Outcome::Include);
        let p = v.prisma;
        assert_eq!((p.identified, p.duplicates, p.screened), (3, 1, 2));
        assert_eq!(
            (p.ta_pending, p.sought, p.assessed, p.ft_pending),
            (1, 1, 1, 1)
        );
        // A record in conflict cannot go on to its full text.
        ops.push(decide("ana", Stage::Ft, "a", Some(Verdict::Include), ""));
        assert!(built::<Model>(&ops).is_err());
    }

    #[test]
    fn an_exclusion_whose_reason_was_removed_counts_under_no_reason() {
        let mut ops = base();
        ops.push(decide("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        ops.push(decide("ana", Stage::Ft, "a", Some(Verdict::Exclude), "pop"));
        ops.push(ScreeningOp::RemoveReason { id: "pop".into() });
        let p = view(&ops, "ana").prisma;
        assert_eq!(p.ft_excluded.len(), 1);
        assert_eq!(
            (p.ft_excluded[0].id.as_str(), p.ft_excluded[0].count),
            ("", 1)
        );
        // The removed id stays taken.
        ops.push(ScreeningOp::AddReason {
            id: "pop".into(),
            label: "Outra".into(),
            after: None,
        });
        assert!(built::<Model>(&ops).is_err());
    }

    #[test]
    fn taking_a_decision_back_leaves_the_record_pending() {
        let mut ops = base();
        ops.push(decide("ana", Stage::Ta, "a", Some(Verdict::Exclude), ""));
        ops.push(decide("ana", Stage::Ta, "a", None, ""));
        let v = view(&ops, "ana");
        assert_eq!(v.records[0].ta.outcome, Outcome::Pending);
        assert!(v.records[0].ta.mine.is_none());
    }

    #[test]
    fn a_removed_search_cannot_come_back_under_its_id() {
        let mut ops = base();
        ops.push(ScreeningOp::RemoveSource { id: "s".into() });
        let v = view(&ops, "ana");
        assert!(v.records.is_empty() && v.sources.is_empty());
        assert_eq!(v.prisma, Prisma::default());
        ops.push(source("s", 1));
        assert!(built::<Model>(&ops).is_err());
    }

    #[test]
    fn two_devices_that_import_the_same_article_keep_one_record() {
        // Each device brought the same article in its own search; both
        // name it by the same record id, so it shows and counts once.
        let pairs = [
            ("s:s1:name", r#""PubMed""#),
            ("s:s1:found", "1"),
            ("s:s1:at", "0"),
            ("s:s2:name", r#""PubMed""#),
            ("s:s2:found", "1"),
            ("s:s2:at", "1"),
            ("r:abc:note", r#""note-a""#),
            ("r:abc:at", "2"),
            ("h:s1:abc", "true"),
            ("h:s2:abc", "true"),
        ];
        let v = Model::read(&elements(&pairs)).view("ana", |_| MatrixArticle::default());
        assert_eq!(v.records.len(), 1);
        assert_eq!(v.records[0].sources, ["s1", "s2"]);
        assert_eq!(
            (v.prisma.identified, v.prisma.duplicates, v.prisma.screened),
            (2, 1, 1)
        );
    }

    #[test]
    fn damaged_entries_are_left_out_and_the_screening_still_opens() {
        let pairs = [
            ("s:s1:name", r#""PubMed""#),
            ("s:s1:found", "-4"),
            ("s:s2:name", r#""Scopus""#),
            ("s:s2:found", "4294967295"),
            ("s:s2:date", r#""ontem""#),
            ("s:s3:name", r#""Lilacs""#),
            ("s:s3:found", "4294967295"),
            ("r:a:note", r#""bad id!""#),
            ("r:b:note", r#""note-b""#),
            ("h:s2:a", "true"),
            ("h:s2:b", "true"),
            ("d:ana:xx:b", r#"{"v":"include"}"#),
            ("d:ana:ta:b", r#"{"v":"sideways"}"#),
            ("d:Ana:ta:b", r#"{"v":"include"}"#),
        ];
        let v = Model::read(&elements(&pairs)).view("ana", |_| MatrixArticle::default());
        let names: Vec<&str> = v.sources.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Scopus", "Lilacs"]);
        assert_eq!(v.sources[0].date, "");
        assert_eq!(v.records.len(), 1);
        assert_eq!(v.records[0].ta.outcome, Outcome::Pending);
        assert_eq!(v.prisma.identified, u32::MAX);
    }

    #[test]
    fn searches_need_a_name_and_a_real_day() {
        assert!(valid_date("") && valid_date("2026-11-02"));
        assert!(!valid_date("02/11/2026") && !valid_date("2026-1-02") && !valid_date("2026-11-0x"));
        assert!(!valid_date("2026-02-31") && !valid_date("2026-13-01") && valid_date("2024-02-29"));
        for (name, date) in [("", ""), ("  ", ""), ("a\nb", ""), ("PubMed", "ontem")] {
            assert!(
                Model::check_source(name, date).is_err(),
                "{name:?} {date:?}"
            );
        }
    }

    #[test]
    fn a_record_id_comes_from_the_note_id() {
        let id = record_id("0F8FAD5B-D9CB-469F-A165-70867728950E");
        assert_eq!(id, "0f8fad5bd9cb469fa1657086");
        assert!(valid_id(&id));
        let other = record_id("short");
        assert!(valid_id(&other) && other.len() == MAX_ID);
    }

    #[test]
    fn labels_stay_on_one_line_and_text_cannot_become_markup() {
        assert_eq!(label("a\nb\tc"), "a b c");
        assert_eq!(label(&"x".repeat(500)).chars().count(), MAX_LABEL);
        assert_eq!(
            xml(r#"<a href="x">&'"#),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }
}
