//! Suggested changes to a text note (phase 17, deliverable 4b): an advisor
//! proposes other words for a stretch of the student's text, and whoever
//! may write the note accepts the proposal (the text changes) or turns it
//! down (it does not). They travel with the comments, in the same panel
//! and the same reads and saves (`crate::comments`).
//!
//! Like the comments, each suggestion lives in the note's element map,
//! sealed with the note's key, one value per field:
//!
//! - `rs:<id>:a`: the words it is about, two character ids
//!   ([`crate::doc::Anchor`]), written once;
//! - `rs:<id>:q`: those words as they read then, whole: acceptance checks
//!   that they still read so;
//! - `rs:<id>:i`: the words proposed in their place ("" proposes deleting
//!   them);
//! - `rs:<id>:w` and `rs:<id>:at`: who suggested it and when;
//! - `rs:<id>:d` and `rs:<id>:dt`: who accepted it and when;
//! - `rs:<id>:no` and `rs:<id>:nt`: who turned it down and when (kept
//!   apart from the acceptance, so one made at the same time never
//!   names the wrong person);
//! - `rs:<id>:in:<peer>`: device `<peer>` accepted it, replacing the words
//!   in the same change; the value holds the anchor of the words that
//!   device wrote ("" for a deletion);
//! - `rs:<id>:gone`: the suggestion was taken out of the list; its id
//!   stays taken.
//!
//! Accepting changes the text, which two devices may do at once: both
//! delete the same characters (a deletion counts once) and both write the
//! proposed words, which would then read twice. Each device's acceptance
//! is a key of its own, so both are kept, and the copy written by any
//! device but the lowest-numbered one is taken back by the next device
//! that may write the note and opens it (`Workspace::drop_double_accepts`).
//! Every device picks the same copy, so they all agree, and taking back a
//! copy already gone changes nothing. An acceptance always wins over a
//! refusal made at the same time: the text already changed.
//!
//! Analogy: a correction written in the margin with an arrow to the words;
//! the author either copies it into the text or crosses it out. When two
//! copies of the manuscript accept it at once, each signs its copy, and
//! the signature with the lowest number is the one kept.

use std::collections::{HashMap, HashSet};

use crate::comments::CommentPlace;
use crate::doc::Anchor;
use crate::keyed::prelude::*;
use crate::keyed::{check_json, split_edits};

/// Most suggestions (taken out ones included) one note keeps.
pub const MAX_SUGGESTIONS: usize = 2000;
/// Longest stretch a suggestion may be about, and longest text it may
/// propose, in characters: the stretch is kept whole, to check it before
/// accepting.
pub const MAX_SUGGESTED: usize = 4000;

/// Where a suggestion stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SuggestionState {
    /// Waiting for a decision.
    Open,
    /// Accepted: the text took the proposed words.
    Accepted,
    /// Turned down: the text kept its words.
    Rejected,
}

/// One suggestion as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteSuggestion {
    pub id: String,
    /// The words, as UTF-16 offsets into the text at the view's version.
    pub from: usize,
    pub to: usize,
    pub place: CommentPlace,
    /// The words as they read when it was suggested.
    pub quote: String,
    /// The words proposed in their place ("" to delete them).
    pub text: String,
    /// Its author's pseudonymous id and the name they go by here.
    pub by: String,
    pub name: String,
    /// When it was suggested, in milliseconds (0 when unknown).
    pub at: i64,
    /// Suggested by this vault: it may take it back while it is open.
    pub mine: bool,
    pub state: SuggestionState,
    /// Who decided on it (empty while open) and the name they go by.
    pub decided_by: String,
    pub decided_name: String,
    /// This vault decided on it.
    pub decided_mine: bool,
}

/// One stored suggestion, as read from the map.
#[derive(Clone, Debug, Default)]
struct Stored {
    anchor: Option<Anchor>,
    quote: Option<String>,
    text: Option<String>,
    by: String,
    at: i64,
    /// Who accepted it and who turned it down (empty when nobody did).
    accepted_by: String,
    rejected_by: String,
}

