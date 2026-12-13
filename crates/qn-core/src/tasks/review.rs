//! Spaced review of PDF highlights (phase 16, deliverable 4a;
//! `docs/PLANO-DE-MATURIDADE.md`, phase 16).
//!
//! A mark made in the PDF reader can become a review card. The schedule
//! comes from the FSRS algorithm (the `fsrs` crate), here with its default
//! weights; fitting them to the person's own answers is deliverable 4b.
//!
//! What is reviewed and how it went is personal, so it lives in the
//! account's task list (a note of kind `Tasks`, never shared), even when
//! the PDF hangs on a note shared with others: reviewing a colleague's
//! marks never writes to their note. Two kinds of element hold it, both
//! ignored by the task reader and by older versions, so no new kind of
//! note and no new sync protocol:
//!
//! - `r:card:<mark>`: the mark is a card, with the file it is on and when
//!   it became one. Taking the element away takes the card out;
//! - `r:log:<id>`: one answer, with its card, its moment and its grade
//!   (1 again, 2 hard, 3 good, 4 easy). One element per answer, so two
//!   devices answering apart both keep theirs when they meet.
//!
//! The card's text and page are read from the mark itself, so a mark that
//! is gone (or a file not on this device yet) leaves its card out of the
//! queue instead of showing it empty. Everything synced is read as
//! untrusted: a grade out of range, a moment out of reason or an id that
//! is not one leaves that element out.
//!
//! Analogy: index cards in a shoebox. The card points at the passage in
//! the book; each time you test yourself you drop a slip in the box saying
//! how it went, and the slips decide when the card comes up again.

use std::collections::{BTreeMap, HashMap, HashSet};

use fsrs::{FSRS, MemoryState, NextStates};
use serde::{Deserialize, Serialize};

use crate::highlight::{read_mark, valid_attachment};
use crate::keyed::valid_id;
use crate::{CoreError, Result, Workspace};

/// Prefix of a card's element: `r:card:<mark id>`.
const CARD: &str = "r:card:";
/// Prefix of an answer's element: `r:log:<answer id>`.
const LOG: &str = "r:log:";
/// Most cards the account keeps; the oldest win when sync brings more.
pub const MAX_REVIEW_CARDS: usize = 20_000;
/// Most answers read per card, the newest; older ones still count for
/// nothing once the card has this many.
const MAX_LOGS_PER_CARD: usize = 1_000;
/// Most cards a queue lists at once (the count says how many are due).
pub const MAX_REVIEW_QUEUE: usize = 500;
/// The share of cards the schedule aims to have remembered when they come
/// up again: FSRS's usual 90%.
const RETENTION: f32 = 0.9;
/// One day, in milliseconds.
const DAY_MS: f64 = 86_400_000.0;
/// The shortest wait before a card comes up again: one minute, so a card
/// answered "again" does not come back the very same instant.
const MIN_WAIT_DAYS: f32 = 60_000.0 / 86_400_000.0;
/// The longest wait: a hundred years.
const MAX_WAIT_DAYS: f32 = 36_500.0;
/// The latest moment read as real: 1 January 3000, in milliseconds.
const MAX_AT: i64 = 32_503_680_000_000;

/// A card as stored: the file the mark is on and when it became a card.
#[derive(Serialize, Deserialize)]
struct StoredCard {
    a: String,
    #[serde(default)]
    at: i64,
}

/// An answer as stored: the card, the moment and the grade.
#[derive(Serialize, Deserialize)]
struct StoredLog {
    c: String,
    at: i64,
    g: u8,
}

/// One card as the review tab shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReviewCard {
    /// The mark's id, which is the card's id too.
    pub id: String,
    /// The file the mark is on.
    pub attachment: String,
    /// The note the file is attached to, which holds the mark.
    pub owner: String,
    /// The file's name.
    pub file: String,
    /// The page, counted from 1.
    pub page: u32,
    /// The marked passage.
    pub text: String,
    /// How many answers it has.
    pub reviews: u32,
    /// When it is due, in milliseconds since 1970 (a new card is due from
    /// when it became a card).
    pub due: i64,
    /// The wait, in days, each answer would set if given now: again, hard,
    /// good, easy. Empty when the schedule could not be worked out.
    pub waits: Vec<f32>,
}

