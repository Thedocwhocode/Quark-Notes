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
//!   marked it a duplicate the import missed; `r:<rec>:cite`, what the
//!   import saw of the article (title, key, year, DOI and the title key
//!   that matches copies without a DOI): it names the record for someone
//!   the screening was shared with who has not the article's note, and
//!   tells two records of one work brought in by two devices at once,
//!   the later of which counts as a duplicate of the earlier;
//! - `h:<src>:<rec>`: search `src` found record `rec` (a record found by
//!   two searches has two of these, and counts once);
//! - `x:<reason>:label`, `x:<reason>:rank`: a reason for excluding,
//!   `x:<reason>:gone` once removed;
//! - `d:<reviewer>:<stage>:<rec>`: a reviewer's decision on a record at a
//!   stage (`ta`, title and abstract; `ft`, full text), as `{v, why}`;
//! - `blind`: `true` when the screening is blind (deliverable 3b): each
//!   reviewer sees only their own decisions until every reviewer has
//!   finished the stage;
//! - `v:<reviewer>:name`: the name a reviewer goes by in the screening;
//! - `f:<reviewer>:<stage>`: the reviewer said they finished the stage;
//! - `z:<stage>:<rec>`: the decision that settles a disagreement on a
//!   record, as `{v, why, by, on}` (`by`, the reviewer who settled it;
//!   `on`, the decisions it settled, so that it settles only those).
//!
//! Each decision is kept under the reviewer who made it, so two people
//! who screen the same records keep their own decisions; the outcome of
//! a record is what they agree on, or the settlement of their
//! disagreement. How far two reviewers agree is told by Cohen's kappa:
//! the share of records they decided alike, beyond what chance alone
//! would give.
//!
//! The blindness is kept by the editor, not by a lock: the decisions sync
//! like any other field, so someone who reads the note's raw data sees
//! them. It is the sealed envelope of a trial, which keeps honest people
//! from peeking by accident, not a safe.
//!
//! Analogy: the sorting table of a review. Every search pours its cards
//! onto the table; a card that is already there goes on the pile of
//! repeats. Each remaining card then passes two gates, the title and
//! abstract first and the full text after, and every card turned away
//! carries a slip with the reason. The PRISMA diagram is the count of each
//! pile, and the piles always add up to the cards poured.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use crate::LeftNote;
use crate::keyed::MAX_ID;
use crate::keyed::prelude::*;
use crate::matrix::MatrixArticle;
use crate::sheet::{Cell, csv, xml};

/// Most searches a screening holds.
pub const MAX_SCREENING_SOURCES: usize = 50;
/// Most records a screening shows (those its live searches found):
/// several large searches.
pub const MAX_SCREENING_RECORDS: usize = 10_000;
/// Most records a screening keeps, those of removed searches included
/// (kept with their decisions, as a search imported elsewhere may still
/// find them): twice what it shows, so a removed search leaves room to
/// import its correction, while the note stays bounded.
const MAX_KEPT_RECORDS: usize = 2 * MAX_SCREENING_RECORDS;
/// Most abstracts read at once ([`Workspace::screening_abstracts`]): a
/// page of the editor's list.
const MAX_ABSTRACTS: usize = 100;

/// The abstract of one record's article ([`Workspace::screening_abstracts`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreeningAbstract {
    /// The record's id in the screening.
    pub record: String,
    /// The article's note.
    pub note: String,
    /// Whether that note is guarded: its text goes out only with a line in
    /// the access diary.
    pub guarded: bool,
    pub text: String,
}

/// Most reasons for excluding.
pub const MAX_SCREENING_REASONS: usize = 40;
/// Longest title, in characters.
pub const MAX_SCREENING_TITLE: usize = 200;
/// Longest name of a search (the database), in characters.
pub const MAX_SOURCE_NAME: usize = 120;
/// Longest reason for excluding, in characters.
pub const MAX_REASON_LABEL: usize = 120;
/// Longest name a reviewer goes by, in characters.
pub const MAX_REVIEWER_NAME: usize = 80;
/// Most changes one save may carry: an import's records, and some room.
pub const MAX_SCREENING_OPS: usize = crate::library::MAX_IMPORT_REFS + 100;
/// Longest label of a diagram or a file heading, in characters: the window
/// sends them, and a longer one would only break the drawing.
const MAX_LABEL: usize = 120;
/// Longest title a record keeps of its article, in characters.
const MAX_CITE_TITLE: usize = 300;
/// Longest citation key or DOI a record keeps, in characters.
const MAX_CITE_FIELD: usize = 200;
/// Longest title key a record keeps, in characters (the same cut on both
/// sides, so a long title still matches its copy).
const MAX_CITE_WORK: usize = 400;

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

/// A decision as stored, in short keys: many thousands of them may be
/// kept. `by` is only for a settlement: who settled the disagreement.
#[derive(Serialize, Deserialize)]
struct Stored {
    v: Verdict,
    #[serde(default)]
    why: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    by: String,
    /// For a settlement: the decisions it settled (see [`fingerprint`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    on: String,
}

impl Vote {
    /// The decision's stored JSON, with `by` and `on` for a settlement.
    fn json(&self, by: &str, on: &str) -> Result<String> {
        let stored = Stored {
            v: self.verdict,
            why: self.reason.clone(),
            by: by.to_owned(),
            on: on.to_owned(),
        };
        Ok(serde_json::to_string(&stored)?)
    }
}

/// The decision that settles a disagreement, who settled it, and the
/// decisions it settled (see [`fingerprint`]).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Settlement {
    vote: Vote,
    by: String,
    on: String,
}

/// The decisions on a record at a stage, written down in one line
/// (`ana=include/;rui=exclude/pop`), so that a settlement settles only
/// them: once a reviewer changes theirs, the disagreement is a new one and
/// waits for the team again. Reviewer and reason ids are lowercase
/// letters and digits, so the marks cannot be mistaken for them.
fn fingerprint(votes: &[(&String, &Vote)]) -> String {
    let each: Vec<String> = votes
        .iter()
        .map(|(who, v)| format!("{who}={}/{}", v.verdict.as_str(), v.reason))
        .collect();
    each.join(";")
}

/// One reviewer's decision as the editor shows it next to the others',
/// when they disagree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReviewerVote {
    pub reviewer: String,
    pub verdict: Verdict,
    pub reason: String,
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
    /// The outcome is a settlement: the reviewers disagree and someone
    /// settled it.
    pub resolved: bool,
    /// A blind stage not yet finished by every reviewer: the outcome is
    /// withheld (shown as pending) and only `mine` is told.
    pub hidden: bool,
    /// Every reviewer's decision, in the reviewers' order, when they
    /// disagree (settled or not) and the stage is not hidden; empty
    /// otherwise.
    pub votes: Vec<ReviewerVote>,
}

/// One record as the editor shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreeningRecord {
    pub id: String,
    pub note: String,
    pub article: MatrixArticle,
    /// The searches that found it, in their order.
    pub sources: Vec<String>,
    /// Out of the screening as a duplicate: marked by the person, or a
    /// second record of a work (see `same_as`).
    pub duplicate: bool,
    /// The record this one repeats, when two devices brought the same work
    /// in at once: it counts as a duplicate of that one, and only that one
    /// is screened.
    pub same_as: Option<String>,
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

/// One reviewer's progress at one stage.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ReviewerStage {
    /// Records of the stage this reviewer decided.
    pub decided: u32,
    /// The reviewer said they finished the stage.
    pub finished: bool,
}

/// One reviewer of the screening: anyone who decided a record or said
/// they finished a stage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreeningReviewer {
    pub id: String,
    /// The name they go by; empty when they gave none.
    pub name: String,
    pub ta: ReviewerStage,
    pub ft: ReviewerStage,
}

/// One stage of the screening as a whole.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct StageRound {
    /// The records to screen at the stage (duplicates left out; at the
    /// full text, those that passed the first stage).
    pub records: u32,
    /// The outcomes show: always, unless the screening is blind and some
    /// reviewer has not yet finished the stage (or fewer than two did).
    pub revealed: bool,
}

/// How far two reviewers agree at one stage, over the records both
/// decided.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Agreement {
    pub stage: Stage,
    pub a: String,
    pub b: String,
    /// Records both decided.
    pub records: u32,
    /// Records both decided alike.
    pub agreed: u32,
    /// Cohen's kappa, from -1 to 1 (1: full agreement; 0: what chance
    /// alone gives). None when it cannot be worked out: no record, or
    /// both put every record in one and the same class.
    pub kappa: Option<f64>,
}

/// A screening written as CSV: its title (empty when it has none), the
/// text, and how many records named a guarded article by its note's title
/// alone because the person did not say to put the record in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreeningExport {
    pub title: String,
    pub text: String,
    pub left_out: usize,
}

/// A whole screening.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ScreeningView {
    pub title: String,
    /// This vault's reviewer id: the key its decisions are kept under.
    pub me: String,
    pub blind: bool,
    pub sources: Vec<ScreeningSource>,
    pub reasons: Vec<ScreeningReason>,
    pub records: Vec<ScreeningRecord>,
    /// The reviewers, by id.
    pub reviewers: Vec<ScreeningReviewer>,
    pub ta: StageRound,
    pub ft: StageRound,
    /// Each pair of reviewers at each revealed stage.
    pub agreement: Vec<Agreement>,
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
    /// Makes the screening blind, or open again. Opening a blind
    /// screening shows every decision at once, so the editor asks first.
    SetBlind {
        blind: bool,
    },
    /// The name this reviewer goes by in the screening (empty: none). The
    /// reviewer is the vault's own, as for [`ScreeningOp::Decide`].
    SetName {
        name: String,
        #[serde(skip_deserializing)]
        reviewer: String,
    },
    /// This reviewer finished `stage` (every record of it decided), or
    /// takes that back. The reviewer is the vault's own.
    Finish {
        stage: Stage,
        done: bool,
        #[serde(skip_deserializing)]
        reviewer: String,
    },
    /// Settles the reviewers' disagreement on `record` at `stage`, or
    /// takes the settlement back (no verdict). Only a disagreement the
    /// stage shows can be settled. `reviewer`, the vault's own, is kept as
    /// the one who settled it.
    Resolve {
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
        cite: Cite,
    },
    /// Search `source` found record `record` again: one record, counted
    /// once. A record no live search kept comes back screened afresh, its
    /// old decisions and duplicate mark dropped. Only the app writes it.
    #[serde(skip_deserializing)]
    Found {
        source: String,
        record: String,
    },
    /// Record `record`, kept without a DOI, learns its DOI `doi`: an
    /// import found it under that DOI, or its article note has it now. So
    /// a later copy with another DOI is never taken for it. Only the app
    /// writes it.
    #[serde(skip_deserializing)]
    LearnDoi {
        record: String,
        doi: String,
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
    cite: Option<Cite>,
}

/// What a record keeps of its article when it is brought in: enough to
/// name it without the article's note (a screening shared with someone
/// who does not have it), and to tell it is the same work as another
/// record. Every field is cut to a bounded length, here and when read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cite {
    pub title: String,
    pub key: String,
    pub year: Option<i32>,
    pub doi: String,
    /// The title key ([`qn_cite::Reference::title_key`]) as an identity
    /// (see [`ident`]).
    pub work: String,
    /// The normalized DOI as an identity (see [`ident`]); empty for a
    /// copy without one, or one stored before it was kept (then read
    /// from `doi`).
    pub doi_key: String,
}

/// `s` on one line and at most `max` characters.
fn clip(s: &str, max: usize) -> String {
    s.trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max)
        .collect()
}

/// `s` (a DOI or a title key) as an identity of at most `max`
/// characters: itself on one line when it fits, else `#` and a hash of
/// the whole. Cutting it would make two long values that share their
/// start one work, like two books told apart by their first page only.
fn ident(s: &str, max: usize) -> String {
    let line = clip(s, usize::MAX);
    if line.chars().count() <= max {
        line
    } else {
        format!("#{}", qn_crypto::file_fingerprint(line.as_bytes()))
    }
}

/// The identity of DOI `doi` as written anywhere: normalized, then
/// bounded, so two spellings of one DOI are one.
fn doi_ident(doi: &str) -> Option<String> {
    qn_cite::normalize_doi(doi).map(|d| ident(&d, MAX_CITE_FIELD))
}

impl Cite {
    /// What a record keeps of reference `r`.
    fn of(r: &qn_cite::Reference) -> Self {
        Self {
            title: r.title.clone(),
            key: r.usable_key().unwrap_or_default().to_owned(),
            year: r.issued.map(|d| d.year),
            doi: r.doi.clone(),
            work: r
                .title_key()
                .map(|t| ident(&t, MAX_CITE_WORK))
                .unwrap_or_default(),
            doi_key: doi_ident(&r.doi).unwrap_or_default(),
        }
        .clipped()
    }

    /// The same, every field cut to its length: a value synced from
    /// elsewhere may be anything.
    fn clipped(self) -> Self {
        Self {
            title: clip(&self.title, MAX_CITE_TITLE),
            key: clip(&self.key, MAX_CITE_FIELD),
            year: self.year,
            doi: clip(&self.doi, MAX_CITE_FIELD),
            // An identity made by `ident` fits as it is.
            work: clip(&self.work, MAX_CITE_WORK),
            doi_key: clip(&self.doi_key, MAX_CITE_FIELD),
        }
    }

    /// The work this copy is of.
    fn work(&self) -> WorkKey {
        let doi = Some(self.doi_key.clone()).filter(|d| !d.is_empty());
        WorkKey {
            doi: doi.or_else(|| doi_ident(&self.doi)),
            title: Some(self.work.clone()).filter(|w| !w.is_empty()),
        }
    }