/// A change to the suggestions, checked against them: what
/// `Suggestions::check` takes.
pub(crate) enum SuggestionOp {
    /// Proposes `text` for the words `anchor` holds (`quote`).
    Suggest {
        id: String,
        anchor: Anchor,
        quote: String,
        text: String,
    },
    Accept(String),
    Reject(String),
    /// Takes a suggestion out of the list: its author takes back an open
    /// one, anyone who may write the note clears a decided one.
    Dismiss(String),
}

/// The text change an acceptance makes, done by the caller in the same
/// change as the map edits (see `NoteDoc::replace_stretch`).
pub(crate) struct Acceptance {
    pub anchor: Anchor,
    pub quote: String,
    pub text: String,
    /// The key prefix of this device's acceptance record.
    pub mark: String,
}

/// A note's suggestions, read from its element map.
#[derive(Debug, Default)]
pub(crate) struct Suggestions {
    items: HashMap<String, Stored>,
    gone: HashSet<String>,
    /// Ids that hold some field but are neither whole nor taken out: never
    /// shown, their ids kept taken.
    taken: HashSet<String>,
    /// Each suggestion's acceptances (taken out ones included): the
    /// device and the words it wrote.
    accepts: HashMap<String, Vec<(u64, Option<Anchor>)>>,
}