/// What the review tab shows: the cards due now and what comes next.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ReviewQueue {
    /// The cards due now, the longest due first, at most
    /// [`MAX_REVIEW_QUEUE`].
    pub due: Vec<ReviewCard>,
    /// How many cards are due now (may be more than are listed).
    pub due_count: usize,
    /// How many cards there are, due or not.
    pub cards: usize,
    /// When the next card that is not due yet will be.
    pub next: Option<i64>,
}

/// One answer read back: its id, moment and grade.
type Answer = (String, i64, u8);

/// The review elements of the account's task lists.
#[derive(Default)]
struct Read {
    /// Mark id → (file, when it became a card); the first list to name a
    /// card wins.
    cards: BTreeMap<String, (String, i64)>,
    /// Mark id → its answers, in any order.
    logs: HashMap<String, Vec<Answer>>,
}

/// A stored card read back, or `None` when it does not hold together.
fn read_card(key: &str, json: &str) -> Option<(String, String, i64)> {
    let mark = key.strip_prefix(CARD)?;
    let card: StoredCard = serde_json::from_str(json).ok()?;
    (valid_id(mark) && valid_attachment(&card.a) && (0..=MAX_AT).contains(&card.at))
        .then(|| (mark.to_owned(), card.a, card.at))
}

/// A stored answer read back, or `None` when it does not hold together.
fn read_log(key: &str, json: &str) -> Option<(String, Answer)> {
    let id = key.strip_prefix(LOG)?;
    let log: StoredLog = serde_json::from_str(json).ok()?;
    (valid_id(id) && valid_id(&log.c) && (1..=MAX_AT).contains(&log.at) && (1..=4).contains(&log.g))
        .then(|| (log.c, (id.to_owned(), log.at, log.g)))
}

/// Reads the review elements of one list into `out`, without overwriting
/// what an earlier list already said about a card.
fn read_into(out: &mut Read, elements: &[(String, String)]) {
    for (key, json) in elements {
        if let Some((mark, file, at)) = read_card(key, json) {
            out.cards.entry(mark).or_insert((file, at));
        } else if let Some((card, answer)) = read_log(key, json) {
            out.logs.entry(card).or_default().push(answer);
        }
    }
}

/// A new answer's id: lowercase hex, as element ids are.
fn new_log_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..20].to_owned()
}

/// Days between two moments, never negative (a clock set back between
/// two answers counts as no time at all).
fn days_between(from: i64, to: i64) -> f32 {
    ((to - from).max(0) as f64 / DAY_MS) as f32
}

/// A wait kept within one minute and a hundred years (FSRS can give a few
/// seconds for "again", or a huge number for a damaged state).
fn clamp_wait(days: f32) -> f32 {
    if days.is_finite() {
        days.clamp(MIN_WAIT_DAYS, MAX_WAIT_DAYS)
    } else {
        MAX_WAIT_DAYS
    }
}

/// The state and wait an answer of grade `g` leads to.
fn pick(states: &NextStates, g: u8) -> (MemoryState, f32) {
    let s = match g {
        1 => &states.again,
        2 => &states.hard,
        3 => &states.good,
        _ => &states.easy,
    };
    (s.memory, s.interval)
}

/// Where a card stands after its answers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Standing {
    /// What FSRS knows of the card's memory; `None` for a new card.
    memory: Option<MemoryState>,
    /// The last answer's moment and the wait it set, in days.
    last: Option<(i64, f32)>,
    /// How many answers counted.
    reviews: u32,
}

/// Replays a card's answers, oldest first (ties by id, the same on every
/// device). Answers that FSRS cannot take (a damaged history) start the
/// card over as new instead of hiding it.
fn replay(fsrs: &FSRS, answers: &mut [Answer]) -> Standing {
    answers.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    let skip = answers.len().saturating_sub(MAX_LOGS_PER_CARD);
    let mut out = Standing::default();
    for (_, at, g) in &answers[skip..] {
        let elapsed = out.last.map_or(0.0, |(last, _)| days_between(last, *at));
        match fsrs.next_states_with_elapsed_days(out.memory, RETENTION, elapsed) {
            Ok(states) => {
                let (memory, wait) = pick(&states, *g);
                out.memory = Some(memory);
                out.last = Some((*at, clamp_wait(wait)));
                out.reviews += 1;
            }
            Err(_) => out = Standing::default(),
        }
    }
    out
}