    /// Names `a` from this copy when its note is not on this device (or
    /// was never shared): it stays marked missing. A held article stays
    /// unnamed: the copy holds the record the closed drawer keeps back.
    fn name(&self, a: &mut MatrixArticle) {
        if a.missing && a.title.is_empty() && !a.held {
            a.title.clone_from(&self.title);
            a.key.clone_from(&self.key);
            a.year = self.year;
            a.doi.clone_from(&self.doi);
        }
    }
}

/// What tells one work from another: its DOI, and its title key (title,
/// year and first author), either of which may be missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WorkKey {
    doi: Option<String>,
    title: Option<String>,
}

impl WorkKey {
    /// The work reference `r` is a copy of, as a record keeps it.
    fn of(r: &qn_cite::Reference) -> Self {
        Self {
            doi: doi_ident(&r.doi),
            title: r.title_key().map(|t| ident(&t, MAX_CITE_WORK)),
        }
    }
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
    /// Blind screening: outcomes show only once every reviewer finished.
    blind: bool,
    /// The names reviewers go by, by reviewer.
    names: HashMap<String, String>,
    /// The stages each reviewer said they finished.
    finished: HashSet<(String, Stage)>,
    /// The settled disagreements, by record and stage.
    settled: HashMap<(String, Stage), Settlement>,
    /// Whether the title-and-abstract stage shows its outcomes (the full
    /// text opens only then), worked out when a full-text decision first
    /// needs it in a save, and again after any change that may move it.
    ta_open: Option<bool>,
    /// The records that repeat an earlier one (see [`Model::works`]),
    /// worked out when a decision first needs them in a save, and again
    /// after a change to the records.
    twins: Option<Twins>,
    /// How many records live searches keep (see [`Model::live_count`]).
    lives: Option<usize>,
}

/// The records that repeat another, read both ways round, like a guest
/// list that says who came with whom and, for each host, who came along.
#[derive(Debug, Default, Clone)]
struct Twins {
    /// Each repeat, with the record it repeats.
    of: HashMap<String, String>,
    /// Each record that others repeat, with those repeats in the records'
    /// order.
    repeats: HashMap<String, Vec<String>>,
}

impl Twins {
    /// The repeats of `rec`, in the records' order (none for most).
    fn of_record(&self, rec: &str) -> &[String] {
        self.repeats.get(rec).map_or(&[], Vec::as_slice)
    }
}

/// Copies sorted into works, each work with what stands for it (a
/// record, a note), to tell whether another copy is one of them: the same
/// DOI, or the same title, year and first author when a copy has no DOI,
/// as databases often leave it out. Two copies with different DOIs stay
/// two works, and a copy without one joins a work only when its title
/// leaves no doubt which: like a letter with no house number, delivered
/// when the street has one house, kept apart when it has two.
struct Works<T> {
    /// Each work: what stands for it, and its DOI once one is known.
    works: Vec<(T, Option<String>)>,
    /// The work of each DOI.
    by_doi: HashMap<String, usize>,
    /// The works with a copy of each title key, each once, in order.
    by_title: HashMap<String, Vec<usize>>,
}

impl<T: Clone> Works<T> {
    /// Sorts `copies` (each with what would stand for it) into works, and
    /// tells the work of each copy. The DOIs come first, so the result is
    /// the same in any order: a copy without a DOI joins the one work with
    /// a DOI that has its title, else the work of that title's copies
    /// without one. A work stands for itself by its first copy.
    fn group(copies: &[(WorkKey, T)]) -> (Self, Vec<usize>) {
        let mut works = Self {
            works: Vec::new(),
            by_doi: HashMap::new(),
            by_title: HashMap::new(),
        };
        let mut of = vec![usize::MAX; copies.len()];
        for (i, (k, t)) in copies.iter().enumerate() {
            let Some(doi) = &k.doi else { continue };
            let w = match works.by_doi.get(doi) {
                Some(&w) => w,
                None => works.open(t.clone(), Some(doi.clone())),
            };
            works.titled(w, k);
            of[i] = w;
        }
        for (i, (k, t)) in copies.iter().enumerate() {
            if k.doi.is_some() {
                continue;
            }
            let found = k.title.as_ref().and_then(|title| {
                let ws = works.by_title.get(title)?;
                let plain = ws.iter().find(|&&w| works.works[w].1.is_none());
                let only = (ws.len() == 1).then(|| ws[0]);
                plain.or(only.as_ref()).copied()
            });
            let w = found.unwrap_or_else(|| works.open(t.clone(), None));
            works.titled(w, k);
            of[i] = w;
        }
        // Each work stands for itself by its first copy.
        let mut first = vec![false; works.works.len()];
        for (i, &w) in of.iter().enumerate() {
            if !std::mem::replace(&mut first[w], true) {
                works.works[w].0 = copies[i].1.clone();
            }
        }
        (works, of)
    }

    /// A new work standing for itself by `t`; its place.
    fn open(&mut self, t: T, doi: Option<String>) -> usize {
        let w = self.works.len();
        if let Some(d) = &doi {
            self.by_doi.insert(d.clone(), w);
        }
        self.works.push((t, doi));
        w
    }

    /// Lists work `w` under the title of copy `k`.
    fn titled(&mut self, w: usize, k: &WorkKey) {
        if let Some(title) = &k.title {
            let ws = self.by_title.entry(title.clone()).or_default();
            if !ws.contains(&w) {
                ws.push(w);
            }
        }
    }

    /// What stands for the work copy `k` is of, if it is one of these,
    /// and whether the copy gave that work its DOI. A copy with a DOI is
    /// taken for a work without one only when that work is the only one
    /// of its title; it then has the DOI, so no other DOI's copy is taken
    /// for it after. A copy with neither a DOI nor a title is never taken
    /// for another.
    fn place(&mut self, k: &WorkKey) -> Option<(T, bool)> {
        let title = k.title.as_ref();
        let Some(doi) = &k.doi else {
            let ws = self.by_title.get(title?)?;
            let plain = ws.iter().find(|&&w| self.works[w].1.is_none());
            let w = plain.copied().or_else(|| (ws.len() == 1).then(|| ws[0]))?;
            return Some((self.works[w].0.clone(), false));
        };
        if let Some(&w) = self.by_doi.get(doi) {
            return Some((self.works[w].0.clone(), false));
        }
        let &[w] = self.by_title.get(title?)?.as_slice() else {
            return None;
        };
        if self.works[w].1.is_some() {
            return None;
        }
        self.works[w].1 = Some(doi.clone());
        self.by_doi.insert(doi.clone(), w);
        Some((self.works[w].0.clone(), true))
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
    (first.verdict.outcome(), first.reason.clone())
}

impl Verdict {
    /// Every verdict, for counting them.
    const ALL: [Self; 4] = [Self::Include, Self::Exclude, Self::Maybe, Self::Missing];

    /// The verdict as its stored JSON writes it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Include => "include",
            Self::Exclude => "exclude",
            Self::Maybe => "maybe",
            Self::Missing => "missing",
        }
    }

    /// Whether a decision at `stage` may be this verdict: "missing" is
    /// only for the full text.
    fn fits(self, stage: Stage) -> bool {
        !(self == Self::Missing && stage == Stage::Ta)
    }

    /// What a stage comes to when every decision is this one.
    fn outcome(self) -> Outcome {
        match self {
            Self::Include => Outcome::Include,
            Self::Exclude => Outcome::Exclude,
            Self::Maybe => Outcome::Maybe,
            Self::Missing => Outcome::Missing,
        }
    }
}

/// Cohen's kappa of two reviewers' decisions on the same records, as
/// `(a, b)` pairs: how far they agree beyond what chance alone gives,
/// `(observed - chance) / (1 - chance)`. None for no record, or when
/// chance alone already makes them agree on every record (both put all
/// the records in one and the same class), where the formula divides by
/// zero.
///
/// Analogy: two judges scoring the same dives. Agreeing on 9 of 10 means
/// little if both give every dive the same score; kappa takes off the
/// share they would have matched by luck.
fn kappa(pairs: &[(Verdict, Verdict)]) -> Option<f64> {
    if pairs.is_empty() {
        return None;
    }
    let share = |n: usize, of: usize| {
        let at_most = |k: usize| f64::from(u32::try_from(k).unwrap_or(u32::MAX));
        at_most(n) / at_most(of)
    };
    let n = pairs.len();
    let observed = share(pairs.iter().filter(|(a, b)| a == b).count(), n);
    let chance: f64 = Verdict::ALL
        .iter()
        .map(|c| {
            let by_a = share(pairs.iter().filter(|(a, _)| a == c).count(), n);
            let by_b = share(pairs.iter().filter(|(_, b)| b == c).count(), n);
            by_a * by_b
        })
        .sum();
    if (1.0 - chance).abs() < 1e-12 {
        return None;
    }
    Some((observed - chance) / (1.0 - chance))
}

/// One stage of the screening as a whole: the records to screen at it
/// (each the record a work is decided on), how many of them each reviewer
/// decided, and whether its outcomes show.
struct Round<'a> {
    records: Vec<&'a str>,
    decided: BTreeMap<&'a str, usize>,
    revealed: bool,
}