impl Suggestions {
    /// Every `rs:` entry of `elements`; anything else is left alone. A
    /// damaged entry is left out, never keeping the others from showing.
    pub(crate) fn read(elements: &[(String, String)]) -> Self {
        let mut s = Self::default();
        let mut fields: HashMap<String, Stored> = HashMap::new();
        for (key, value) in entries(elements) {
            let (id, rest) = match key.as_slice() {
                ["rs", id, rest @ ..] if valid_id(id) => (*id, rest),
                _ => continue,
            };
            match (rest, value) {
                (["gone"], _) => {
                    s.gone.insert(id.to_owned());
                }
                (["in", peer], Value::String(words)) => {
                    if let Ok(peer) = peer.parse::<u64>() {
                        s.accepts
                            .entry(id.to_owned())
                            .or_default()
                            .push((peer, Anchor::decode(&words)));
                    }
                }
                ([field], value) => {
                    let c = fields.entry(id.to_owned()).or_default();
                    match (*field, value) {
                        ("a", Value::String(v)) => c.anchor = Anchor::decode(&v),
                        ("q", Value::String(v)) => c.quote = Some(v),
                        ("i", Value::String(v)) => c.text = Some(v),
                        ("w", Value::String(v)) if valid_id(&v) => c.by = v,
                        ("at", Value::Number(n)) => {
                            c.at = n.as_i64().filter(|t| *t >= 0).unwrap_or(0)
                        }
                        ("no", Value::String(v)) if valid_id(&v) => c.rejected_by = v,
                        ("d", Value::String(v)) if valid_id(&v) => c.accepted_by = v,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for (id, c) in fields {
            if s.gone.contains(&id) {
                continue;
            }
            let whole =
                !c.by.is_empty() && c.anchor.is_some() && c.quote.is_some() && c.text.is_some();
            if whole {
                s.items.insert(id, c);
            } else {
                s.taken.insert(id);
            }
        }
        // An id known only by its acceptances (the rest arriving later, or
        // taken out) stays taken too.
        for id in s.accepts.keys() {
            if !s.items.contains_key(id) && !s.gone.contains(id) {
                s.taken.insert(id.clone());
            }
        }
        s
    }

    /// Where suggestion `id` stands.
    fn state(&self, id: &str, c: &Stored) -> SuggestionState {
        if self.accepts.get(id).is_some_and(|a| !a.is_empty()) {
            SuggestionState::Accepted
        } else if !c.rejected_by.is_empty() {
            SuggestionState::Rejected
        } else {
            SuggestionState::Open
        }
    }

    /// The copies of accepted words to take back: for each suggestion
    /// accepted by more than one device at once, the words every device
    /// but the lowest-numbered one wrote. Every device reads the same.
    pub(crate) fn doubles(&self) -> Vec<Anchor> {
        let mut out = Vec::new();
        for accepts in self.accepts.values() {
            let mut written: Vec<(u64, Anchor)> = accepts
                .iter()
                .filter_map(|(p, a)| Some((*p, (*a)?)))
                .collect();
            written.sort_by_key(|(p, _)| *p);
            out.extend(written.into_iter().skip(1).map(|(_, a)| a));
        }
        out
    }

    /// Checks `op` from author `me` at time `now` against the suggestions
    /// as earlier changes left them; when it fits, applies it here, adds
    /// its keys to `edits`, and gives back the text change an acceptance
    /// makes.
    pub(crate) fn check(
        &mut self,
        op: SuggestionOp,
        me: &str,
        now: i64,
        edits: &mut Edits,
    ) -> Result<Option<Acceptance>> {
        let refuse = |why: &str| Err(CoreError::Invalid(format!("suggestions: {why}")));
        match op {
            SuggestionOp::Suggest {
                id,
                anchor,
                quote,
                text,
            } => {
                let count = self.items.len() + self.gone.len() + self.taken.len();
                let live = self.items.contains_key(&id) || self.taken.contains(&id);
                check_new_item(
                    "suggestions",
                    &id,
                    (live, self.gone.contains(&id)),
                    (count, MAX_SUGGESTIONS),
                    "suggestions",
                )?;
                if too_long(&quote, MAX_SUGGESTED) || too_long(&text, MAX_SUGGESTED) {
                    return refuse(&format!("longer than {MAX_SUGGESTED} characters"));
                }
                if text == quote {
                    return refuse("nothing would change");
                }
                edits.insert(format!("rs:{id}:a"), Some(json_str(&anchor.encode())));
                edits.insert(format!("rs:{id}:q"), Some(json_str(&quote)));
                edits.insert(format!("rs:{id}:i"), Some(json_str(&text)));
                edits.insert(format!("rs:{id}:w"), Some(json_str(me)));
                edits.insert(format!("rs:{id}:at"), Some(now.to_string()));
                let stored = Stored {
                    anchor: Some(anchor),
                    quote: Some(quote),
                    text: Some(text),
                    by: me.to_owned(),
                    at: now,
                    ..Stored::default()
                };
                self.items.insert(id, stored);
                Ok(None)
            }
            SuggestionOp::Accept(id) => {
                let c = self.open(&id)?;
                let Some(anchor) = c.anchor else {
                    return refuse("unknown suggestion");
                };
                let acceptance = Acceptance {
                    anchor,
                    quote: c.quote.clone().unwrap_or_default(),
                    text: c.text.clone().unwrap_or_default(),
                    mark: format!("rs:{id}:in:"),
                };
                self.record_acceptance(&id, me, now, edits);
                // Counted as accepted from here on, by this change's own
                // record (written with the text, see `NoteDoc::replace_stretch`).
                self.accepts.entry(id).or_default().push((0, None));
                Ok(Some(acceptance))
            }
            SuggestionOp::Reject(id) => {
                self.open(&id)?;
                edits.insert(format!("rs:{id}:no"), Some(json_str(me)));
                edits.insert(format!("rs:{id}:nt"), Some(now.to_string()));
                if let Some(c) = self.items.get_mut(&id) {
                    me.clone_into(&mut c.rejected_by);
                }
                Ok(None)
            }
            SuggestionOp::Dismiss(id) => {
                let Some(c) = self.items.get(&id) else {
                    return refuse("unknown suggestion");
                };
                if self.state(&id, c) == SuggestionState::Open && c.by != me {
                    return refuse("only its author may take back an open suggestion");
                }
                self.items.remove(&id);
                self.gone.insert(id.clone());
                // The acceptance records hold no words and stay: they tell
                // a copy written twice apart even after this.
                for field in ["a", "q", "i", "w", "at", "no", "nt", "d", "dt"] {
                    edits.insert(format!("rs:{id}:{field}"), None);
                }
                edits.insert(format!("rs:{id}:gone"), Some("true".into()));
                Ok(None)
            }
        }
    }

    /// Suggestion `id`, when it waits for a decision.
    fn open(&self, id: &str) -> Result<&Stored> {
        match self.items.get(id) {
            Some(c) if self.state(id, c) == SuggestionState::Open => Ok(c),
            Some(_) => Err(CoreError::Invalid(
                "suggestions: it was already decided on".into(),
            )),
            None => Err(CoreError::Invalid("suggestions: unknown suggestion".into())),
        }
    }

    /// Records that `me` accepted suggestion `id` at `now`.
    fn record_acceptance(&mut self, id: &str, me: &str, now: i64, edits: &mut Edits) {
        edits.insert(format!("rs:{id}:d"), Some(json_str(me)));
        edits.insert(format!("rs:{id}:dt"), Some(now.to_string()));
        if let Some(c) = self.items.get_mut(id) {
            me.clone_into(&mut c.accepted_by);
        }
    }

    /// The suggestions to place in the text, with their anchors, in no
    /// particular order.
    pub(crate) fn pinned(&self) -> Vec<(&str, Anchor)> {
        self.items
            .iter()
            .filter_map(|(id, c)| Some((id.as_str(), c.anchor?)))
            .collect()
    }

    /// Suggestion `id` as the window shows it, placed at `from..to`
    /// (`place`), names read from `names`; `None` for an unknown id.
    pub(crate) fn shown(
        &self,
        id: &str,
        (from, to, place): (usize, usize, CommentPlace),
        names: &HashMap<String, String>,
        me: &str,
    ) -> Option<NoteSuggestion> {
        let c = self.items.get(id)?;
        let name = |who: &str| names.get(who).cloned().unwrap_or_default();
        let state = self.state(id, c);
        let decided_by = match state {
            SuggestionState::Open => "",
            SuggestionState::Accepted => &c.accepted_by,
            SuggestionState::Rejected => &c.rejected_by,
        };
        Some(NoteSuggestion {
            id: id.to_owned(),
            from,
            to,
            place,
            quote: c.quote.clone().unwrap_or_default(),
            text: c.text.clone().unwrap_or_default(),
            by: c.by.clone(),
            name: name(&c.by),
            at: c.at,
            mine: c.by == me,
            state,
            decided_by: decided_by.to_owned(),
            decided_name: name(decided_by),
            decided_mine: !decided_by.is_empty() && decided_by == me,
        })
    }
}

/// Whether element `key` belongs to the suggestions.
pub(crate) fn is_suggestion_key(key: &str) -> bool {
    key.starts_with("rs:")
}

impl Workspace {
    /// Stores an accepted suggestion in text note `id`: the words swapped
    /// and `edits` (the decision) written as one change, so no device ever
    /// sees one without the other. Only for those who may write the note.
    pub(crate) fn accept_update(
        &mut self,
        id: &str,
        accepted: &Acceptance,
        edits: Edits,
    ) -> Result<Option<Vec<u8>>> {
        self.ensure_writable(id)?;
        let (puts, removes) = split_edits(edits);
        check_json(&puts)?;
        self.doc(id)?.replace_stretch(
            &accepted.anchor,
            &accepted.quote,
            &accepted.text,
            &accepted.mark,
            (&puts, &removes),
        )
    }

    /// Takes back the second copy of words accepted twice at once (see the
    /// module notes) in text note `id`, as one change; nothing to do when
    /// there is none, or for a note we may only read (a device that may
    /// write it does it, and the change reaches us).
    pub(crate) fn drop_double_accepts(&mut self, id: &str) -> Result<()> {
        if self.ensure_kind(id, NoteKind::Doc).is_err() || !self.is_writable(id)? {
            return Ok(());
        }
        let doubles = {
            let doc = self.doc(id)?;
            Suggestions::read(&doc.canvas_elements_where(is_suggestion_key)).doubles()
        };
        if doubles.is_empty() {
            return Ok(());
        }
        let update = self.doc(id)?.drop_runs(&doubles)?;
        self.after_change_kept(id, update)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NoteDoc;
    use crate::keyed::stored;

    /// A note reading `text` on device 5, and a copy of it on device 9.
    fn two_devices(text: &str) -> (NoteDoc, NoteDoc) {
        let a = NoteDoc::load(5, None, &[]).unwrap();
        a.apply_edits(&[crate::TextEdit {
            from: 0,
            to: 0,
            insert: text.into(),
        }])
        .unwrap();
        let b = NoteDoc::load(9, Some(&a.snapshot().unwrap()), &[]).unwrap();
        (a, b)
    }

    /// Device `doc` accepting a suggestion of `text` for `from..to` (UTF-16).
    fn accept_on(doc: &NoteDoc, from: usize, to: usize, quote: &str, text: &str) -> Vec<u8> {
        let (anchor, _) = doc.anchor(&doc.version_token(), from, to).unwrap();
        doc.replace_stretch(&anchor, quote, text, "rs:s1:in:", (&[], &[]))
            .unwrap()
            .unwrap()
    }

    /// The copies `doc` would take back, read from its map.
    fn doubles_of(doc: &NoteDoc) -> Vec<Anchor> {
        Suggestions::read(&doc.canvas_elements_where(is_suggestion_key)).doubles()
    }

    #[test]
    fn both_devices_take_back_the_same_copy_and_agree() {
        let (a, b) = two_devices("Nota: boa.");
        let ua = accept_on(&a, 6, 9, "boa", "ótima ✨");
        let ub = accept_on(&b, 6, 9, "boa", "ótima ✨");
        a.import(&ub).unwrap();
        b.import(&ua).unwrap();
        assert_eq!(a.text(), b.text());
        assert_eq!(a.text().matches("ótima ✨").count(), 2);
        // Each device takes back, by itself, the copy of the higher number.
        assert_eq!(doubles_of(&a), doubles_of(&b));
        let da = a.drop_runs(&doubles_of(&a)).unwrap().unwrap();
        let db = b.drop_runs(&doubles_of(&b)).unwrap().unwrap();
        a.import(&db).unwrap();
        b.import(&da).unwrap();
        assert_eq!(a.text(), "Nota: ótima ✨.");
        assert_eq!(b.text(), a.text());
        // Done twice, it changes nothing.
        assert!(a.drop_runs(&doubles_of(&a)).unwrap().is_none());
    }

    #[test]
    fn taking_a_copy_back_keeps_what_was_typed_inside_it() {
        let (a, b) = two_devices("x");
        let ua = accept_on(&a, 0, 1, "x", "abc");
        let ub = accept_on(&b, 0, 1, "x", "abc");
        a.import(&ub).unwrap();
        // Someone types inside device 9's copy before it is taken back.
        let late = doubles_of(&a)[0];
        let Some(crate::doc::Placing::At(placed)) =
            a.anchored_at(&a.version_token(), &[late]).unwrap().pop()
        else {
            panic!("the copy is in the text");
        };
        let at = placed.from;
        a.apply_edits(&[crate::TextEdit {
            from: at + 1,
            to: at + 1,
            insert: "Z".into(),
        }])
        .unwrap();
        a.drop_runs(&doubles_of(&a)).unwrap();
        b.import(&ua).unwrap();
        assert_eq!(a.text(), "abcZ");
    }

    #[test]
    fn an_acceptance_wins_over_a_refusal_made_at_once() {
        let mut edits = Edits::new();
        let mut s = Suggestions::default();
        let anchor = Anchor {
            first: loro::ID::new(1, 0),
            last: loro::ID::new(1, 2),
        };
        let suggest = SuggestionOp::Suggest {
            id: "s1".into(),
            anchor,
            quote: "abc".into(),
            text: "xyz".into(),
        };
        s.check(suggest, "ana", 3, &mut edits).unwrap();
        s.check(SuggestionOp::Reject("s1".into()), "bia", 4, &mut edits)
            .unwrap();
        let mut both = stored(&edits);
        both.push(("rs:s1:in:7".into(), r#""""#.into()));
        let s = Suggestions::read(&both);
        assert_eq!(s.state("s1", &s.items["s1"]), SuggestionState::Accepted);
        // An id seen only by its acceptance stays taken.
        let only = vec![("rs:s9:in:7".into(), r#""""#.into())];
        let mut s = Suggestions::read(&only);
        let again = SuggestionOp::Suggest {
            id: "s9".into(),
            anchor,
            quote: "abc".into(),
            text: "xyz".into(),
        };
        assert!(s.check(again, "ana", 5, &mut Edits::new()).is_err());
    }
}