/// When a card with standing `s`, a card since `since`, is due.
fn due_at(s: &Standing, since: i64) -> i64 {
    match s.last {
        Some((at, wait)) => at.saturating_add((f64::from(wait) * DAY_MS) as i64),
        None => since,
    }
}

/// The wait each answer would set now, again to easy; empty when FSRS
/// cannot work it out.
fn waits_now(fsrs: &FSRS, s: &Standing, now: i64) -> Vec<f32> {
    let elapsed = s.last.map_or(0.0, |(at, _)| days_between(at, now));
    fsrs.next_states_with_elapsed_days(s.memory, RETENTION, elapsed)
        .map(|states| (1..=4).map(|g| clamp_wait(pick(&states, g).1)).collect())
        .unwrap_or_default()
}

/// The FSRS scheduler with its default weights (deliverable 4b fits them
/// to the person's answers).
fn scheduler() -> Result<FSRS> {
    FSRS::new(&[]).map_err(|e| CoreError::Invalid(e.to_string()))
}

/// A mark's content as a card shows it: file, owner note, name, page, text.
struct Content {
    attachment: String,
    owner: String,
    file: String,
    page: u32,
    text: String,
}

impl Workspace {
    /// Reads the review elements of every task list, lowest id first.
    fn read_review(&mut self) -> Result<Read> {
        let mut out = Read::default();
        for list in self.task_list_ids()? {
            read_into(&mut out, &self.doc(&list)?.canvas_elements());
        }
        // The oldest cards first, then by id: the same on every device.
        if out.cards.len() > MAX_REVIEW_CARDS {
            let mut by_age: Vec<(i64, String)> = out
                .cards
                .iter()
                .map(|(m, (_, at))| (*at, m.clone()))
                .collect();
            by_age.sort();
            let keep: std::collections::HashSet<String> = by_age
                .into_iter()
                .take(MAX_REVIEW_CARDS)
                .map(|(_, m)| m)
                .collect();
            out.cards.retain(|m, _| keep.contains(m));
        }
        Ok(out)
    }

    /// The content of each card's mark, by mark id. Marks are read once per
    /// file. A file not on this device, or a note that cannot be read here
    /// (left, or not yet synced), leaves its cards out: one file that
    /// cannot be read must not keep the rest from being reviewed.
    fn card_contents(
        &mut self,
        cards: &BTreeMap<String, (String, i64)>,
    ) -> HashMap<String, Content> {
        // A set per file: a file can hold thousands of cards, and each of
        // its marks is looked up once.
        let mut by_file: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
        for (mark, (file, _)) in cards {
            by_file
                .entry(file.as_str())
                .or_default()
                .insert(mark.as_str());
        }
        let mut out = HashMap::new();
        for (file, marks) in by_file {
            let Ok(row) = self.store.attachment(file) else {
                continue;
            };
            let Ok(found) = self.peek_doc(&row.note_id, |d| {
                d.canvas_elements()
                    .iter()
                    .filter_map(|(k, v)| read_mark(k, v))
                    .filter(|h| h.attachment == file && marks.contains(&h.id.as_str()))
                    .collect::<Vec<_>>()
            }) else {
                continue;
            };
            for h in found {
                out.insert(
                    h.id,
                    Content {
                        attachment: file.to_owned(),
                        owner: row.note_id.clone(),
                        file: row.name.clone(),
                        page: h.page,
                        text: h.text,
                    },
                );
            }
        }
        out
    }

    /// The review queue at moment `now` (milliseconds since 1970): the
    /// cards due, the longest due first and new cards in the order they
    /// were made, with the wait each answer would set.
    pub fn review_queue(&mut self, now: i64) -> Result<ReviewQueue> {
        let mut read = self.read_review()?;
        let contents = self.card_contents(&read.cards);
        let fsrs = scheduler()?;
        let mut out = ReviewQueue::default();
        let mut due: Vec<(i64, String, Standing, &Content)> = Vec::new();
        for (mark, (_, since)) in &read.cards {
            let Some(content) = contents.get(mark) else {
                continue;
            };
            out.cards += 1;
            let (standing, when) = standing(&mut read.logs, &fsrs, mark, *since);
            if when <= now {
                due.push((when, mark.clone(), standing, content));
            } else {
                out.next = Some(out.next.map_or(when, |n: i64| n.min(when)));
            }
        }
        due.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        out.due_count = due.len();
        out.due = due
            .into_iter()
            .take(MAX_REVIEW_QUEUE)
            .map(|(when, id, standing, c)| ReviewCard {
                waits: waits_now(&fsrs, &standing, now),
                id,
                attachment: c.attachment.clone(),
                owner: c.owner.clone(),
                file: c.file.clone(),
                page: c.page,
                text: c.text.clone(),
                reviews: standing.reviews,
                due: when,
            })
            .collect();
        Ok(out)
    }