impl Round<'_> {
    /// The stage as the editor shows it.
    fn view(&self) -> StageRound {
        StageRound {
            records: u32::try_from(self.records.len()).unwrap_or(u32::MAX),
            revealed: self.revealed,
        }
    }

    /// What reviewer `who` did at the stage, finished being told by
    /// `finished`.
    fn of(&self, who: &str, finished: bool) -> ReviewerStage {
        let decided = self.decided.get(who).copied().unwrap_or_default();
        ReviewerStage {
            decided: u32::try_from(decided).unwrap_or(u32::MAX),
            finished,
        }
    }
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
                ["blind"] => m.blind = value == Value::Bool(true),
                ["v", who, "name"] if valid_id(who) => {
                    if let Value::String(name) = value {
                        m.names.insert((*who).to_owned(), name);
                    }
                }
                ["f", who, stage] if valid_id(who) && value == Value::Bool(true) => {
                    if let Some(stage) = Stage::parse(stage) {
                        m.finished.insert(((*who).to_owned(), stage));
                    }
                }
                ["z", stage, rec] if valid_id(rec) => {
                    let stored = serde_json::from_value::<Stored>(value).ok();
                    let stored = stored.filter(|s| valid_id(&s.by));
                    // A settlement the stage could not take (a damaged
                    // "missing" at title and abstract) is left out; an
                    // exclusion whose reason was removed since still
                    // counts, under "no reason".
                    let stage = Stage::parse(stage);
                    let fits = |s: &Stored| stage.is_some_and(|st| s.v.fits(st));
                    if let (Some(stage), Some(s)) = (stage, stored.filter(fits)) {
                        let vote = Vote {
                            verdict: s.v,
                            reason: s.why,
                        };
                        let settlement = Settlement {
                            vote,
                            by: s.by,
                            on: s.on,
                        };
                        m.settled.insert(((*rec).to_owned(), stage), settlement);
                    }
                }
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
                let cite = f
                    .get("cite")
                    .and_then(|v| serde_json::from_value::<Cite>(v.clone()).ok())
                    .map(Cite::clipped);
                m.records.insert(
                    id,
                    Record {
                        note,
                        at,
                        dup,
                        cite,
                    },
                );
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

    /// How many stored records a live search keeps.
    fn live_records(&self) -> usize {
        self.records.keys().filter(|r| self.live(r)).count()
    }

    /// The same, counted once per save and kept up to date by the ops
    /// that change it, so a large import does not count again per record.
    fn live_count(&mut self) -> usize {
        if let Some(n) = self.lives {
            return n;
        }
        let n = self.live_records();
        self.lives = Some(n);
        n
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

    /// The works of the live records, each known by what its citation
    /// says, and the records that repeat one (see [`Model::works_by`]).
    fn works(&self) -> (Works<String>, Twins) {
        self.works_by(|r| r.cite.as_ref().map(Cite::work))
    }

    /// The works of the live records, each known by `key`, and the records
    /// that repeat one: the first record of a work, in the records' order,
    /// stands for it; a later record of the same work (two devices brought
    /// it in at once, each with its own note) repeats that one. Every
    /// device sees the records in the same order, so all pick the same
    /// one. A record marked a duplicate is out of it: the mark is on that
    /// record alone, whichever of two copies carries it.
    fn works_by(&self, key: impl Fn(&Record) -> Option<WorkKey>) -> (Works<String>, Twins) {
        let copies: Vec<(WorkKey, String)> = self
            .record_order()
            .into_iter()
            .filter(|(_, r)| !r.dup)
            .filter_map(|(id, r)| Some((key(r)?, id.clone())))
            .collect();
        let (works, of) = Works::group(&copies);
        let mut twins = Twins::default();
        for ((_, id), w) in copies.iter().zip(of) {
            let first = &works.works[w].0;
            if first != id {
                // The records come in order, so each list of repeats is in
                // order too.
                twins
                    .repeats
                    .entry(first.clone())
                    .or_default()
                    .push(id.clone());
                twins.of.insert(id.clone(), first.clone());
            }
        }
        (works, twins)
    }

    /// The records that repeat an earlier one, each with the one it
    /// repeats, worked out once per save.
    fn twins(&mut self) -> &Twins {
        if self.twins.is_none() {
            self.twins = Some(self.works().1);
        }
        self.twins.get_or_insert_default()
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
    /// order, as `(reviewer, vote)`. A decision left on one of `repeats`
    /// (the records found later to repeat `rec`, two devices having
    /// brought the work in at once) counts for `rec`, as a letter sent to
    /// an old address still reaches the person: per reviewer, the decision
    /// on `rec` itself wins, else the one on the earliest repeat.
    fn votes(&self, stage: Stage, rec: &str, repeats: &[String]) -> Vec<(&String, &Vote)> {
        let mut by_who: BTreeMap<&String, &Vote> = BTreeMap::new();
        for r in std::iter::once(rec).chain(repeats.iter().map(String::as_str)) {
            let on_r = self
                .decisions
                .range((r.to_owned(), stage, String::new())..)
                .take_while(|((at, s, _), _)| at == r && *s == stage);
            for ((_, _, who), vote) in on_r {
                by_who.entry(who).or_insert(vote);
            }
        }
        by_who.into_iter().collect()
    }

    /// The settlement of a disagreement on `rec` at `stage`: the one on
    /// `rec` itself, else on the earliest of its `repeats`.
    fn settlement(&self, stage: Stage, rec: &str, repeats: &[String]) -> Option<&Settlement> {
        std::iter::once(rec)
            .chain(repeats.iter().map(String::as_str))
            .find_map(|r| self.settled.get(&(r.to_owned(), stage)))
    }

    /// What `votes` (every decision on `rec` at `stage`, by reviewer)
    /// come to, a disagreement giving way to its settlement when the
    /// settlement was made on these very decisions: the outcome, its
    /// reason, and whether it is a settlement.
    fn settle(
        &self,
        stage: Stage,
        rec: &str,
        repeats: &[String],
        votes: &[(&String, &Vote)],
    ) -> (Outcome, String, bool) {
        let all: Vec<&Vote> = votes.iter().map(|v| v.1).collect();
        let (outcome, reason) = outcome_of(&all);
        if outcome == Outcome::Conflict
            && let Some(s) = self.settlement(stage, rec, repeats)
            && s.on == fingerprint(votes)
        {
            return (s.vote.verdict.outcome(), s.vote.reason.clone(), true);
        }
        (outcome, reason, false)
    }

    /// Where `rec` stands at `stage`, every decision taken together (see
    /// [`Model::settle`]).
    fn outcome(&self, stage: Stage, rec: &str, repeats: &[String]) -> Outcome {
        let votes = self.votes(stage, rec, repeats);
        self.settle(stage, rec, repeats, &votes).0
    }

    /// Where `rec` stands at `stage`, seen by reviewer `me`, with the
    /// decisions left on its `repeats`. A stage not `revealed` (blind and
    /// not yet finished by every reviewer) tells only `me`'s decision.
    fn stage(
        &self,
        stage: Stage,
        rec: &str,
        me: &str,
        repeats: &[String],
        revealed: bool,
    ) -> StageState {
        let votes = self.votes(stage, rec, repeats);
        let mine = votes
            .iter()
            .find(|(w, _)| *w == me)
            .map(|(_, v)| (*v).clone());
        if !revealed {
            // Only `me`'s own decision: not even how many others decided.
            let voters = usize::from(mine.is_some());
            return StageState {
                mine,
                outcome: Outcome::Pending,
                reason: String::new(),
                voters,
                resolved: false,
                hidden: true,
                votes: Vec::new(),
            };
        }
        let voters = votes.len();
        let (outcome, reason, resolved) = self.settle(stage, rec, repeats, &votes);
        // The decisions side by side, for the team to settle or look back
        // on a disagreement.
        let disagree = resolved || outcome == Outcome::Conflict;
        let votes = if disagree {
            votes
                .iter()
                .map(|(w, v)| ReviewerVote {
                    reviewer: (*w).clone(),
                    verdict: v.verdict,
                    reason: v.reason.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        StageState {
            mine,
            outcome,
            reason,
            voters,
            resolved,
            hidden: false,
            votes,
        }
    }

    /// Whether the outcomes of `stage` show, given how many records of it
    /// each reviewer `decided` out of `records`: always in an open
    /// screening; in a blind one, once at least two reviewers took part
    /// and each of them decided every record and said they finished. A new
    /// search brought in later hides the stage again until its records are
    /// decided too.
    fn revealed(&self, stage: Stage, decided: &BTreeMap<&str, usize>, records: usize) -> bool {
        if !self.blind {
            return true;
        }
        let mut roster: BTreeSet<&str> = decided.keys().copied().collect();
        let done = self.finished.iter().filter(|(_, s)| *s == stage);
        roster.extend(done.map(|(w, _)| w.as_str()));
        roster.len() >= 2
            && roster.iter().all(|w| {
                // A reviewer known only by "finished" decided nothing:
                // enough for a stage with no record, never for one with.
                self.finished.contains(&((*w).to_owned(), stage))
                    && decided.get(w).copied().unwrap_or_default() == records
            })
    }

    /// The round of `stage` over `records`, which shows only when `open`
    /// (the full text, once the first stage shows) and [`Model::revealed`].
    fn round<'a>(
        &'a self,
        stage: Stage,
        records: Vec<&'a str>,
        twins: &Twins,
        open: bool,
    ) -> Round<'a> {
        let mut decided: BTreeMap<&str, usize> = BTreeMap::new();
        for id in &records {
            for (who, _) in self.votes(stage, id, twins.of_record(id)) {
                *decided.entry(who.as_str()).or_default() += 1;
            }
        }
        let revealed = open && self.revealed(stage, &decided, records.len());
        Round {
            records,
            decided,
            revealed,
        }
    }

    /// The title-and-abstract round: every live record that is neither
    /// marked a duplicate nor repeats another.
    fn round_ta<'a>(&'a self, twins: &Twins) -> Round<'a> {
        let records = self
            .record_order()
            .into_iter()
            .filter(|(id, r)| !r.dup && !twins.of.contains_key(*id))
            .map(|(id, _)| id.as_str())
            .collect();
        self.round(Stage::Ta, records, twins, true)
    }

    /// The full-text round: the records the first stage let through, once
    /// it shows.
    fn round_ft<'a>(&'a self, twins: &Twins, ta: &Round<'a>) -> Round<'a> {
        let records = if ta.revealed {
            ta.records
                .iter()
                .copied()
                .filter(|id| self.outcome(Stage::Ta, id, twins.of_record(id)) == Outcome::Include)
                .collect()
        } else {
            Vec::new()
        };
        self.round(Stage::Ft, records, twins, ta.revealed)
    }

    /// Whether the title-and-abstract stage shows its outcomes, kept until
    /// a change may move it (see [`Model::apply`]).
    fn ta_open(&mut self) -> bool {
        if !self.blind {
            return true;
        }
        if let Some(open) = self.ta_open {
            return open;
        }
        self.twins();
        let open = self
            .twins
            .as_ref()
            // Kept right above, so always there; were it not, the stage
            // stays closed rather than shown.
            .is_some_and(|twins| self.round_ta(twins).revealed);
        self.ta_open = Some(open);
        open
    }

    /// The round of `stage` as the saves so far left it, worked out with
    /// `f`.
    fn with_round<T>(&mut self, stage: Stage, f: impl FnOnce(&Round<'_>) -> T) -> Option<T> {
        self.twins();
        let twins = self.twins.as_ref()?;
        let ta = self.round_ta(twins);
        Some(match stage {
            Stage::Ta => f(&ta),
            Stage::Ft => f(&self.round_ft(twins, &ta)),
        })
    }

    /// Each pair of reviewers at the stage of `round`, when it shows, over
    /// the records both decided.
    fn agreement(&self, stage: Stage, round: &Round<'_>, twins: &Twins) -> Vec<Agreement> {
        if !round.revealed {
            return Vec::new();
        }
        let mut pairs: BTreeMap<(&str, &str), Vec<(Verdict, Verdict)>> = BTreeMap::new();
        for id in &round.records {
            let votes = self.votes(stage, id, twins.of_record(id));
            for (i, (a, va)) in votes.iter().enumerate() {
                for (b, vb) in &votes[i + 1..] {
                    let pair = (a.as_str(), b.as_str());
                    pairs
                        .entry(pair)
                        .or_default()
                        .push((va.verdict, vb.verdict));
                }
            }
        }
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        pairs
            .into_iter()
            .map(|((a, b), p)| Agreement {
                stage,
                a: a.to_owned(),
                b: b.to_owned(),
                records: count(p.len()),
                agreed: count(p.iter().filter(|(x, y)| x == y).count()),
                kappa: kappa(&p),
            })
            .collect()
    }

    /// The reviewers: everyone who decided a record of a stage or said
    /// they finished one, and `me`, by id, with their progress.
    fn reviewers(&self, me: &str, ta: &Round<'_>, ft: &Round<'_>) -> Vec<ScreeningReviewer> {
        let mut ids: BTreeSet<&str> = ta
            .decided
            .keys()
            .chain(ft.decided.keys())
            .copied()
            .collect();
        ids.extend(self.finished.iter().map(|(w, _)| w.as_str()));
        ids.insert(me);
        let finished = |w: &str, s: Stage| self.finished.contains(&(w.to_owned(), s));
        ids.into_iter()
            .map(|w| ScreeningReviewer {
                id: w.to_owned(),
                name: self.names.get(w).cloned().unwrap_or_default(),
                ta: ta.of(w, finished(w, Stage::Ta)),
                ft: ft.of(w, finished(w, Stage::Ft)),
            })
            .collect()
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
        let (_, twins) = self.works();
        let ta_round = self.round_ta(&twins);
        let ft_round = self.round_ft(&twins, &ta_round);
        let records: Vec<ScreeningRecord> = self
            .record_order()
            .into_iter()
            .map(|(id, r)| {
                let mut found: Vec<&String> = self.found_by(id).collect();
                found.sort_by_key(|s| place.get(s.as_str()));
                // A repeat shows where the work stands, decided on the
                // record it repeats.
                let same_as = twins.of.get(id).cloned();
                let main = same_as.as_ref().unwrap_or(id);
                let repeats = twins.of_record(main);
                let ta = self.stage(Stage::Ta, main, me, repeats, ta_round.revealed);
                let ft = (ta.outcome == Outcome::Include)
                    .then(|| self.stage(Stage::Ft, main, me, repeats, ft_round.revealed));
                let mut article = name(&r.note);
                if let Some(cite) = &r.cite {
                    cite.name(&mut article);
                }
                ScreeningRecord {
                    id: id.clone(),
                    note: r.note.clone(),
                    article,
                    sources: found.into_iter().cloned().collect(),
                    duplicate: r.dup || same_as.is_some(),
                    same_as,
                    ta,
                    ft,
                }
            })
            .collect();
        let prisma = Self::prisma(&sources, &reasons, &records);
        let mut agreement = self.agreement(Stage::Ta, &ta_round, &twins);
        agreement.extend(self.agreement(Stage::Ft, &ft_round, &twins));
        ScreeningView {
            title: self.title.clone(),
            me: me.to_owned(),
            blind: self.blind,
            sources,
            reasons,
            records,
            reviewers: self.reviewers(me, &ta_round, &ft_round),
            ta: ta_round.view(),
            ft: ft_round.view(),
            agreement,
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

    /// Checks that `rec` (with its `repeats`) is screened at `stage`: a
    /// live record that is not a duplicate, and at the full text one the
    /// first stage let through, once that stage shows.
    fn check_screened(&mut self, stage: Stage, rec: &str, repeats: &[String]) -> Result<()> {
        if self.record(rec)?.dup {
            return Err(bad("a duplicate is not screened"));
        }
        if self.twins().of.contains_key(rec) {
            return Err(bad("the record repeats another"));
        }
        if stage == Stage::Ft
            && !(self.ta_open() && self.outcome(Stage::Ta, rec, repeats) == Outcome::Include)
        {
            return Err(bad("the record did not pass title and abstract"));
        }
        Ok(())
    }

    /// Checks a decision against the stage it is for: "missing" is only
    /// for the full text, a full-text exclusion needs its reason, and a
    /// reason goes only with an exclusion.
    fn check_verdict(&self, stage: Stage, vote: &Vote) -> Result<()> {
        match vote.verdict {
            v if !v.fits(stage) => Err(bad("only a full text can be missing")),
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
        for stage in [Stage::Ta, Stage::Ft] {
            if self.settled.remove(&(rec.to_owned(), stage)).is_some() {
                edits.insert(format!("z:{}:{rec}", stage.as_str()), None);
            }
        }
    }

    /// Whether `op` may move the outcomes of the first stage or who
    /// finished it, so that whether it shows must be asked again: any
    /// change but those of the full text alone, a settlement (it moves
    /// outcomes, never whether they show), and words.
    fn moves_ta_round(op: &ScreeningOp) -> bool {
        !matches!(
            op,
            ScreeningOp::Decide {
                stage: Stage::Ft,
                ..
            } | ScreeningOp::Finish {
                stage: Stage::Ft,
                ..
            } | ScreeningOp::Resolve { .. }
                | ScreeningOp::SetName { .. }
                | ScreeningOp::SetTitle { .. }
                | ScreeningOp::AddReason { .. }
                | ScreeningOp::SetReason { .. }
                | ScreeningOp::MoveReason { .. }
                | ScreeningOp::SetSource { .. }
        )
    }

    /// Checks one op against the screening as the earlier ops left it,
    /// then records it in the model and in `edits`.
    fn apply(&mut self, op: &ScreeningOp, edits: &mut Edits) -> Result<()> {
        if Self::moves_ta_round(op) {
            self.ta_open = None;
        }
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
                        let repeats = self.twins().of_record(record).to_vec();
                        self.check_screened(*stage, record, &repeats)?;
                        self.check_verdict(*stage, &vote)?;
                        edits.insert(key, Some(vote.json("", "")?));
                        self.decisions.insert(place, vote);
                    }
                    None => {
                        self.record(record)?;
                        edits.insert(key, None);
                        self.decisions.remove(&place);
                        // The reviewer's decision left on a repeat counted
                        // for this record, so undoing here undoes it too.
                        for r in self.twins().of_record(record).to_vec() {
                            edits.insert(format!("d:{reviewer}:{}:{r}", stage.as_str()), None);
                            self.decisions.remove(&(r, *stage, reviewer.clone()));
                        }
                    }
                }
            }
            ScreeningOp::SetBlind { blind } => {
                edits.insert("blind".into(), blind.then(|| "true".to_owned()));
                self.blind = *blind;
            }
            ScreeningOp::SetName { name, reviewer } => {
                if !valid_id(reviewer) {
                    return Err(bad("unknown reviewer"));
                }
                check_label(Self::NAME, name, MAX_REVIEWER_NAME, "reviewer name")?;
                let key = format!("v:{reviewer}:name");
                if name.trim().is_empty() {
                    edits.insert(key, None);
                    self.names.remove(reviewer);
                } else {
                    edits.insert(key, Some(json_str(name)));
                    self.names.insert(reviewer.clone(), name.clone());
                }
            }
            ScreeningOp::Finish {
                stage,
                done,
                reviewer,
            } => self.finish(*stage, *done, reviewer, edits)?,
            ScreeningOp::Resolve {
                stage,
                record,
                verdict,
                reason,
                reviewer,
            } => self.resolve(*stage, record, verdict.as_ref(), reason, reviewer, edits)?,
            ScreeningOp::MarkDuplicate { record, duplicate } => {
                self.record(record)?;
                let key = format!("r:{record}:dup");
                edits.insert(key, duplicate.then(|| "true".to_owned()));
                if let Some(r) = self.records.get_mut(record) {
                    r.dup = *duplicate;
                }
                // A marked record leaves its work, so the repeats change.
                self.twins = None;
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
            ScreeningOp::AddRecord {
                id,
                note,
                source,
                cite,
            } => {
                if !self.sources.contains_key(source) {
                    return Err(bad("unknown search"));
                }
                if !valid_id(id) || self.records.contains_key(id) {
                    return Err(bad("malformed or used record id"));
                }
                if self.live_count() >= MAX_SCREENING_RECORDS {
                    return Err(bad("too many records"));
                }
                if self.records.len() >= MAX_KEPT_RECORDS {
                    return Err(bad("too many records kept"));
                }
                if !valid_note(note) {
                    return Err(bad("malformed note id"));
                }
                let at = self.next_at();
                edits.insert(format!("r:{id}:note"), Some(json_str(note)));
                edits.insert(format!("r:{id}:at"), Some(at.to_string()));
                edits.insert(format!("h:{source}:{id}"), Some("true".into()));
                let cite = cite.clone().clipped();
                edits.insert(format!("r:{id}:cite"), Some(serde_json::to_string(&cite)?));
                let (note, dup, cite) = (note.clone(), false, Some(cite));
                self.records.insert(
                    id.clone(),
                    Record {
                        note,
                        at,
                        dup,
                        cite,
                    },
                );
                self.hit(source, id);
                self.twins = None;
                if let Some(n) = &mut self.lives {
                    *n += 1;
                }
            }
            ScreeningOp::Found { source, record } => {
                if !self.sources.contains_key(source) {
                    return Err(bad("unknown search"));
                }
                // A stored record no live search keeps may be taken up
                // again by a new search: it comes back screened afresh,
                // without the decisions and the duplicate mark it had.
                if !self.records.contains_key(record) {
                    return Err(bad("unknown record"));
                }
                if !self.live(record) {
                    if self.live_count() >= MAX_SCREENING_RECORDS {
                        return Err(bad("too many records"));
                    }
                    if let Some(n) = &mut self.lives {
                        *n += 1;
                    }
                    self.drop_decisions(record, edits);
                    if let Some(r) = self.records.get_mut(record) {
                        r.dup = false;
                    }
                    edits.insert(format!("r:{record}:dup"), None);
                }
                edits.insert(format!("h:{source}:{record}"), Some("true".into()));
                self.hit(source, record);
                self.twins = None;
            }
            ScreeningOp::LearnDoi { record, doi } => {
                let key = doi_ident(doi).ok_or_else(|| bad("not a DOI"))?;
                let cite = self
                    .records
                    .get_mut(record)
                    .and_then(|r| r.cite.as_mut())
                    .ok_or_else(|| bad("unknown record"))?;
                if cite.work().doi.is_some() {
                    return Err(bad("the record has its DOI"));
                }
                cite.doi = clip(doi, MAX_CITE_FIELD);
                cite.doi_key = key;
                let json = serde_json::to_string(&*cite)?;
                edits.insert(format!("r:{record}:cite"), Some(json));
                self.twins = None;
            }
        }
        Ok(())
    }

    /// Reviewer `who` finished `stage` (`done`) or takes it back. Finishing
    /// asks that every record of the stage be decided, and the full text
    /// that the first stage show.
    fn finish(&mut self, stage: Stage, done: bool, who: &str, edits: &mut Edits) -> Result<()> {
        if !valid_id(who) {
            return Err(bad("unknown reviewer"));
        }
        let key = format!("f:{who}:{}", stage.as_str());
        let place = (who.to_owned(), stage);
        if !done {
            edits.insert(key, None);
            self.finished.remove(&place);
            return Ok(());
        }
        if stage == Stage::Ft && !self.ta_open() {
            return Err(bad("the title and abstract stage is not finished"));
        }
        let left = self.with_round(stage, |r| {
            r.records.len() - r.decided.get(who).copied().unwrap_or_default()
        });
        if left.is_none_or(|n| n > 0) {
            return Err(bad("decide every record of the stage first"));
        }
        edits.insert(key, Some("true".into()));
        self.finished.insert(place);
        Ok(())
    }

    /// Settles the disagreement on `rec` at `stage` with `verdict` (and
    /// its `reason`), kept as settled by `who`; no verdict takes the
    /// settlement back. A settlement needs a disagreement the stage
    /// shows, and follows the rules of any decision there.
    fn resolve(
        &mut self,
        stage: Stage,
        rec: &str,
        verdict: Option<&Verdict>,
        reason: &str,
        who: &str,
        edits: &mut Edits,
    ) -> Result<()> {
        if !valid_id(who) {
            return Err(bad("unknown reviewer"));
        }
        let repeats = self.twins().of_record(rec).to_vec();
        self.check_screened(stage, rec, &repeats)?;
        let key = format!("z:{}:{rec}", stage.as_str());
        let Some(verdict) = verdict else {
            edits.insert(key, None);
            self.settled.remove(&(rec.to_owned(), stage));
            // A settlement left on a repeat counted for this record, so
            // taking it back here takes that one back too.
            for r in repeats {
                edits.insert(format!("z:{}:{r}", stage.as_str()), None);
                self.settled.remove(&(r, stage));
            }
            return Ok(());
        };
        let vote = Vote {
            verdict: *verdict,
            reason: reason.to_owned(),
        };
        self.check_verdict(stage, &vote)?;
        // An open screening shows every stage that `check_screened` let
        // through, so only a blind one asks whether the round shows.
        let open = !self.blind
            || match stage {
                Stage::Ta => self.ta_open(),
                Stage::Ft => self.with_round(stage, |r| r.revealed).unwrap_or(false),
            };
        if !open {
            return Err(bad("the stage is not finished by every reviewer"));
        }
        let votes = self.votes(stage, rec, &repeats);
        let all: Vec<&Vote> = votes.iter().map(|v| v.1).collect();
        if outcome_of(&all).0 != Outcome::Conflict {
            return Err(bad("the reviewers do not disagree"));
        }
        let on = fingerprint(&votes);
        edits.insert(key, Some(vote.json(who, &on)?));
        let settlement = Settlement {
            vote,
            by: who.to_owned(),
            on,
        };
        self.settled.insert((rec.to_owned(), stage), settlement);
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

    /// Removes search `id` for good. A record no other search found leaves
    /// the screening but stays stored, with its decisions (one record per
    /// article, so the count stays bounded): a search imported on another
    /// device before this removal reached it still finds it, decisions and
    /// all. A later import that takes it up again, once no search kept it,
    /// screens it afresh (see [`ScreeningOp::Found`]).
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
        }
        self.twins = None;
        self.lives = None;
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

/// `s` held to [`MAX_LABEL`] characters, on one line, with no spaces at
/// either end: [`wrap`] reads leading spaces as the line's indent, so a
/// name typed with spaces in front must not push its text out of the box.
fn label(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_LABEL)
        .collect()
}

/// One box of the diagram: where it is and its lines of text, already cut
/// to its width.
struct Panel {
    x: u32,
    y: u32,
    w: u32,
    lines: Vec<String>,
}

/// Height of one line of the diagram's text, the box's padding, and the
/// room left beside the text inside a box.
const LINE: u32 = 18;
const PAD: u32 = 12;
const SIDE: u32 = 10;

/// About how wide `c` is in the diagram's 13 px sans-serif, in tenths of
/// a pixel: wide letters count wide and every character not Latin a full
/// square, so a line measured short of the box still fits.
fn char_width(c: char) -> u32 {
    match c {
        'W' | 'M' | 'm' | 'w' | '@' | '%' => 125,
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | ' ' | '\u{a0}' => 45,
        c if c.is_ascii_uppercase() || c.is_ascii_digit() => 95,
        c if c.is_ascii() => 80,
        _ => 130,
    }
}

/// How wide `s` is, in tenths of a pixel.
fn text_width(s: &str) -> u32 {
    s.chars().map(char_width).sum()
}

/// `line` cut into lines no wider than `room` pixels: at spaces where it
/// can (a no-break space holds a count to its words), inside a word only
/// when the word alone is wider. Every line after the first keeps the
/// first one's indent.
fn wrap(line: &str, room: u32) -> Vec<String> {
    let body = line.trim_start_matches(' ');
    let indent = &line[..line.len() - body.len()];
    let room = room * 10;
    let mut out = Vec::new();
    let mut current = indent.to_owned();
    let mut started = false;
    for word in body.split(' ').filter(|w| !w.is_empty()) {
        let joined = if started {
            format!("{current} {word}")
        } else {
            format!("{current}{word}")
        };
        if text_width(&joined) <= room {
            current = joined;
            started = true;
            continue;
        }
        if started {
            out.push(std::mem::replace(&mut current, indent.to_owned()));
        }
        // A word wider than the whole box is cut where it reaches the edge.
        for c in word.chars() {
            if text_width(&current) + char_width(c) > room && current.len() > indent.len() {
                out.push(std::mem::replace(&mut current, indent.to_owned()));
            }
            current.push(c);
        }
        started = true;
    }
    out.push(current);
    out
}

/// A box at `x`, `w` pixels wide, with `lines` cut to fit inside it.
fn panel(x: u32, w: u32, lines: &[String]) -> Panel {
    let room = w.saturating_sub(SIDE * 2);
    Panel {
        x,
        y: 0,
        w,
        lines: lines.iter().flat_map(|l| wrap(l, room)).collect(),
    }
}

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
            let _ = write!(
                out,
                r#"<text x="{}" y="{ty}">{}</text>"#,
                x + SIDE,
                xml(line)
            );
        }
    }
}