    /// The marks of file `attachment` that are cards.
    pub fn review_marks(&mut self, attachment: &str) -> Result<Vec<String>> {
        Ok(self
            .read_review()?
            .cards
            .into_iter()
            .filter(|(_, (file, _))| file == attachment)
            .map(|(mark, _)| mark)
            .collect())
    }

    /// Makes mark `mark` of file `attachment` a card (`on`) or takes it out
    /// with its answers. Turning on a card that already is one does nothing;
    /// it must be a mark on that file.
    pub fn set_review(&mut self, attachment: &str, mark: &str, on: bool, now: i64) -> Result<()> {
        if !valid_id(mark) || !valid_attachment(attachment) {
            return Err(CoreError::NotFound(format!("highlight {mark}")));
        }
        if !on {
            return self.forget_review(mark);
        }
        if !self
            .pdf_highlights(attachment)?
            .iter()
            .any(|h| h.id == mark)
        {
            return Err(CoreError::NotFound(format!("highlight {mark}")));
        }
        let read = self.read_review()?;
        if read.cards.contains_key(mark) {
            return Ok(());
        }
        if read.cards.len() >= MAX_REVIEW_CARDS {
            return Err(CoreError::Invalid(format!(
                "the review keeps at most {MAX_REVIEW_CARDS} cards"
            )));
        }
        let json = serde_json::to_string(&StoredCard {
            a: attachment.to_owned(),
            at: now.clamp(0, MAX_AT),
        })?;
        let home = self.home_task_list()?;
        self.write_task_list(&home, &[(format!("{CARD}{mark}"), json)], &[])
    }

    /// Takes card `mark` out of every list, with its answers. Nothing to do
    /// when it is no card.
    pub(crate) fn forget_review(&mut self, mark: &str) -> Result<()> {
        let card_key = format!("{CARD}{mark}");
        for list in self.task_list_ids()? {
            let removes: Vec<String> = self
                .doc(&list)?
                .canvas_elements()
                .into_iter()
                .filter(|(k, v)| {
                    *k == card_key || read_log(k, v).is_some_and(|(card, _)| card == mark)
                })
                .map(|(k, _)| k)
                .collect();
            self.write_task_list(&list, &[], &removes)?;
        }
        Ok(())
    }

    /// Records answer `grade` (1 again, 2 hard, 3 good, 4 easy) to card
    /// `mark` at moment `now`. Gives back whether it was recorded: a card
    /// that is not due at `now` keeps its schedule and takes no answer
    /// (`false`), so a card shown twice (a stale screen, a double tap, a
    /// second device) is answered once. The queue that follows is read
    /// apart ([`Self::review_queue`]): a failure there must not make a saved
    /// answer look refused and invite a second one.
    pub fn review_answer(&mut self, mark: &str, grade: u8, now: i64) -> Result<bool> {
        if !(1..=4).contains(&grade) {
            return Err(CoreError::Invalid(format!("grade {grade} is not 1 to 4")));
        }
        if !(1..=MAX_AT).contains(&now) {
            return Err(CoreError::Invalid("the clock is out of range".into()));
        }
        let mut read = self.read_review()?;
        let since = match read.cards.get(mark) {
            Some((_, since)) if valid_id(mark) => *since,
            _ => return Err(CoreError::NotFound(format!("review card {mark}"))),
        };
        if standing(&mut read.logs, &scheduler()?, mark, since).1 > now {
            return Ok(false);
        }
        let json = serde_json::to_string(&StoredLog {
            c: mark.to_owned(),
            at: now,
            g: grade,
        })?;
        let home = self.home_task_list()?;
        self.write_task_list(&home, &[(format!("{LOG}{}", new_log_id()), json)], &[])?;
        Ok(true)
    }
}

/// Where card `mark`, a card since `since`, stands after its answers in
/// `logs`, and when it is due. It takes the answers alone (not the whole
/// `Read`) so the queue can walk the cards while it replays them.
fn standing(
    logs: &mut HashMap<String, Vec<Answer>>,
    fsrs: &FSRS,
    mark: &str,
    since: i64,
) -> (Standing, i64) {
    let standing = replay(fsrs, logs.get_mut(mark).map_or(&mut [], |v| v));
    let when = due_at(&standing, since);
    (standing, when)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::tests::{rect, vault_with_pdf};

    /// 2026-12-13 12:00 UTC: "now" when a test starts.
    const T0: i64 = 1_797_163_200_000;
    /// One day, in milliseconds.
    const DAY: i64 = 86_400_000;

    /// The answers `(moment, grade)` as stored ones, with ids in order.
    fn answers(list: &[(i64, u8)]) -> Vec<Answer> {
        list.iter()
            .enumerate()
            .map(|(i, (at, g))| (format!("{i:04}"), *at, *g))
            .collect()
    }

    #[test]
    fn synced_elements_that_do_not_hold_together_are_left_out() {
        let ok = r#"{"a":"0123-abcd","at":5}"#;
        assert!(read_card("r:card:abc123", ok).is_some());
        for (key, json) in [
            ("r:card:ABC", ok),
            ("r:card:", ok),
            ("r:card:abc", r#"{"a":"../x","at":5}"#),
            ("r:card:abc", r#"{"a":"0123","at":-1}"#),
            ("r:card:abc", "not json"),
        ] {
            assert!(read_card(key, json).is_none(), "{key} {json}");
        }
        let log = r#"{"c":"abc","at":5,"g":3}"#;
        assert!(read_log("r:log:x1", log).is_some());
        for (key, json) in [
            ("r:log:X1", log),
            ("r:log:x1", r#"{"c":"abc","at":5,"g":0}"#),
            ("r:log:x1", r#"{"c":"abc","at":5,"g":5}"#),
            ("r:log:x1", r#"{"c":"abc","at":0,"g":3}"#),
            ("r:log:x1", r#"{"c":"ABC","at":5,"g":3}"#),
            ("r:log:x1", r#"{"c":"abc","at":99999999999999999,"g":3}"#),
        ] {
            assert!(read_log(key, json).is_none(), "{key} {json}");
        }
    }

    #[test]
    fn good_answers_push_the_card_further_and_again_brings_it_back_soon() {
        let fsrs = FSRS::new(&[]).unwrap();
        let first = replay(&fsrs, &mut answers(&[(T0, 3)]));
        let second = replay(&fsrs, &mut answers(&[(T0, 3), (due_at(&first, T0), 3)]));
        let (_, w1) = first.last.unwrap();
        let (_, w2) = second.last.unwrap();
        assert!(w1 >= 1.0 && w2 > w1, "{w1} then {w2}");
        assert_eq!(second.reviews, 2);
        let lapse = replay(&fsrs, &mut answers(&[(T0, 3), (due_at(&first, T0), 1)]));
        assert!(lapse.last.unwrap().1 < 1.0, "{lapse:?}");
        // The order the answers arrive in does not matter.
        let mut shuffled = answers(&[(T0, 3), (due_at(&first, T0), 3)]);
        shuffled.reverse();
        assert_eq!(replay(&fsrs, &mut shuffled), second);
    }

    #[test]
    fn the_waits_go_up_from_again_to_easy_and_stay_in_bounds() {
        let fsrs = FSRS::new(&[]).unwrap();
        let new = waits_now(&fsrs, &Standing::default(), T0);
        assert_eq!(new.len(), 4);
        assert!(new.windows(2).all(|w| w[0] <= w[1]), "{new:?}");
        assert!(
            new[0] >= MIN_WAIT_DAYS && new[3] <= MAX_WAIT_DAYS,
            "{new:?}"
        );
        // A clock set back counts as no time, never as negative time.
        assert_eq!(days_between(T0, T0 - DAY), 0.0);
        assert_eq!(clamp_wait(f32::NAN), MAX_WAIT_DAYS);
        assert_eq!(clamp_wait(0.0), MIN_WAIT_DAYS);
    }

    #[test]
    fn highlights_become_cards_that_come_back_on_schedule() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, reference, file) = vault_with_pdf(d.path());
        let a = w
            .add_pdf_highlight(&file, 2, &[rect(0.1, 0.1, 0.5, 0.02)], "Glicemia de jejum.")
            .unwrap()
            .highlight;
        let b = w
            .add_pdf_highlight(
                &file,
                4,
                &[rect(0.1, 0.1, 0.5, 0.02)],
                "HbA1c acima de 6,5%.",
            )
            .unwrap()
            .highlight;
        assert_eq!(w.review_queue(T0).unwrap(), ReviewQueue::default());

        w.set_review(&file, &a.id, true, T0).unwrap();
        w.set_review(&file, &b.id, true, T0 + 1).unwrap();
        // Turning on twice keeps one card; a mark of no file is refused.
        w.set_review(&file, &a.id, true, T0 + 2).unwrap();
        assert!(w.set_review(&file, "abcdef", true, T0).is_err());
        let mut marks = w.review_marks(&file).unwrap();
        marks.sort();
        let mut both = vec![a.id.clone(), b.id.clone()];
        both.sort();
        assert_eq!(marks, both);

        let q = w.review_queue(T0 + 10).unwrap();
        assert_eq!((q.cards, q.due_count, q.next), (2, 2, None));
        let first = &q.due[0];
        assert_eq!(
            (
                first.id.as_str(),
                first.page,
                first.text.as_str(),
                first.file.as_str()
            ),
            (a.id.as_str(), 2, "Glicemia de jejum.", "silva2021.pdf")
        );
        assert_eq!(first.owner, reference.id);
        assert_eq!((first.reviews, first.waits.len()), (0, 4));

        // Answering "good" sends the card days ahead; the other stays due.
        assert!(w.review_answer(&a.id, 3, T0 + 20).unwrap());
        let q = w.review_queue(T0 + 20).unwrap();
        assert_eq!((q.cards, q.due_count), (2, 1));
        assert_eq!(q.due[0].id, b.id);
        let next = q.next.unwrap();
        assert!(next >= T0 + DAY, "{next}");
        assert!(w.review_answer(&a.id, 0, T0).is_err());
        assert!(w.review_answer("abcdef", 3, T0).is_err());
        // A card answered again before it is due (a stale screen, a double
        // tap) keeps its one answer and its schedule.
        assert!(!w.review_answer(&a.id, 1, T0 + 30).unwrap());
        assert_eq!(w.review_queue(T0 + 30).unwrap(), q);

        // Kept after the vault is locked and opened again, and due once
        // its time comes.
        drop(w);
        let mut w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        let q = w.review_queue(next).unwrap();
        assert_eq!(q.due_count, 2);
        let again = q.due.iter().find(|c| c.id == a.id).unwrap();
        assert_eq!(again.reviews, 1);

        // Taking a card out drops its answers; removing a mark drops its card.
        w.set_review(&file, &a.id, false, T0).unwrap();
        w.remove_pdf_highlight(&file, &b.id).unwrap();
        assert_eq!(w.review_queue(next).unwrap(), ReviewQueue::default());
        assert!(w.review_marks(&file).unwrap().is_empty());
        let left: Vec<String> = {
            let list = w.home_task_list().unwrap();
            w.doc(&list)
                .unwrap()
                .canvas_elements()
                .into_iter()
                .map(|(k, _)| k)
                .filter(|k| k.starts_with("r:"))
                .collect()
        };
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn review_elements_leave_the_tasks_alone() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, _, file) = vault_with_pdf(d.path());
        let mark = w
            .add_pdf_highlight(&file, 1, &[rect(0.1, 0.1, 0.5, 0.02)], "Trecho.")
            .unwrap()
            .highlight;
        let today = qn_planner::Date::from_ymd(2026, 12, 13).unwrap();
        w.add_task(
            "Ler o artigo",
            today,
            qn_planner::Lang::Pt,
            Default::default(),
        )
        .unwrap();
        w.set_review(&file, &mark.id, true, T0).unwrap();
        w.review_answer(&mark.id, 4, T0).unwrap();
        let tasks = w.tasks(today).unwrap();
        assert_eq!(tasks.tasks.len(), 1);
        assert_eq!(tasks.tasks[0].title, "Ler o artigo");
    }
}