/// `words (n = count)`, the count held together by no-break spaces so a
/// wrapped line never splits it.
fn counted(words: &str, count: u32) -> String {
    format!("{} (n\u{a0}=\u{a0}{count})", label(words))
}

/// The PRISMA 2020 flow diagram of `p` as an SVG image, in the words of
/// `l`: identification, screening and inclusion, each box with its count,
/// and the full-text exclusions by reason. Every text is escaped, so a
/// search's name cannot become markup.
pub fn prisma_svg(p: &Prisma, l: &PrismaLabels) -> String {
    let (left, right, lw, rw) = (20, 440, 380, 300);
    let pending = |n: u32| (n > 0).then(|| counted(&l.pending, n));
    let main = |lines: &[String]| panel(left, lw, lines);
    let side = |lines: &[String]| Some(panel(right, rw, lines));
    let mut identified = vec![label(&l.identified), counted(&l.databases, p.identified)];
    identified.extend(
        p.sources
            .iter()
            .map(|s| format!("  {}", counted(&s.name, s.found))),
    );
    let removed = [label(&l.removed), counted(&l.duplicates, p.duplicates)];
    let mut excluded = vec![counted(&l.excluded, p.ta_excluded)];
    excluded.extend(pending(p.ta_pending));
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
    let boxes: Vec<(String, Panel, Option<Panel>)> = vec![
        (label(&l.identification), main(&identified), side(&removed)),
        (
            label(&l.screening),
            main(&[counted(&l.screened, p.screened)]),
            side(&excluded),
        ),
        (
            String::new(),
            main(&[counted(&l.sought, p.sought)]),
            side(&[counted(&l.not_retrieved, p.not_retrieved)]),
        ),
        (
            String::new(),
            main(&[counted(&l.assessed, p.assessed)]),
            side(&reports),
        ),
        (
            label(&l.included_phase),
            main(&[counted(&l.included, p.included)]),
            None,
        ),
    ];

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
/// so two devices that import an article the vault already had make the
/// same record, which then counts once. (A new article brought in by two
/// devices at once gets two notes and two records; the later record
/// counts as a duplicate of the earlier, see [`Model::works`].) A note id
/// that is not a UUID gets a fresh random id.
fn record_id(note: &str) -> String {
    let hex: String = note
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|c| c.to_ascii_lowercase())
        .take(MAX_ID)
        .collect();
    if hex.len() == MAX_ID { hex } else { fresh_id() }
}

/// Where one work of an imported file goes.
enum Landing {
    /// A live record of the screening: the search found it again.
    Record(String),
    /// An article note the library has, with what the record keeps of it.
    Note(String, Cite),
    /// A new article: its note is made by the import.
    New(Cite),
}

/// How many records `landings` add to `model`, as `(shown, kept)`: those
/// shown count toward [`MAX_SCREENING_RECORDS`], those stored anew toward
/// [`MAX_KEPT_RECORDS`]. A work already in the screening adds to neither,
/// so a file whose works are all in it still comes in when it is full; an
/// article whose stored record a search takes up again is shown again but
/// stored already.
fn adds(model: &Model, landings: &[Landing]) -> (usize, usize) {
    landings.iter().fold((0, 0), |(shown, kept), l| match l {
        Landing::Record(_) => (shown, kept),
        Landing::Note(note, _) => {
            let rec = record_id(note);
            let stored = model.records.contains_key(&rec);
            let live = model.live(&rec);
            (shown + usize::from(!live), kept + usize::from(!stored))
        }
        Landing::New(_) => (shown + 1, kept + 1),
    })
}

/// A random id for a search.
fn fresh_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..MAX_ID].to_owned()
}

impl Workspace {
    /// This vault's reviewer id: 24 hex digits of a hash of the vault's
    /// id. Every device of one vault has it, it stays the same when the
    /// vault changes its keys (the id does not change, unlike the public
    /// identity), and two people have different ones. The hash keeps the
    /// vault's id itself out of the screening others read.
    pub(crate) fn reviewer(&self) -> String {
        self.pseudonym(b"qn/screening/reviewer")
    }

    /// A screening note as the editor shows it: the searches, the reasons,
    /// each record with where it stands, and the diagram's counts.
    pub fn screening_read(&mut self, id: &str) -> Result<ScreeningView> {
        self.screening_read_held(id, false)
    }

    /// [`Workspace::screening_read`], with the article of each record whose
    /// note is guarded named by the note's title alone when `hold` (the
    /// drawer is closed, phase 20, 8b2b): the record, its searches and the
    /// decisions stay, as they belong to the screening, but the library's
    /// record of the article does not show.
    pub fn screening_read_held(&mut self, id: &str, hold: bool) -> Result<ScreeningView> {
        let model = self.read_keyed::<Model>(id)?;
        let me = self.reviewer();
        Ok(model.view(&me, |note| self.matrix_article(note, hold)))
    }

    /// The abstracts of the articles behind `records` (record ids of
    /// screening `id`, at most [`MAX_ABSTRACTS`]), each saying whether its
    /// article is guarded, for the access diary. Asked for
    /// the records on screen only: a long search brings thousands. A record
    /// the screening does not hold, or whose article has no abstract or is
    /// not on this device, is left out; with `hold` (the drawer is closed)
    /// so is a guarded article's, like the rest of its record.
    pub fn screening_abstracts(
        &mut self,
        id: &str,
        records: &[String],
        hold: bool,
    ) -> Result<Vec<ScreeningAbstract>> {
        if records.len() > MAX_ABSTRACTS {
            return Err(bad("too many abstracts at once"));
        }
        let model = self.read_keyed::<Model>(id)?;
        let mut out = Vec::new();
        for rec in records {
            let Some(r) = model.records.get(rec) else {
                continue;
            };
            let Ok(row) = self.store.note(&r.note) else {
                continue;
            };
            if hold && row.guarded {
                continue;
            }
            let text = self.reference(&r.note)?.map(|r| r.abstract_);
            if let Some(text) = text.filter(|t| !t.trim().is_empty()) {
                out.push(ScreeningAbstract {
                    record: rec.clone(),
                    note: r.note.clone(),
                    guarded: row.guarded,
                    text,
                });
            }
        }
        Ok(out)
    }

    /// Checks `ops` in order against the screening and saves them all as
    /// one change, or none of them. Every decision is this vault's own.
    /// An error means nothing was stored: once the change is stored, a
    /// title or search text that could not be remade stays owed (the
    /// next save, or the vault's next open, remakes it), so a decision
    /// that was kept is never shown as refused.
    pub fn screening_apply(&mut self, id: &str, ops: &[ScreeningOp]) -> Result<NoteSummary> {
        let me = self.reviewer();
        let ops: Vec<ScreeningOp> = ops
            .iter()
            .cloned()
            .map(|mut op| {
                // Decisions, names, finished stages and settlements are
                // always this vault's own.
                match &mut op {
                    ScreeningOp::Decide { reviewer, .. }
                    | ScreeningOp::SetName { reviewer, .. }
                    | ScreeningOp::Finish { reviewer, .. }
                    | ScreeningOp::Resolve { reviewer, .. } => reviewer.clone_from(&me),
                    _ => {}
                }
                op
            })
            .collect();
        // Read before the write: a failure here stores nothing, and the
        // summary stands in if the note cannot be read again after it.
        let before: NoteSummary = self.store.note(id)?.into();
        // The summary remade with the write is the new one: reading the
        // note again is needed only when it could not be remade.
        match self.apply_keyed_kept::<Model>(id, &ops)? {
            Some(made) => Ok(made),
            None => Ok(self.summary_after_kept(id, before)),
        }
    }

    /// Brings a search's file (RIS, BibTeX or CSL-JSON) into screening
    /// `id` as search `name` run on `date` (`YYYY-MM-DD`, or empty).
    /// Repeats within the file are left out; a work already in the
    /// screening counts as a duplicate; an article the library already has
    /// is used as it is, and a new one gets a note in the screening's
    /// folder. The search, its records and the new notes come all or none:
    /// if the screening refuses the change, the new notes go to the trash,
    /// and any that could not are named in the error.
    pub fn screening_import(
        &mut self,
        id: &str,
        name: &str,
        date: &str,
        text: &str,
    ) -> Result<ScreeningImport> {
        self.ensure_kind(id, NoteKind::Screening)?;
        // Before any article note is made: a screening shared read-only
        // would refuse the change only after the notes were written.
        self.ensure_writable(id)?;
        Model::check_source(name, date)?;
        let (format, parsed) = crate::library::read_reference_file(text)?;
        let model = self.read_keyed::<Model>(id)?;
        if model.sources.len() >= MAX_SCREENING_SOURCES {
            return Err(bad("too many searches"));
        }
        let found = u32::try_from(parsed.len()).unwrap_or(u32::MAX);
        // Repeats within the file, matched the way the screening and the
        // library are below; of each work, the first copy with a DOI is
        // kept, else the first.
        let copies: Vec<(WorkKey, usize)> = parsed.iter().map(WorkKey::of).zip(0..).collect();
        let (_, of) = Works::group(&copies);
        let mut kept: HashMap<usize, usize> = HashMap::new();
        for (i, &w) in of.iter().enumerate() {
            let pick = kept.entry(w).or_insert(i);
            if copies[*pick].0.doi.is_none() && copies[i].0.doi.is_some() {
                *pick = i;
            }
        }
        let keep: HashSet<usize> = kept.into_values().collect();
        let unique: Vec<qn_cite::Reference> = parsed
            .into_iter()
            .enumerate()
            .filter(|(i, _)| keep.contains(i))
            .map(|(_, r)| r)
            .collect();
        // Where each work goes: a record the screening has (by its work,
        // even when one database gave the DOI and another did not, or by
        // its note), an article of the library, or a new article. A
        // record's DOI is its article's as the library has it now (filled
        // in since, perhaps), else the one its citation kept.
        let library = self.references(None)?;
        let note_doi: HashMap<&str, String> = library
            .iter()
            .filter_map(|(note, r)| Some((note.as_str(), doi_ident(&r.doi)?)))
            .collect();
        let note_raw_doi: HashMap<&str, &str> = library
            .iter()
            .filter(|(note, _)| note_doi.contains_key(note.as_str()))
            .map(|(note, r)| (note.as_str(), r.doi.as_str()))
            .collect();
        let (mut screened, _) = model.works_by(|r| {
            let mut key = r.cite.as_ref()?.work();
            if let Some(doi) = note_doi.get(r.note.as_str()) {
                key.doi = Some(doi.clone());
            }
            Some(key)
        });
        let by_note: HashMap<&str, &String> = model
            .records
            .iter()
            .filter(|(r, _)| model.live(r))
            .map(|(r, rec)| (rec.note.as_str(), r))
            .collect();
        // The articles the screening's works already stand for are left
        // out of the library's: one article must not be taken twice, once
        // as a record and once as a note, by two different DOIs.
        let in_screened: HashSet<&str> = model
            .records
            .iter()
            .filter(|(rec, r)| model.live(rec) && !r.dup && r.cite.is_some())
            .map(|(_, r)| r.note.as_str())
            .collect();
        let known_copies: Vec<(WorkKey, usize)> = library
            .iter()
            .enumerate()
            .filter(|(_, (note, _))| !in_screened.contains(note.as_str()))
            .map(|(i, (_, r))| (WorkKey::of(r), i))
            .collect();
        let (mut known, _) = Works::group(&known_copies);
        // The DOIs records without one learn: from their article note
        // (see above), or from the copy that found them here.
        let mut learns: BTreeMap<String, String> = model
            .records
            .iter()
            .filter(|(rec, r)| {
                model.live(rec) && r.cite.as_ref().is_some_and(|c| c.work().doi.is_none())
            })
            .filter_map(|(rec, r)| {
                let doi = note_raw_doi.get(r.note.as_str())?;
                Some((rec.clone(), (*doi).to_owned()))
            })
            .collect();
        let mut fresh = Vec::new();
        let mut landings = Vec::with_capacity(unique.len());
        for r in unique {
            let key = WorkKey::of(&r);
            let landing = if let Some((rec, learnt)) = screened.place(&key) {
                if learnt {
                    learns.insert(rec.clone(), r.doi);
                }
                Landing::Record(rec)
            } else if let Some((i, learnt)) = known.place(&key) {
                let (note, kept) = &library[i];
                match by_note.get(note.as_str()) {
                    Some(rec) => {
                        if learnt {
                            learns.insert((*rec).clone(), r.doi);
                        }
                        Landing::Record((*rec).clone())
                    }
                    None => {
                        let mut cite = Cite::of(kept);
                        if learnt {
                            // The article has no DOI; the record keeps the
                            // one this copy gave, as the work's.
                            cite.doi = clip(&r.doi, MAX_CITE_FIELD);
                            cite.doi_key = key.doi.clone().unwrap_or_default();
                        }
                        Landing::Note(note.clone(), cite)
                    }
                }
            } else {
                let cite = Cite::of(&r);
                fresh.push(r);
                Landing::New(cite)
            };
            landings.push(landing);
        }
        let (shown, kept) = adds(&model, &landings);
        if model.live_records() + shown > MAX_SCREENING_RECORDS {
            return Err(bad("too many records"));
        }
        if model.records.len() + kept > MAX_KEPT_RECORDS {
            return Err(bad("too many records kept"));
        }

        let folder = self.store.note(id)?.folder_id;
        let existing: Vec<qn_cite::Reference> = library.into_iter().map(|(_, r)| r).collect();
        let wanted = fresh.len();
        let (added, _) = self.add_new_references(folder.as_deref(), &existing, fresh)?;
        if added.len() != wanted {
            let left = self.trash_all(&added);
            let e = bad("the library refused some of the new articles");
            return Err(crate::library::left_notes(e, left));
        }
        let mut added_ids = added.iter().map(|n| n.id.clone());

        let source = fresh_id();
        let mut ops = vec![ScreeningOp::AddSource {
            id: source.clone(),
            name: name.to_owned(),
            date: date.to_owned(),
            format: format.name().to_owned(),
            found,
        }];
        // Only a record kept without its DOI learns one; it may have
        // learnt it from another device since the screening was read here.
        ops.extend(learns.into_iter().filter_map(|(record, doi)| {
            let lacks = model
                .records
                .get(&record)?
                .cite
                .as_ref()?
                .work()
                .doi
                .is_none();
            lacks.then_some(ScreeningOp::LearnDoi { record, doi })
        }));
        let mut seen = HashSet::new();
        let mut new_records = 0u32;
        for landing in landings {
            let (note, cite) = match landing {
                Landing::Record(rec) => {
                    if seen.insert(rec.clone()) {
                        ops.push(ScreeningOp::Found {
                            source: source.clone(),
                            record: rec,
                        });
                    }
                    continue;
                }
                Landing::Note(note, cite) => (note, cite),
                Landing::New(cite) => match added_ids.next() {
                    Some(note) => (note, cite),
                    None => continue,
                },
            };
            let rec = record_id(&note);
            if !seen.insert(rec.clone()) {
                continue;
            }
            // A stored record of this article no search keeps (its search
            // was removed) is taken up again, screened afresh.
            let op = if model.records.contains_key(&rec) {
                ScreeningOp::Found {
                    source: source.clone(),
                    record: rec,
                }
            } else {
                ScreeningOp::AddRecord {
                    id: rec,
                    note,
                    source: source.clone(),
                    cite,
                }
            };
            ops.push(op);
            new_records += 1;
        }
        // Kept: once the records are stored they point at the new notes,
        // so only a write that stored nothing may trash them.
        if let Err(e) = self.apply_keyed_kept::<Model>(id, &ops) {
            let left = self.trash_all(&added);
            return Err(crate::library::left_notes(e, left));
        }
        Ok(ScreeningImport {
            format: format.name(),
            found,
            added: new_records,
            duplicates: found - new_records,
            new_articles: u32::try_from(added.len()).unwrap_or(u32::MAX),
        })
    }

    /// Sends the notes an import made to the trash after the import failed,
    /// and names those that could not go (each is still a whole article).
    fn trash_all(&mut self, notes: &[NoteSummary]) -> Vec<LeftNote> {
        notes
            .iter()
            .filter(|n| !self.trashed_everywhere(&n.id))
            .map(LeftNote::from)
            .collect()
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

    /// The screening as CSV text, with the headings in `labels`, and its
    /// title for naming the file. Each record whose article
    /// is guarded names it by its note's title alone unless `guarded`, the
    /// person's yes (phase 20, 8b2b); how many were named so comes back.
    pub fn screening_csv(
        &mut self,
        id: &str,
        labels: &ScreeningLabels,
        guarded: bool,
    ) -> Result<ScreeningExport> {
        let view = self.screening_read_held(id, !guarded)?;
        let text = csv(&grid(&view, labels));
        let left_out = view.records.iter().filter(|r| r.article.held).count();
        Ok(ScreeningExport {
            title: view.title,
            text,
            left_out,
        })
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
            cite: Cite {
                title: format!("Article {note}"),
                work: format!("title:{note}::"),
                ..Cite::default()
            },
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

    /// `ops` with ana and rui disagreeing on record `a` at the first
    /// stage and both letting `b` through.
    fn split_on_a(mut ops: Vec<ScreeningOp>) -> Vec<ScreeningOp> {
        ops.push(decide("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        ops.push(decide("rui", Stage::Ta, "a", Some(Verdict::Exclude), "pop"));
        ops.push(decide("ana", Stage::Ta, "b", Some(Verdict::Include), ""));
        ops.push(decide("rui", Stage::Ta, "b", Some(Verdict::Include), ""));
        ops
    }

    #[test]
    fn two_reviewers_who_disagree_hold_the_record_back() {
        let mut ops = split_on_a(base());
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

    /// Reviewer `who` finished `stage`, or takes it back.
    fn finish(who: &str, stage: Stage, done: bool) -> ScreeningOp {
        ScreeningOp::Finish {
            stage,
            done,
            reviewer: who.into(),
        }
    }

    /// `who` settles the disagreement on `record` at `stage`.
    fn resolve(
        who: &str,
        stage: Stage,
        record: &str,
        v: Option<Verdict>,
        why: &str,
    ) -> ScreeningOp {
        ScreeningOp::Resolve {
            stage,
            record: record.into(),
            verdict: v,
            reason: why.into(),
            reviewer: who.into(),
        }
    }

    /// The example screening made blind, with ana and rui disagreeing on
    /// record `a` and both letting `b` through.
    fn blind_pair() -> Vec<ScreeningOp> {
        let mut ops = base();
        ops.push(ScreeningOp::SetBlind { blind: true });
        split_on_a(ops)
    }

    #[test]
    fn a_blind_stage_shows_the_disagreements_only_once_both_finished() {
        let mut ops = blind_pair();
        // Before anyone finished, each sees only their own decision: the
        // outcomes, the disagreement and the counts wait.
        let v = view(&ops, "ana");
        assert!(v.blind && !v.ta.revealed);
        let a = &v.records[0].ta;
        assert!(a.hidden && a.votes.is_empty());
        assert_eq!(a.outcome, Outcome::Pending);
        // Not even how many others decided shows: only ana's own decision.
        assert_eq!(a.voters, 1);
        assert_eq!(view(&ops, "eva").records[0].ta.voters, 0);
        assert_eq!(a.mine.as_ref().map(|m| m.verdict), Some(Verdict::Include));
        assert_eq!((v.prisma.ta_pending, v.prisma.sought), (2, 0));
        assert!(v.agreement.is_empty());
        // No full text before the first stage shows.
        let mut early = ops.clone();
        early.push(decide("ana", Stage::Ft, "b", Some(Verdict::Include), ""));
        assert!(built::<Model>(&early).is_err());
        // One reviewer finished is not enough.
        ops.push(finish("ana", Stage::Ta, true));
        assert!(!view(&ops, "rui").ta.revealed);
        ops.push(finish("rui", Stage::Ta, true));
        let v = view(&ops, "rui");
        assert!(v.ta.revealed);
        let a = &v.records[0].ta;
        assert_eq!(a.outcome, Outcome::Conflict);
        assert!(!a.hidden && !a.resolved);
        let who: Vec<(&str, Verdict)> = a
            .votes
            .iter()
            .map(|x| (x.reviewer.as_str(), x.verdict))
            .collect();
        assert_eq!(who, [("ana", Verdict::Include), ("rui", Verdict::Exclude)]);
        assert_eq!(v.records[1].ta.outcome, Outcome::Include);
        assert!(
            v.records[1].ta.votes.is_empty(),
            "an agreement needs no side by side"
        );
        // Agreeing on one record of two, with ana including both: kappa 0.
        assert_eq!(v.agreement.len(), 1);
        let k = &v.agreement[0];
        assert_eq!(
            (k.a.as_str(), k.b.as_str(), k.records, k.agreed),
            ("ana", "rui", 2, 1)
        );
        assert!(k.kappa.is_some_and(|x| x.abs() < 1e-9));
        let names: Vec<(&str, u32, bool)> = v
            .reviewers
            .iter()
            .map(|r| (r.id.as_str(), r.ta.decided, r.ta.finished))
            .collect();
        assert_eq!(names, [("ana", 2, true), ("rui", 2, true)]);
        // The full text now opens for the record both let through.
        assert_eq!(v.ft.records, 1);
        ops.push(decide("ana", Stage::Ft, "b", Some(Verdict::Include), ""));
        assert!(built::<Model>(&ops).is_ok());
    }

    #[test]
    fn finishing_asks_every_record_decided() {
        let mut ops = base();
        ops.push(ScreeningOp::SetBlind { blind: true });
        ops.push(decide("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        ops.push(finish("ana", Stage::Ta, true));
        assert!(built::<Model>(&ops).is_err(), "record b is still to decide");
        ops.pop();
        ops.push(decide("ana", Stage::Ta, "b", Some(Verdict::Maybe), ""));
        ops.push(finish("ana", Stage::Ta, true));
        // Alone, a blind screening never shows: it waits for the second.
        let v = view(&ops, "ana");
        assert!(!v.ta.revealed && v.records[0].ta.hidden);
        // The full text cannot be finished before the first stage shows.
        ops.push(finish("ana", Stage::Ft, true));
        assert!(built::<Model>(&ops).is_err());
        ops.pop();
        // Taking the finish back is always allowed; opening the screening
        // shows everything.
        ops.push(finish("ana", Stage::Ta, false));
        ops.push(ScreeningOp::SetBlind { blind: false });
        let v = view(&ops, "ana");
        assert!(v.ta.revealed && !v.blind);
        assert_eq!(v.records[0].ta.outcome, Outcome::Include);
        assert!(!v.reviewers[0].ta.finished);
    }

    #[test]
    fn a_new_search_hides_a_blind_stage_until_its_records_are_decided() {
        let mut ops = blind_pair();
        ops.push(finish("ana", Stage::Ta, true));
        ops.push(finish("rui", Stage::Ta, true));
        ops.push(source("t", 1));
        ops.push(rec("c", "note-c", "t"));
        let v = view(&ops, "ana");
        assert!(!v.ta.revealed && v.records[0].ta.hidden);
        assert_eq!(v.ta.records, 3);
        for who in ["ana", "rui"] {
            ops.push(decide(who, Stage::Ta, "c", Some(Verdict::Exclude), ""));
        }
        assert!(
            view(&ops, "ana").ta.revealed,
            "both still finished, now with c"
        );
    }

    #[test]
    fn a_disagreement_the_stage_shows_can_be_settled_and_unsettled() {
        let mut ops = blind_pair();
        // Not while the stage is hidden.
        let mut early = ops.clone();
        early.push(resolve("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        assert!(built::<Model>(&early).is_err());
        ops.push(finish("ana", Stage::Ta, true));
        ops.push(finish("rui", Stage::Ta, true));
        // Not where the reviewers agree, nor against the stage's rules.
        for bad_op in [
            resolve("ana", Stage::Ta, "b", Some(Verdict::Exclude), ""),
            resolve("ana", Stage::Ta, "a", Some(Verdict::Missing), ""),
            resolve("ana", Stage::Ta, "a", Some(Verdict::Include), "pop"),
            resolve("ana", Stage::Ta, "a", Some(Verdict::Exclude), "nope"),
        ] {
            let mut tried = ops.clone();
            tried.push(bad_op);
            assert!(built::<Model>(&tried).is_err());
        }
        ops.push(resolve("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        let (_, edits) = built::<Model>(&ops).unwrap();
        assert_eq!(
            edits.get("z:ta:a").cloned().flatten().as_deref(),
            Some(r#"{"v":"include","why":"","by":"ana","on":"ana=include/;rui=exclude/pop"}"#)
        );
        let v = view(&ops, "rui");
        let a = &v.records[0].ta;
        assert_eq!(
            (a.outcome, a.resolved, a.votes.len()),
            (Outcome::Include, true, 2)
        );
        assert_eq!(
            v.ft.records, 2,
            "the settled record goes on to its full text"
        );
        let p = &v.prisma;
        assert_eq!((p.screened, p.ta_pending, p.sought), (2, 0, 2));
        // The settlement taken back, the disagreement is open again.
        ops.push(resolve("rui", Stage::Ta, "a", None, ""));
        let v = view(&ops, "rui");
        assert_eq!(v.records[0].ta.outcome, Outcome::Conflict);
        assert!(!v.records[0].ta.resolved);
    }

    #[test]
    fn kappa_takes_off_what_chance_alone_gives() {
        use Verdict::{Exclude as E, Include as I, Maybe as M};
        // 50 records: both include 20, both exclude 15, they split on 15.
        let mut pairs = vec![(I, I); 20];
        pairs.extend(vec![(I, E); 5]);
        pairs.extend(vec![(E, I); 10]);
        pairs.extend(vec![(E, E); 15]);
        let k = kappa(&pairs).unwrap();
        assert!((k - 0.4).abs() < 1e-9, "{k}");
        assert!(kappa(&[(I, I), (E, E), (M, M)]).is_some_and(|k| (k - 1.0).abs() < 1e-9));
        // Opposite on every record of two classes: as far below chance as
        // can be.
        assert!(kappa(&[(I, E), (E, I)]).is_some_and(|k| (k + 1.0).abs() < 1e-9));
        assert!(kappa(&[]).is_none());
        assert!(
            kappa(&[(I, I), (I, I)]).is_none(),
            "one class: chance agrees on all"
        );
    }

    #[test]
    fn a_reviewer_name_stays_on_one_line_and_can_be_taken_off() {
        let name = |n: &str| ScreeningOp::SetName {
            name: n.into(),
            reviewer: "ana".into(),
        };
        let mut ops = base();
        ops.push(name("Ana Lima"));
        let v = view(&ops, "ana");
        assert_eq!(v.reviewers.len(), 1);
        assert_eq!(v.reviewers[0].name, "Ana Lima");
        for bad_name in ["a\nb".to_owned(), "x".repeat(MAX_REVIEWER_NAME + 1)] {
            let mut tried = ops.clone();
            tried.push(name(&bad_name));
            assert!(built::<Model>(&tried).is_err(), "{bad_name:?}");
        }
        ops.push(name("  "));
        assert_eq!(view(&ops, "ana").reviewers[0].name, "");
    }

    #[test]
    fn damaged_blind_entries_are_left_out() {
        let pairs = [
            ("blind", "\"yes\""),
            ("f:ana:ta", "1"),
            ("f:ana:zz", "true"),
            ("z:ta:b", r#"{"v":"include"}"#),
            ("z:zz:b", r#"{"v":"include","by":"ana"}"#),
            ("z:ta:a", r#"{"v":"missing","by":"ana"}"#),
            ("v:ana:name", "3"),
        ];
        let m = Model::read(&elements(&pairs));
        assert!(!m.blind && m.finished.is_empty() && m.settled.is_empty() && m.names.is_empty());
        // "Missing" is a settlement the full text can take.
        let m = Model::read(&elements(&[("z:ft:a", r#"{"v":"missing","by":"ana"}"#)]));
        assert!(m.settled.contains_key(&("a".to_owned(), Stage::Ft)));
        // An exclusion whose reason was later removed from the list still
        // reads, so it counts under "no reason" rather than vanishing.
        let m = Model::read(&elements(&[(
            "z:ft:a",
            r#"{"v":"exclude","why":"gone","by":"ana"}"#,
        )]));
        let s = &m.settled[&("a".to_owned(), Stage::Ft)];
        assert_eq!(
            (s.vote.verdict, s.vote.reason.as_str()),
            (Verdict::Exclude, "gone")
        );
    }

    #[test]
    fn a_settlement_holds_only_for_the_decisions_it_settled() {
        // An open screening settles without asking whether a round shows.
        let mut ops = split_on_a(base());
        ops.push(resolve("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        assert!(view(&ops, "ana").records[0].ta.resolved);
        // Rui changes his mind: a new disagreement, which waits for the
        // team again instead of taking the old settlement.
        ops.push(decide("rui", Stage::Ta, "a", Some(Verdict::Maybe), ""));
        let v = view(&ops, "ana");
        let a = &v.records[0].ta;
        assert_eq!((a.outcome, a.resolved), (Outcome::Conflict, false));
        assert_eq!(v.ft.records, 1, "only b goes on to its full text");
        // Back to the very decisions it settled, the settlement holds again.
        ops.push(decide("rui", Stage::Ta, "a", Some(Verdict::Exclude), "pop"));
        let a = &view(&ops, "ana").records[0].ta;
        assert_eq!((a.outcome, a.resolved), (Outcome::Include, true));
    }

    #[test]
    fn a_blind_stage_with_no_record_shows_once_everyone_finished_it() {
        let mut ops = base();
        ops.push(ScreeningOp::SetBlind { blind: true });
        for who in ["ana", "rui"] {
            for r in ["a", "b"] {
                ops.push(decide(who, Stage::Ta, r, Some(Verdict::Exclude), ""));
            }
            ops.push(finish(who, Stage::Ta, true));
        }
        let v = view(&ops, "ana");
        assert!(v.ta.revealed);
        assert_eq!((v.ft.records, v.ft.revealed), (0, false));
        // Nobody has a record to decide, so "finished" is all it takes.
        ops.push(finish("ana", Stage::Ft, true));
        assert!(!view(&ops, "ana").ft.revealed, "rui has not finished");
        ops.push(finish("rui", Stage::Ft, true));
        assert!(view(&ops, "ana").ft.revealed);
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
        // Characters XML cannot hold never reach the drawing.
        assert_eq!(xml("A\u{FFFE}B\u{FFFF}C"), "ABC");
        let p = Prisma {
            sources: vec![PrismaSource {
                name: "Base\u{FFFE}".into(),
                found: 1,
            }],
            identified: 1,
            ..Prisma::default()
        };
        let labels: PrismaLabels = serde_json::from_value(serde_json::json!({
            "identification": "I", "screening": "S", "includedPhase": "In",
            "identified": "Id", "databases": "D", "removed": "R", "duplicates": "Du",
            "screened": "Sc", "excluded": "E", "sought": "So", "notRetrieved": "N",
            "assessed": "A", "reportsExcluded": "RE", "noReason": "NR",
            "included": "Inc", "pending": "P"
        }))
        .unwrap();
        assert!(!prisma_svg(&p, &labels).contains('\u{FFFE}'));
    }

    #[test]
    fn a_long_name_wraps_inside_its_box_and_keeps_its_count_whole() {
        let room = 380 - SIDE * 2;
        let long = counted(&"W".repeat(120), 12);
        let lines = wrap(&format!("  {long}"), room);
        assert!(lines.len() > 1, "{lines:?}");
        for l in &lines {
            assert!(text_width(l) <= room * 10, "{l} is too wide");
            assert!(l.starts_with("  "), "the indent stays: {l}");
        }
        assert!(lines.last().unwrap().ends_with("(n\u{a0}=\u{a0}12)"));
        let words = counted(
            "Registros excluídos com motivo longo demais para uma linha",
            3,
        );
        let lines = wrap(&words, 200);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| text_width(l) <= 2000));
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.contains("(n\u{a0}=\u{a0}3)"))
                .count(),
            1,
            "the count is never split: {lines:?}"
        );
        // A short line stays as it is.
        assert_eq!(wrap("  PubMed (n = 5)", room), ["  PubMed (n = 5)"]);
        // Spaces typed before a source's name are not taken as indent.
        let spaced = format!("  {}", counted(&format!("{}X", " ".repeat(100)), 2));
        assert_eq!(wrap(&spaced, room), ["  X (n\u{a0}=\u{a0}2)"]);
        // The box grows with its lines.
        let short = panel(0, 380, &["PubMed".to_owned()]);
        let tall = panel(0, 380, &[long]);
        assert!(tall.h() > short.h());
    }

    #[test]
    fn a_record_names_its_article_when_the_note_is_not_here() {
        let ops = base();
        let (_, edits) = built::<Model>(&ops).unwrap();
        let model = Model::read(&stored(&edits));
        // Neither note is on this device (a screening shared without them).
        let v = model.view("ana", |_| MatrixArticle {
            missing: true,
            ..MatrixArticle::default()
        });
        assert_eq!(v.records[0].article.title, "Article note-a");
        assert!(
            v.records[0].article.missing,
            "it still says the note is missing"
        );
        // Where the note is here, the note names it.
        let v = model.view("ana", |n| MatrixArticle {
            title: format!("Note {n}"),
            ..MatrixArticle::default()
        });
        assert_eq!(v.records[1].article.title, "Note note-b");
        // A cite synced from elsewhere is cut to its lengths.
        let long = format!(r#"{{"title":"{}","doi":"x"}}"#, "t".repeat(900));
        let pairs = [
            ("s:s1:name", r#""PubMed""#.to_owned()),
            ("s:s1:found", "1".to_owned()),
            ("r:a:note", r#""note-a""#.to_owned()),
            ("r:a:cite", long),
            ("h:s1:a", "true".to_owned()),
        ];
        let pairs: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let v = Model::read(&elements(&pairs)).view("ana", |_| MatrixArticle {
            missing: true,
            ..MatrixArticle::default()
        });
        assert_eq!(v.records[0].article.title.chars().count(), MAX_CITE_TITLE);
    }

    /// Two devices brought in the same new article at once, each with its
    /// own note: one DOI written two ways, one record a day later.
    fn twins_pairs() -> Vec<(&'static str, &'static str)> {
        vec![
            ("s:s1:name", r#""PubMed""#),
            ("s:s1:found", "1"),
            ("s:s1:at", "0"),
            ("s:s2:name", r#""Scopus""#),
            ("s:s2:found", "1"),
            ("s:s2:at", "1"),
            ("r:x:note", r#""note-x""#),
            ("r:x:at", "2"),
            (
                "r:x:cite",
                r#"{"title":"Sono","doi":"10.1000/AB","work":"title:sono:2024:rocha"}"#,
            ),
            ("h:s1:x", "true"),
            ("r:y:note", r#""note-y""#),
            ("r:y:at", "2"),
            (
                "r:y:cite",
                r#"{"title":"Sono","doi":"https://doi.org/10.1000/ab","work":"title:sono:2024:rocha"}"#,
            ),
            ("h:s2:y", "true"),
            ("d:rui:ta:y", r#"{"v":"include"}"#),
        ]
    }

    #[test]
    fn a_work_two_devices_brought_in_at_once_counts_once() {
        let pairs = twins_pairs();
        let model = Model::read(&elements(&pairs));
        let v = model.view("ana", |_| MatrixArticle::default());
        assert_eq!(v.records.len(), 2);
        assert_eq!(
            (v.records[0].id.as_str(), v.records[0].same_as.as_deref()),
            ("x", None)
        );
        assert!(!v.records[0].duplicate);
        assert_eq!(v.records[1].same_as.as_deref(), Some("x"));
        assert!(v.records[1].duplicate);
        let p = &v.prisma;
        assert_eq!((p.identified, p.duplicates, p.screened), (2, 1, 1));
        // Rui decided on the repeat before the two met: the decision
        // counts for the work, and the repeat shows it too.
        for r in &v.records {
            assert_eq!(
                (r.ta.outcome, r.ta.voters),
                (Outcome::Include, 1),
                "{}",
                r.id
            );
        }
        assert_eq!((p.sought, p.ta_pending), (1, 0));
        // A decision on both records: the one on the record itself wins.
        let mut both = pairs.clone();
        both.push(("d:rui:ta:x", r#"{"v":"exclude"}"#));
        both.push(("d:ana:ta:y", r#"{"v":"include"}"#));
        let mut model = Model::read(&elements(&both));
        let v = model.view("rui", |_| MatrixArticle::default());
        let ta = &v.records[0].ta;
        assert_eq!(
            (ta.voters, ta.mine.as_ref().map(|m| m.verdict)),
            (2, Some(Verdict::Exclude))
        );
        assert_eq!(v.records[1].ta.voters, 2);
        // Undoing on the record undoes the one left on the repeat as well.
        let mut edits = Edits::new();
        model
            .apply(&decide("rui", Stage::Ta, "x", None, ""), &mut edits)
            .unwrap();
        assert!(edits.contains_key("d:rui:ta:y") && edits["d:rui:ta:y"].is_none());
        let v = model.view("rui", |_| MatrixArticle::default());
        assert_eq!(
            (v.records[0].ta.voters, v.records[0].ta.mine.is_none()),
            (1, true)
        );
        // The repeat is not screened; the record it repeats is.
        let mut model = Model::read(&elements(&pairs));
        let mut edits = Edits::new();
        let on = |rec: &str| decide("ana", Stage::Ta, rec, Some(Verdict::Include), "");
        assert!(model.apply(&on("y"), &mut edits).is_err());
        model.apply(&on("x"), &mut edits).unwrap();
        // Two works with different DOIs and the same title stay two.
        let mut other = pairs.clone();
        other[12].1 = r#"{"title":"Sono","doi":"10.1000/zz","work":"title:sono:2024:rocha"}"#;
        let v = Model::read(&elements(&other)).view("ana", |_| MatrixArticle::default());
        assert!(v.records.iter().all(|r| r.same_as.is_none()));
    }

    /// The works of the references in RIS `text`, as an import keys them.
    fn keys(text: &str) -> Vec<WorkKey> {
        let (_, refs) = crate::library::read_reference_file(text).unwrap();
        refs.iter().map(WorkKey::of).collect()
    }

    /// One invented RIS record.
    fn ris(title: &str, year: u32, doi: &str) -> String {
        let doi = if doi.is_empty() {
            String::new()
        } else {
            format!("DO  - {doi}\n")
        };
        format!("TY  - JOUR\nTI  - {title}\nAU  - Rocha, Davi\nPY  - {year}\n{doi}ER  - \n\n")
    }

    #[test]
    fn a_long_doi_or_title_is_known_whole() {
        let long = "a".repeat(250);
        let k = keys(
            &[
                ris("Sono", 2024, &format!("10.1000/{long}x")),
                ris("Sono", 2024, &format!("10.1000/{long}y")),
                ris("Sono", 2024, "https://doi.org/10.1000/AB"),
                ris("Sono", 2024, "10.1000/ab"),
            ]
            .concat(),
        );
        assert_ne!(k[0].doi, k[1].doi, "a long shared start is not one DOI");
        assert!(k[0].doi.as_ref().unwrap().chars().count() <= MAX_CITE_FIELD);
        assert_eq!(k[2].doi, k[3].doi, "two spellings of one DOI");
        let title = "Sono ".repeat(100);
        let k = keys(
            &[
                ris(&title, 2023, ""),
                ris(&title, 2024, ""),
                ris(&title, 2024, ""),
            ]
            .concat(),
        );
        assert_ne!(k[0].title, k[1].title, "the year after a long title counts");
        assert_eq!(k[1].title, k[2].title);
        assert!(k[0].title.as_ref().unwrap().chars().count() <= MAX_CITE_WORK);
        // A record keeps the same identity its import worked out.
        let (_, refs) =
            crate::library::read_reference_file(&ris(&title, 2024, "10.1000/AB")).unwrap();
        let cite = Cite::of(&refs[0]);
        assert_eq!(cite.clipped().work(), WorkKey::of(&refs[0]));
    }

    #[test]
    fn a_copy_without_a_doi_goes_only_where_its_title_leaves_no_doubt() {
        let copies =
            |text: &str| -> Vec<(WorkKey, usize)> { keys(text).into_iter().zip(0..).collect() };
        let (none, a, b) = (
            ris("Sono", 2024, ""),
            ris("Sono", 2024, "10.1000/a"),
            ris("Sono", 2024, "10.1000/b"),
        );
        // One DOI of that title: the copy without one is of it, in any order.
        for text in [
            [none.clone(), a.clone()].concat(),
            [a.clone(), none.clone()].concat(),
        ] {
            let (works, of) = Works::group(&copies(&text));
            assert_eq!((works.works.len(), of[0] == of[1]), (1, true));
        }
        // Two DOIs: the copy without one joins neither, in any order.
        for text in [
            [none.clone(), a.clone(), b.clone()].concat(),
            [a.clone(), b.clone(), none.clone()].concat(),
        ] {
            let (works, _) = Works::group(&copies(&text));
            assert_eq!(works.works.len(), 3, "{text}");
        }
        // A work with no DOI yet takes one DOI's copy, and then no other.
        let (mut works, _) = Works::group(&copies(&none));
        let k = keys(&[a, b].concat());
        assert_eq!(works.place(&k[0]), Some((0, true)), "it learns the DOI");
        assert_eq!(works.place(&k[0]), Some((0, false)));
        assert_eq!(works.place(&k[1]), None);
    }

    /// The four keys of one record that source `s1` found: its note, when
    /// it came in, its citation and the hit that ties it to the source.
    fn record(id: &str, at: &str, cite: &str) -> Vec<(String, String)> {
        vec![
            (format!("r:{id}:note"), format!("\"note-{id}\"")),
            (format!("r:{id}:at"), at.to_owned()),
            (format!("r:{id}:cite"), cite.to_owned()),
            (format!("h:s1:{id}"), "true".to_owned()),
        ]
    }

    #[test]
    fn a_repeat_s_doi_finds_the_record_it_repeats() {
        let mut owned = vec![
            ("s:s1:name".to_owned(), r#""PubMed""#.to_owned()),
            ("s:s1:found".to_owned(), "2".to_owned()),
        ];
        owned.extend(record(
            "x",
            "1",
            r#"{"title":"Sono","work":"title:sono:2024:rocha"}"#,
        ));
        owned.extend(record(
            "y",
            "2",
            r#"{"title":"Sono","doi":"10.1000/AB","work":"title:sono:2024:rocha"}"#,
        ));
        let pairs: Vec<(&str, &str)> = owned
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let model = Model::read(&elements(&pairs));
        let (mut works, twins) = model.works();
        assert_eq!(twins.of.get("y").map(String::as_str), Some("x"));
        // The same DOI under another title (a typo, another language) is
        // still the work the first record stands for.
        let other = WorkKey {
            doi: doi_ident("10.1000/ab"),
            title: Some("title:sleep:2024:rocha".into()),
        };
        assert_eq!(works.place(&other), Some(("x".to_owned(), false)));
    }

    #[test]
    fn a_duplicate_mark_is_on_its_record_whichever_copy_carries_it() {
        for marked in ["x", "y"] {
            let mut pairs = twins_pairs();
            let key = format!("r:{marked}:dup");
            pairs.push((key.as_str(), "true"));
            let model = Model::read(&elements(&pairs));
            let v = model.view("ana", |_| MatrixArticle::default());
            let dup: Vec<bool> = v.records.iter().map(|r| r.duplicate).collect();
            let expected = [marked == "x", marked == "y"];
            assert_eq!(dup, expected, "marked {marked}");
            assert!(v.records.iter().all(|r| r.same_as.is_none()));
            assert_eq!(v.prisma.screened, 1);
        }
        // Marking a copy in a save changes the repeats at once.
        let mut model = Model::read(&elements(&twins_pairs()));
        let mut edits = Edits::new();
        let mark = ScreeningOp::MarkDuplicate {
            record: "x".into(),
            duplicate: true,
        };
        model.apply(&mark, &mut edits).unwrap();
        let undo = decide("rui", Stage::Ta, "y", None, "");
        model.apply(&undo, &mut edits).unwrap();
    }

    #[test]
    fn a_record_without_a_doi_learns_one_once() {
        let mut model = Model::read(&elements(&twins_pairs()));
        let mut edits = Edits::new();
        let learn = |record: &str, doi: &str| ScreeningOp::LearnDoi {
            record: record.into(),
            doi: doi.into(),
        };
        let e = model
            .apply(&learn("x", "10.1000/zz"), &mut edits)
            .unwrap_err();
        assert!(e.to_string().contains("has its DOI"), "{e}");
        let pairs = vec![
            ("s:s1:name", r#""PubMed""#),
            ("r:x:note", r#""note-x""#),
            (
                "r:x:cite",
                r#"{"title":"Sono","work":"title:sono:2024:rocha"}"#,
            ),
            ("h:s1:x", "true"),
        ];
        let mut model = Model::read(&elements(&pairs));
        assert!(model.apply(&learn("x", "não é DOI"), &mut edits).is_err());
        assert!(model.apply(&learn("z", "10.1000/ab"), &mut edits).is_err());
        model
            .apply(&learn("x", "https://doi.org/10.1000/AB"), &mut edits)
            .unwrap();
        let cite = model.records["x"].cite.clone().unwrap();
        assert_eq!(cite.work().doi, doi_ident("10.1000/ab"));
        assert!(
            edits
                .get("r:x:cite")
                .is_some_and(|v| v.as_ref().is_some_and(|j| j.contains("doi_key")))
        );
        assert!(model.apply(&learn("x", "10.1000/cd"), &mut edits).is_err());
    }

    #[test]
    fn a_removed_search_keeps_decisions_until_its_record_is_taken_up_again() {
        let mut ops = base();
        ops.push(decide("ana", Stage::Ta, "a", Some(Verdict::Include), ""));
        ops.push(ScreeningOp::MarkDuplicate {
            record: "b".into(),
            duplicate: true,
        });
        ops.push(ScreeningOp::RemoveSource { id: "s".into() });
        let (_, edits) = built::<Model>(&ops).unwrap();
        let removed = stored(&edits);
        assert!(removed.iter().any(|(k, _)| k == "d:ana:ta:a"), "kept");
        // Another device imported a search that found the record before
        // the removal reached it: after the merge, the decision is there.
        let mut merged = removed.clone();
        for (k, v) in [
            ("s:s2:name", r#""Scopus""#),
            ("s:s2:found", "1"),
            ("h:s2:a", "true"),
        ] {
            merged.push((k.into(), v.into()));
        }
        let v = Model::read(&merged).view("ana", |_| MatrixArticle::default());
        assert_eq!(v.records.len(), 1);
        assert_eq!(v.records[0].ta.outcome, Outcome::Include);
        // Taken up again once no search kept it: screened afresh, the
        // duplicate mark gone too.
        let mut model = Model::read(&removed);
        let mut edits = Edits::new();
        model.apply(&source("s3", 2), &mut edits).unwrap();
        for rec in ["a", "b"] {
            let op = ScreeningOp::Found {
                source: "s3".into(),
                record: rec.into(),
            };
            model.apply(&op, &mut edits).unwrap();
        }
        let v = model.view("ana", |_| MatrixArticle::default());
        assert_eq!(v.records[0].ta.outcome, Outcome::Pending);
        assert!(!v.records[1].duplicate);
        assert_eq!(edits.get("d:ana:ta:a"), Some(&None));
    }

    #[test]
    fn only_new_records_count_toward_the_limit() {
        let mut pairs = vec![
            ("s:s1:name".to_owned(), r#""PubMed""#.to_owned()),
            ("s:s1:found".to_owned(), "1".to_owned()),
        ];
        for i in 0..MAX_SCREENING_RECORDS {
            let id = format!("{i:024x}");
            pairs.push((format!("r:{id}:note"), format!(r#""{id}""#)));
            pairs.push((format!("h:s1:{id}"), "true".to_owned()));
        }
        let model = Model::read(&pairs);
        assert_eq!(model.records.len(), MAX_SCREENING_RECORDS);
        let old = format!("{:024x}", 7);
        let all_known = [
            Landing::Record(old.clone()),
            Landing::Note(old.clone(), Cite::default()),
        ];
        assert_eq!(
            adds(&model, &all_known),
            (0, 0),
            "a full screening takes them"
        );
        let one_new = [Landing::New(Cite::default())];
        assert_eq!(adds(&model, &one_new), (1, 1));
        // Only the records a live search keeps count toward what is shown:
        // with one search gone, its records leave room for new ones, and
        // stay stored (a search imported elsewhere may still find them).
        let mut model = model;
        let mut edits = Edits::new();
        model
            .apply(&ScreeningOp::RemoveSource { id: "s1".into() }, &mut edits)
            .unwrap();
        model.apply(&source("s2", 1), &mut edits).unwrap();
        assert_eq!(model.live_records(), 0);
        let back = [Landing::Note(old, Cite::default())];
        assert_eq!(adds(&model, &back), (1, 0), "shown again, stored already");
        let fresh = ScreeningOp::AddRecord {
            id: "f".repeat(MAX_ID),
            note: "f".repeat(MAX_ID),
            source: "s2".into(),
            cite: Cite::default(),
        };
        model.apply(&fresh, &mut edits).unwrap();
        assert_eq!(model.records.len(), MAX_SCREENING_RECORDS + 1);
        assert_eq!(model.live_count(), 1);
    }

    /// A vault holding an empty screening (the vault comes from the
    /// library's test helper, so the setup lives in one place).
    fn vault_with_a_screening() -> (tempfile::TempDir, Workspace, String) {
        let (d, mut w) = crate::library::tests::ws();
        let id = w.create_note(None, NoteKind::Screening).unwrap().id;
        (d, w, id)
    }

    /// One invented RIS record.
    const RIS: &str =
        "TY  - JOUR\nTI  - Caminhada e glicemia\nAU  - Lima, Clara\nPY  - 2023\nER  - \n";

    #[test]
    fn a_settlement_through_the_workspace_is_the_vault_s_own() {
        let (_d, mut w, id) = vault_with_a_screening();
        w.screening_import(&id, "PubMed", "", RIS).unwrap();
        let rec = w.screening_read(&id).unwrap().records[0].id.clone();
        // Another member's decision, as a sync brings it in.
        let theirs = decide("rui", Stage::Ta, &rec, Some(Verdict::Exclude), "");
        w.apply_keyed_kept::<Model>(&id, &[theirs]).unwrap();
        // This vault's own, whatever reviewer the request names.
        let mine = decide("someoneelse", Stage::Ta, &rec, Some(Verdict::Include), "");
        w.screening_apply(&id, &[mine]).unwrap();
        let v = w.screening_read(&id).unwrap();
        assert_eq!(v.records[0].ta.outcome, Outcome::Conflict);
        let settle = resolve("someoneelse", Stage::Ta, &rec, Some(Verdict::Include), "");
        w.screening_apply(&id, &[settle]).unwrap();
        let me = w.reviewer();
        let m = w.read_keyed::<Model>(&id).unwrap();
        let s = &m.settled[&(rec, Stage::Ta)];
        assert_eq!(s.by, me);
        assert!(!m.settled.values().any(|s| s.by == "someoneelse"));
        let v = w.screening_read(&id).unwrap();
        assert_eq!(
            (v.records[0].ta.outcome, v.records[0].ta.resolved),
            (Outcome::Include, true)
        );
    }

    #[test]
    fn a_stored_change_is_not_refused_when_the_title_is_late() {
        let (_d, mut w, id) = vault_with_a_screening();
        w.fail_summarize_of = Some(id.clone());
        let title = ScreeningOp::SetTitle {
            title: "Revisão".into(),
        };
        w.screening_apply(&id, &[title]).unwrap();
        assert_eq!(w.fail_summarize_of, None, "the screening was saved");
        assert!(w.summaries_owed.contains(&id));
        // An import whose screening's title is late keeps its new articles.
        w.fail_summarize_of = Some(id.clone());
        let report = w.screening_import(&id, "PubMed", "", RIS).unwrap();
        assert_eq!((report.added, report.new_articles), (1, 1));
        let v = w.screening_read(&id).unwrap();
        assert!(!v.records[0].article.missing, "the article was not trashed");
        assert!(w.trashed().unwrap().is_empty());
    }

    #[test]
    fn a_stored_change_is_not_refused_when_the_note_cannot_be_read_again() {
        let (_d, mut w, id) = vault_with_a_screening();
        let title = |t: &str| ScreeningOp::SetTitle { title: t.into() };
        // The summary remade with the write is given back as it is: a
        // reading that would fail afterwards is never needed.
        w.fail_kept_reread = true;
        let made = w.screening_apply(&id, &[title("Revisão")]).unwrap();
        assert_eq!(made.title, "Revisão");
        assert!(w.fail_kept_reread, "the note was not read again");
        // When the summary itself cannot be remade, the note is read again,
        // and a failed reading still does not refuse the stored change.
        w.fail_summarize_of = Some(id.clone());
        w.screening_apply(&id, &[title("Revisão 2")]).unwrap();
        assert!(!w.fail_kept_reread, "the note was read again");
        assert_eq!(w.screening_read(&id).unwrap().title, "Revisão 2");
    }

    #[test]
    fn a_read_only_screening_takes_no_import_and_makes_no_note() {
        let (_d, mut w, id) = vault_with_a_screening();
        w.store.set_note_owner(&id, &[7; 16]).unwrap();
        w.store.set_shared_role(&id, "reader").unwrap();
        let before = w.notes(None).unwrap().len();
        let e = w.screening_import(&id, "PubMed", "", RIS).unwrap_err();
        assert!(matches!(e, CoreError::ReadOnly(_)), "{e:?}");
        assert_eq!(w.notes(None).unwrap().len(), before);
        assert!(w.trashed().unwrap().is_empty());
    }

    #[test]
    fn notes_the_trash_could_not_take_are_named() {
        let (_d, mut w, id) = vault_with_a_screening();
        let real = w.store.note(&id).unwrap().into();
        let gone = NoteSummary {
            id: "nao-existe".into(),
            title: "Perdida".into(),
            ..w.store.note(&id).unwrap().into()
        };
        let left = w.trash_all(&[real, gone]);
        assert_eq!(left.len(), 1);
        assert_eq!(
            (left[0].id.as_str(), left[0].title.as_str()),
            ("nao-existe", "Perdida")
        );
        assert_eq!(w.trashed().unwrap().len(), 1);
        // A trash the manifest refused is undone here too: the note is
        // still in the folder, so it is named, and a new try sends it.
        let other = w.create_note(None, NoteKind::Doc).unwrap();
        w.fail_trash_mirror = 1;
        let left = w.trash_all(std::slice::from_ref(&other));
        assert_eq!(w.fail_trash_mirror, 0, "the manifest was asked");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, other.id);
        assert!(w.store.note(&other.id).unwrap().trashed_at.is_none());
        assert!(w.trash_all(std::slice::from_ref(&other)).is_empty());
        // When even the undo fails, the row keeps its trash mark: the
        // manifest is told once more, and the note is not named as left.
        let third = w.create_note(None, NoteKind::Doc).unwrap();
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER keep_trash BEFORE UPDATE ON notes \
                 WHEN OLD.trashed_at IS NOT NULL AND NEW.trashed_at IS NULL \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        w.fail_trash_mirror = 1;
        assert!(w.trash_all(std::slice::from_ref(&third)).is_empty());
        assert_eq!(w.fail_trash_mirror, 0, "the first news failed");
        let mirrored = w.manifest.notes();
        let row = mirrored.iter().find(|n| n.id == third.id).unwrap();
        assert!(row.trashed.is_some(), "the news was sent again");
    }
}
