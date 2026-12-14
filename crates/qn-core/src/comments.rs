//! Comments on a text note (phase 17, deliverable 4a): notes pinned to a stretch
//! of a text note, so an advisor and a student can talk about the words
//! themselves, each on their own device.
//!
//! The comments live inside the note they talk about, in the note's
//! element map (the one a code note keeps its language in), so they travel
//! with the note through sync, sealed with the same key, and nobody the
//! note is not shared with (the server included) can read them. One value
//! per field, so two people who comment at once keep both:
//!
//! - `rc:<id>:a`: where a thread is pinned, two character ids
//!   ([`crate::doc::Anchor`]), written once;
//! - `rc:<id>:q`: the words it was pinned to, as they read then, shown
//!   when those words are later deleted;
//! - `rc:<id>:re`: for a reply, the thread it answers (a reply has no pin);
//! - `rc:<id>:t`: what the comment says (its author may change it);
//! - `rc:<id>:w`: who wrote it, as a pseudonymous id of their vault;
//! - `rc:<id>:at`: when it was written, in milliseconds;
//! - `rc:<id>:done`: the thread was settled ("resolvido");
//! - `rc:<id>:gone`: the comment was removed; its id stays taken;
//! - `rn:<author>`: the name an author goes by in this note's comments.
//!
//! The server only ever relays sealed changes, so it cannot tell a comment
//! from a word of the text, and it cannot stop someone the note is shared
//! with as editor from writing the text itself. Who may change which
//! comment (its author edits and removes it) is kept by the app, not by
//! cryptography: a person with the note's key could write anything.
//!
//! Analogy: pencil notes in the margin of a shared manuscript, each one
//! with an arrow drawn to the exact words. Copies of the manuscript travel
//! in a locked envelope, margins included; when a word is crossed out, the
//! arrow still points to where it stood, and the note keeps a copy of what
//! the word said.

use std::collections::{HashMap, HashSet};

use crate::doc::{Anchor, Placing};
use crate::keyed::prelude::*;
use crate::suggestions::{
    Acceptance, NoteSuggestion, SuggestionOp, Suggestions, is_suggestion_key,
};

/// Most comments (threads and replies, removed ones included) one note
/// keeps: every device that syncs the note holds them all.
pub const MAX_COMMENTS: usize = 2000;
/// Longest comment, in characters.
pub const MAX_COMMENT: usize = 4000;
/// Longest stretch of text a thread keeps a copy of, in characters.
pub const MAX_COMMENT_QUOTE: usize = 300;
/// Longest name an author goes by, in characters.
pub const MAX_COMMENTER_NAME: usize = 80;
/// Most changes one save may carry.
pub const MAX_COMMENT_OPS: usize = 16;
/// The latest time a comment may carry, in milliseconds: the last one a
/// JavaScript date can hold, so the window can always show it.
const MAX_COMMENT_TIME: i64 = 8_640_000_000_000_000;

/// One change to a note's comments, as the window sends it. Who writes is
/// never in the change: it is always this vault.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum CommentOp {
    /// Opens a thread on the text `from..to` (UTF-16 offsets into the text
    /// at the version the editor shows, given with the change).
    Comment {
        id: String,
        from: usize,
        to: usize,
        text: String,
        /// The words the editor showed at `from..to`, when it can say: lets
        /// a character that only looks like a forgotten one be kept (see
        /// [`NoteDoc::anchors`](crate::doc::NoteDoc::anchors)).
        #[serde(default)]
        seen: Option<String>,
    },
    /// Answers thread `parent`.
    Reply {
        id: String,
        parent: String,
        text: String,
    },
    /// Rewrites one's own comment.
    Edit { id: String, text: String },
    /// Settles thread `id`, or opens it again.
    Resolve { id: String, done: bool },
    /// Removes one's own comment; a thread goes with its replies.
    Remove { id: String },
    /// The name this vault goes by in the note's comments.
    SetName { name: String },
    /// Proposes `text` in place of the text `from..to` (UTF-16 offsets into
    /// the text at the version the editor shows, as for `Comment`): a
    /// suggested change (see [`crate::suggestions`]).
    Suggest {
        id: String,
        from: usize,
        to: usize,
        text: String,
        #[serde(default)]
        seen: Option<String>,
    },
    /// Accepts suggestion `id`: the text takes its words in the same
    /// change. One per save.
    Accept { id: String },
    /// Turns suggestion `id` down.
    Reject { id: String },
    /// Takes suggestion `id` out of the list (see
    /// [`crate::suggestions`] for who may).
    Dismiss { id: String },
}

/// Where a thread's words stand in the text the editor shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CommentPlace {
    /// The words are there (maybe changed): `from..to` holds them.
    Here,
    /// The words were deleted: `from` is where they stood.
    Gone,
    /// The words came from another device and the editor does not show
    /// them yet; they get a place once it does.
    Later,
    /// The note cannot tell where they were (its history forgotten).
    Lost,
}

/// One comment as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NoteComment {
    pub id: String,
    /// Its author's pseudonymous id.
    pub by: String,
    /// The name its author goes by here; empty when they gave none.
    pub name: String,
    pub text: String,
    /// When it was written, in milliseconds (0 when unknown).
    pub at: i64,
    /// Written by this vault: it may edit and remove it.
    pub mine: bool,
}

/// One thread: the comment pinned to the text, then its replies in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommentThread {
    pub id: String,
    /// The words, as UTF-16 offsets into the text at [`CommentsView::version`].
    pub from: usize,
    pub to: usize,
    pub place: CommentPlace,
    /// The words as they read when the thread was opened.
    pub quote: String,
    pub done: bool,
    /// The thread's own comment first, then the replies.
    pub comments: Vec<NoteComment>,
}

/// A note's comments as the window shows them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommentsView {
    /// The name this vault goes by here.
    pub my_name: String,
    /// The threads in reading order; those without a place last.
    pub threads: Vec<CommentThread>,
    /// The suggested changes, in the same order.
    pub suggestions: Vec<NoteSuggestion>,
    /// The text version the offsets are for: the one the editor shows.
    /// After a change made while the editor showed the newest text, the
    /// version that change made: the same text, which the editor can then
    /// take as its own instead of a version that is now behind.
    pub version: String,
    /// A change was stored, but the comments could not be read back after
    /// it: the lists above are empty, and the window reads them again
    /// instead of showing them (the change is not to be offered again).
    pub unread: bool,
    /// The change accepted a suggestion, so the text changed too: the
    /// editor reads it again (the places above are still in the text it
    /// shows).
    pub text_changed: bool,
}

/// One stored comment, as read from the map.
#[derive(Clone, Debug, Default)]
struct Stored {
    anchor: Option<Anchor>,
    quote: String,
    parent: Option<String>,
    text: String,
    by: String,
    at: i64,
    done: bool,
}

/// A change checked and ready to store: a new thread carries its pin,
/// worked out from the note's text before the check.
enum Checked {
    Comment {
        id: String,
        anchor: Anchor,
        quote: String,
        text: String,
    },
    Other(CommentOp),
}

/// A note's comments, read from its element map.
#[derive(Debug, Default)]
struct Model {
    comments: HashMap<String, Stored>,
    gone: HashSet<String>,
    names: HashMap<String, String>,
    /// Replies whose thread was removed, on another device while they
    /// were written: never shown, and removed at the next change.
    orphans: Vec<String>,
    /// Ids that hold some field but are neither whole nor removed: a
    /// damaged entry, or a reply whose words a read-only copy forgot (see
    /// `Workspace::comment_orphan_keys`). Never shown, but their ids stay
    /// taken, so a new comment never mixes its fields with theirs.
    taken: HashSet<String>,
}

impl Model {
    /// Every `rc:` and `rn:` entry of `elements`; the rest of the map (the
    /// note's cover, its highlights) is not ours and is left alone. A
    /// comment without an author or a text, or with a damaged pin, is left
    /// out, so a damaged entry never keeps the others from showing.
    fn read(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        let mut fields: HashMap<String, Stored> = HashMap::new();
        let mut has_text = HashSet::new();
        for (key, value) in entries(elements) {
            match (key.as_slice(), value) {
                (["rn", who], Value::String(name)) if valid_id(who) => {
                    m.names.insert((*who).to_owned(), name);
                }
                (["rc", id, field], value) if valid_id(id) => {
                    if *field == "gone" {
                        m.gone.insert((*id).to_owned());
                        continue;
                    }
                    let c = fields.entry((*id).to_owned()).or_default();
                    match (*field, value) {
                        ("a", Value::String(s)) => c.anchor = Anchor::decode(&s),
                        ("q", Value::String(s)) => c.quote = s,
                        ("re", Value::String(s)) if valid_id(&s) => c.parent = Some(s),
                        ("t", Value::String(s)) => {
                            c.text = s;
                            has_text.insert((*id).to_owned());
                        }
                        ("w", Value::String(s)) if valid_id(&s) => c.by = s,
                        // A time no date can hold (a damaged entry) is unknown.
                        ("at", Value::Number(n)) => {
                            c.at = n
                                .as_i64()
                                .filter(|t| (0..=MAX_COMMENT_TIME).contains(t))
                                .unwrap_or(0);
                        }
                        ("done", Value::Bool(b)) => c.done = b,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for (id, c) in fields {
            // A thread needs its pin, a reply its thread, both a text and
            // an author: anything else is a half-arrived or damaged entry.
            let whole = !c.by.is_empty()
                && has_text.contains(&id)
                && (c.anchor.is_some() != c.parent.is_some());
            if m.gone.contains(&id) {
                continue;
            }
            if whole {
                m.comments.insert(id, c);
            } else {
                m.taken.insert(id);
            }
        }
        // A reply written while its thread was being removed elsewhere
        // answers nothing that is left: it counts as removed (its id stays
        // taken) until a change writes its removal for good. (A reply to a
        // thread that never arrived whole is only kept out of sight: that
        // thread is damaged, not removed.)
        let orphans: Vec<String> = m
            .comments
            .iter()
            .filter(|(_, c)| c.parent.as_ref().is_some_and(|p| m.gone.contains(p)))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &orphans {
            m.comments.remove(id);
            m.gone.insert(id.clone());
        }
        m.orphans = orphans;
        m
    }

    /// Removes for good the replies whose thread was removed elsewhere
    /// (see [`Model::orphans`]): their words leave the note with the
    /// next change, and with the history when versions are forgotten.
    fn bury_orphans(&mut self, edits: &mut Edits) {
        for orphan in std::mem::take(&mut self.orphans) {
            self.bury(&orphan, edits);
        }
    }

    /// Whether comment `id` is a live thread (not a reply).
    fn is_thread(&self, id: &str) -> bool {
        self.comments.get(id).is_some_and(|c| c.parent.is_none())
    }

    /// Checks `op` from author `me` at time `now` against the comments as
    /// earlier changes left them; when it fits, applies it here and adds
    /// its keys to `edits`.
    fn check(&mut self, op: Checked, me: &str, now: i64, edits: &mut Edits) -> Result<()> {
        let refuse = |why: &str| Err(CoreError::Invalid(format!("comments: {why}")));
        match op {
            Checked::Comment {
                id,
                anchor,
                quote,
                text,
            } => {
                self.check_new(&id, &text)?;
                let quote: String = quote.chars().take(MAX_COMMENT_QUOTE).collect();
                edits.insert(format!("rc:{id}:a"), Some(json_str(&anchor.encode())));
                edits.insert(format!("rc:{id}:q"), Some(json_str(&quote)));
                let thread = Stored {
                    anchor: Some(anchor),
                    quote,
                    text,
                    ..Stored::default()
                };
                self.add(id, thread, me, now, edits);
            }
            Checked::Other(CommentOp::Reply { id, parent, text }) => {
                if !self.is_thread(&parent) {
                    return refuse("unknown thread");
                }
                self.check_new(&id, &text)?;
                edits.insert(format!("rc:{id}:re"), Some(json_str(&parent)));
                let reply = Stored {
                    parent: Some(parent),
                    text,
                    ..Stored::default()
                };
                self.add(id, reply, me, now, edits);
            }
            Checked::Other(CommentOp::Edit { id, text }) => {
                check_text(&text)?;
                let c = self.own(&id, me)?;
                c.text.clone_from(&text);
                edits.insert(format!("rc:{id}:t"), Some(json_str(&text)));
            }
            Checked::Other(CommentOp::Resolve { id, done }) => {
                if !self.is_thread(&id) {
                    return refuse("unknown thread");
                }
                if let Some(c) = self.comments.get_mut(&id) {
                    c.done = done;
                }
                edits.insert(format!("rc:{id}:done"), Some(done.to_string()));
            }
            Checked::Other(CommentOp::Remove { id }) => {
                self.own(&id, me)?;
                // A thread goes with its replies, whoever wrote them: they
                // answer words nobody can point to any longer.
                let mut going = vec![id.clone()];
                going.extend(
                    self.comments
                        .iter()
                        .filter(|(_, c)| c.parent.as_deref() == Some(id.as_str()))
                        .map(|(r, _)| r.clone()),
                );
                for c in going {
                    self.bury(&c, edits);
                }
            }
            Checked::Other(CommentOp::SetName { name }) => {
                check_label("comments", &name, MAX_COMMENTER_NAME, "name")?;
                edits.insert(format!("rn:{me}"), Some(json_str(&name)));
                self.names.insert(me.to_owned(), name);
            }
            // A new thread is checked as `Checked::Comment`, its pin first
            // worked out from the text (see `Workspace::comments_apply`).
            Checked::Other(CommentOp::Comment { .. }) => return refuse("unpinned thread"),
            // Suggestions are checked by their own rules (`Suggestions`).
            Checked::Other(
                CommentOp::Suggest { .. }
                | CommentOp::Accept { .. }
                | CommentOp::Reject { .. }
                | CommentOp::Dismiss { .. },
            ) => return refuse("not a comment"),
        }
        Ok(())
    }

    /// Refuses a new comment whose id is malformed or taken, or that would
    /// pass [`MAX_COMMENTS`], or whose text does not fit. Two devices
    /// writing at once each check against what they have, so together they
    /// may pass the limit by a little; it bounds the work, not an exact
    /// count.
    fn check_new(&self, id: &str, text: &str) -> Result<()> {
        check_text(text)?;
        let count = self.comments.len() + self.gone.len() + self.taken.len();
        let live = self.comments.contains_key(id) || self.taken.contains(id);
        check_new_item(
            "comments",
            id,
            (live, self.gone.contains(id)),
            (count, MAX_COMMENTS),
            "comments",
        )
    }

    /// Stores new comment `c` (a thread or a reply, its own fields already
    /// in `edits`) as written by `me` at `now`, with the fields every new
    /// comment writes: text, author and time.
    fn add(&mut self, id: String, mut c: Stored, me: &str, now: i64, edits: &mut Edits) {
        edits.insert(format!("rc:{id}:t"), Some(json_str(&c.text)));
        edits.insert(format!("rc:{id}:w"), Some(json_str(me)));
        edits.insert(format!("rc:{id}:at"), Some(now.to_string()));
        me.clone_into(&mut c.by);
        c.at = now;
        self.comments.insert(id, c);
    }

    /// Removes comment `id` for good: every field is cleared, so its words
    /// leave the note, and a mark keeps its id taken.
    fn bury(&mut self, id: &str, edits: &mut Edits) {
        self.comments.remove(id);
        self.gone.insert(id.to_owned());
        for field in FIELDS {
            edits.insert(format!("rc:{id}:{field}"), None);
        }
        edits.insert(format!("rc:{id}:gone"), Some("true".into()));
    }

    /// Comment `id`, when `me` wrote it.
    fn own(&mut self, id: &str, me: &str) -> Result<&mut Stored> {
        match self.comments.get_mut(id) {
            Some(c) if c.by == me => Ok(c),
            Some(_) => Err(CoreError::Invalid(
                "comments: only its author may change a comment".into(),
            )),
            None => Err(CoreError::Invalid("comments: unknown comment".into())),
        }
    }

    /// One comment as the window shows it.
    fn shown(&self, id: &str, c: &Stored, me: &str) -> NoteComment {
        NoteComment {
            id: id.to_owned(),
            by: c.by.clone(),
            name: self.names.get(&c.by).cloned().unwrap_or_default(),
            text: c.text.clone(),
            at: c.at,
            mine: c.by == me,
        }
    }
}

/// Refuses an empty comment, or one longer than [`MAX_COMMENT`].
fn check_text(text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(CoreError::Invalid("comments: empty comment".into()));
    }
    if too_long(text, MAX_COMMENT) {
        return Err(CoreError::Invalid(format!(
            "comments: comment longer than {MAX_COMMENT} characters"
        )));
    }
    Ok(())
}

/// The fields a comment is stored in (`rc:<id>:<field>`), its removal
/// mark `gone` aside.
const FIELDS: [&str; 7] = ["a", "q", "re", "t", "w", "at", "done"];

/// The keys of `doc`'s `elements` map holding the words of replies whose
/// thread was removed elsewhere (see `Model::orphans`): every field but
/// `re`, the link to that thread, which holds no words and keeps the
/// reply's id taken (`Model::taken`). A read-only copy forgets these in
/// its own history (`Workspace::comment_orphan_keys`), and a history from
/// elsewhere that still holds them merges with it all the same (see
/// `scrub_merge::import_scrubbed`).
pub(crate) fn orphan_reply_keys(doc: &loro::LoroDoc) -> HashSet<String> {
    orphan_keys_in(&crate::doc::elements_where(doc, is_comment_key))
}

/// [`orphan_reply_keys`] for the comment entries `elements` of a note.
fn orphan_keys_in(elements: &[(String, String)]) -> HashSet<String> {
    Model::read(elements)
        .orphans
        .iter()
        .flat_map(|o| {
            FIELDS
                .iter()
                .filter(|f| **f != "re")
                .map(move |f| format!("rc:{o}:{f}"))
        })
        .collect()
}

/// Whether element `key` belongs to the comments.
fn is_comment_key(key: &str) -> bool {
    key.starts_with("rc:") || key.starts_with("rn:")
}

/// Whether element `key` belongs to the comments or the suggestions, read
/// together (they share the names).
fn is_review_key(key: &str) -> bool {
    is_comment_key(key) || is_suggestion_key(key)
}

/// Where a pin falls, as the window shows it: the words' offsets and
/// whether they are there.
fn spot(placing: Placing) -> (usize, usize, CommentPlace) {
    match placing {
        Placing::At(a) if a.gone => (a.from, a.from, CommentPlace::Gone),
        Placing::At(a) => (a.from, a.to, CommentPlace::Here),
        Placing::Later => (0, 0, CommentPlace::Later),
        Placing::Unknown => (0, 0, CommentPlace::Lost),
    }
}

/// The order the panel lists pinned items in: by where their words
/// stand, those without a place last, the id breaking ties.
fn reading_order(
    place: CommentPlace,
    from: usize,
    to: usize,
    id: &str,
) -> (bool, usize, usize, &str) {
    let unplaced = matches!(place, CommentPlace::Later | CommentPlace::Lost);
    (unplaced, from, to, id)
}

impl Workspace {
    /// This vault's author id in comments and suggestions, the same in
    /// every note.
    fn author(&self) -> String {
        self.pseudonym(b"qn/review/author")
    }

    /// Text note `id`'s comments, each thread placed in the text as it was
    /// at version `at`, the one the editor shows (so the offsets match its
    /// text even while another device's change is on its way in).
    pub fn comments_read(&mut self, id: &str, at: &str) -> Result<CommentsView> {
        self.ensure_kind(id, NoteKind::Doc)?;
        let me = self.author();
        let doc = self.doc(id)?;
        let elements = doc.canvas_elements_where(is_review_key);
        let model = Model::read(&elements);
        let suggestions = Suggestions::read(&elements);
        // Each thread's replies, gathered in one pass over the comments.
        let mut replies: HashMap<&str, Vec<(&String, &Stored)>> = HashMap::new();
        for (rid, r) in &model.comments {
            if let Some(parent) = &r.parent {
                replies.entry(parent.as_str()).or_default().push((rid, r));
            }
        }
        let pinned: Vec<(&String, &Stored, Anchor)> = model
            .comments
            .iter()
            .filter_map(|(tid, c)| Some((tid, c, c.anchor?)))
            .collect();
        let suggested = suggestions.pinned();
        // Threads and suggestions placed together: one copy of the note
        // at the editor's version for all.
        let anchors: Vec<Anchor> = pinned
            .iter()
            .map(|(_, _, a)| *a)
            .chain(suggested.iter().map(|(_, a)| *a))
            .collect();
        let mut places = doc.anchored_at(at, &anchors)?.into_iter();
        let mut threads: Vec<CommentThread> = pinned
            .into_iter()
            .zip(places.by_ref())
            .map(|((tid, c, _), placing)| {
                let (from, to, place) = spot(placing);
                let mut answers = replies.remove(tid.as_str()).unwrap_or_default();
                answers.sort_by(|a, b| (a.1.at, a.0).cmp(&(b.1.at, b.0)));
                let mut comments = vec![model.shown(tid, c, &me)];
                comments.extend(answers.into_iter().map(|(r, s)| model.shown(r, s, &me)));
                CommentThread {
                    id: tid.clone(),
                    from,
                    to,
                    place,
                    quote: c.quote.clone(),
                    done: c.done,
                    comments,
                }
            })
            .collect();
        threads.sort_by(|a, b| {
            reading_order(a.place, a.from, a.to, &a.id)
                .cmp(&reading_order(b.place, b.from, b.to, &b.id))
        });
        let mut suggestions: Vec<NoteSuggestion> = suggested
            .into_iter()
            .zip(places)
            .filter_map(|((sid, _), placing)| {
                suggestions.shown(sid, spot(placing), &model.names, &me)
            })
            .collect();
        suggestions.sort_by(|a, b| {
            reading_order(a.place, a.from, a.to, &a.id)
                .cmp(&reading_order(b.place, b.from, b.to, &b.id))
        });
        Ok(CommentsView {
            my_name: model.names.get(&me).cloned().unwrap_or_default(),
            threads,
            suggestions,
            version: at.to_owned(),
            unread: false,
            text_changed: false,
        })
    }

    /// Checks `ops` in order against text note `id`'s comments and saves
    /// them all as one change, or none of them. Every comment is this
    /// vault's own; only its author edits or removes one.
    /// `at` is the version the editor shows: a new thread's offsets are
    /// read in it, and the comments come back placed in it.
    pub fn comments_apply(
        &mut self,
        id: &str,
        ops: Vec<CommentOp>,
        at: &str,
    ) -> Result<CommentsView> {
        self.ensure_kind(id, NoteKind::Doc)?;
        if ops.len() > MAX_COMMENT_OPS {
            return Err(CoreError::Invalid(
                "comments: too many changes at once".into(),
            ));
        }
        let me = self.author();
        let now = crate::now_ms();
        let doc = self.doc(id)?;
        let current = doc.is_current(at)?;
        let elements = doc.canvas_elements_where(is_review_key);
        let mut model = Model::read(&elements);
        let mut suggestions = Suggestions::read(&elements);
        let mut edits = Edits::new();
        model.bury_orphans(&mut edits);
        // Every new thread's and suggestion's words, read in the editor's
        // text at once.
        let stretches: Vec<(usize, usize, Option<&str>)> = ops
            .iter()
            .filter_map(|op| match op {
                CommentOp::Comment { from, to, seen, .. }
                | CommentOp::Suggest { from, to, seen, .. } => Some((*from, *to, seen.as_deref())),
                _ => None,
            })
            .collect();
        let mut pins = doc.anchors(at, &stretches)?.into_iter();
        let mut pin = || {
            pins.next()
                .ok_or_else(|| CoreError::Invalid("comments: unpinned words".into()))
        };
        let mut acceptance: Option<Acceptance> = None;
        for op in ops {
            let suggestion = match op {
                CommentOp::Comment { id, text, .. } => {
                    let (anchor, quote) = pin()?;
                    let thread = Checked::Comment {
                        id,
                        anchor,
                        quote,
                        text,
                    };
                    model.check(thread, &me, now, &mut edits)?;
                    continue;
                }
                CommentOp::Suggest { id, text, .. } => {
                    let (anchor, quote) = pin()?;
                    let text = crate::doc::plain_breaks(&text).into_owned();
                    SuggestionOp::Suggest {
                        id,
                        anchor,
                        quote,
                        text,
                    }
                }
                CommentOp::Accept { id } => SuggestionOp::Accept(id),
                CommentOp::Reject { id } => SuggestionOp::Reject(id),
                CommentOp::Dismiss { id } => SuggestionOp::Dismiss(id),
                other => {
                    model.check(Checked::Other(other), &me, now, &mut edits)?;
                    continue;
                }
            };
            if let Some(accepted) = suggestions.check(suggestion, &me, now, &mut edits)? {
                if acceptance.is_some() {
                    return Err(CoreError::Invalid(
                        "suggestions: one acceptance per change".into(),
                    ));
                }
                acceptance = Some(accepted);
            }
        }
        let text_changed = acceptance.is_some();
        let update = match acceptance {
            Some(accepted) => self.accept_update(id, &accepted, edits)?,
            None => self.edits_update(id, edits)?,
        };
        // Once stored, the change counts as done: a title that could not be
        // remade stays owed, and a reading back that fails is reported as
        // unread, never as a refused change the window would send again.
        self.after_change_kept(id, update)?;
        // The editor showed the newest text: this change touched only the
        // comments, so the version it made has that same text, and reading
        // there needs no copy of the note at an older version. An accepted
        // suggestion changed the text: read in the one the editor shows.
        let shown = match self.doc(id) {
            Ok(doc) if current && !text_changed => doc.version_token(),
            _ => at.to_owned(),
        };
        let read = self.comments_read(id, &shown);
        #[cfg(test)]
        let read = if std::mem::take(&mut self.fail_kept_reread) {
            Err(CoreError::Invalid("a store hiccup".into()))
        } else {
            read
        };
        let mut view = read.unwrap_or_else(|_| CommentsView {
            my_name: String::new(),
            threads: Vec::new(),
            suggestions: Vec::new(),
            version: shown,
            unread: true,
            text_changed: false,
        });
        view.text_changed = text_changed;
        Ok(view)
    }

    /// Writes for good the removal of the replies whose thread another
    /// device removed (see `Model::orphans`), so that "Forget earlier
    /// versions", which forgets only what the note no longer holds, takes
    /// their words too. Nothing to do for a note that is not a text note,
    /// or that we may only read (the owner's devices write it there).
    pub(crate) fn bury_comment_orphans(&mut self, id: &str) -> Result<()> {
        if self.ensure_kind(id, NoteKind::Doc).is_err() || self.ensure_writable(id).is_err() {
            return Ok(());
        }
        let mut model = Model::read(&self.doc(id)?.canvas_elements_where(is_comment_key));
        let mut edits = Edits::new();
        model.bury_orphans(&mut edits);
        if edits.is_empty() {
            return Ok(());
        }
        let update = self.edits_update(id, edits)?;
        self.after_change_kept(id, update)?;
        Ok(())
    }

    /// The keys holding the replies whose thread was removed elsewhere
    /// (see `Model::orphans`), in text note `id`. A note we may only read
    /// cannot write their removal ([`Workspace::bury_comment_orphans`]),
    /// so its scrub forgets their words in this copy instead (see
    /// `Workspace::scrub_note_history`): they were never shown, and nothing
    /// is sent. The link to the removed thread (`re`, no words) is kept, so
    /// the reply's id stays taken (`Model::taken`) should this copy be
    /// allowed to write later. Empty for any other kind of note.
    pub(crate) fn comment_orphan_keys(&mut self, id: &str) -> Result<HashSet<String>> {
        if self.ensure_kind(id, NoteKind::Doc).is_err() {
            return Ok(HashSet::new());
        }
        Ok(orphan_keys_in(
            &self.doc(id)?.canvas_elements_where(is_comment_key),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyed::stored;
    use loro::ID;

    /// A pin on characters 0..3 of peer 1.
    fn pin() -> Anchor {
        Anchor {
            first: ID::new(1, 0),
            last: ID::new(1, 3),
        }
    }

    /// `ops` (threads pinned with [`pin`]) checked from nothing by `me`.
    fn built(me: &str, ops: Vec<CommentOp>) -> Result<(Model, Edits)> {
        let mut m = Model::default();
        let mut edits = Edits::new();
        for op in ops {
            let op = match op {
                CommentOp::Comment { id, text, .. } => Checked::Comment {
                    id,
                    anchor: pin(),
                    quote: "o gato".into(),
                    text,
                },
                other => Checked::Other(other),
            };
            m.check(op, me, 7, &mut edits)?;
        }
        Ok((m, edits))
    }

    /// A new thread `id` saying `text` (its pin comes from [`built`]).
    fn comment(id: &str, text: &str) -> CommentOp {
        CommentOp::Comment {
            seen: None,
            id: id.into(),
            from: 0,
            to: 1,
            text: text.into(),
        }
    }

    /// Reply `id` to thread `parent`, saying `text`.
    fn reply(id: &str, parent: &str, text: &str) -> CommentOp {
        CommentOp::Reply {
            id: id.into(),
            parent: parent.into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_thread_and_its_reply_are_stored_and_read_back() {
        let (_, edits) = built(
            "ana",
            vec![
                comment("c1", "Cite a fonte."),
                reply("c2", "c1", "Feito."),
                CommentOp::Resolve {
                    id: "c1".into(),
                    done: true,
                },
                CommentOp::SetName {
                    name: "Profa. Ana".into(),
                },
            ],
        )
        .unwrap();
        let m = Model::read(&stored(&edits));
        let c1 = &m.comments["c1"];
        assert_eq!(
            (
                c1.anchor,
                c1.quote.as_str(),
                c1.text.as_str(),
                c1.done,
                c1.at
            ),
            (Some(pin()), "o gato", "Cite a fonte.", true, 7)
        );
        assert_eq!(m.comments["c2"].parent.as_deref(), Some("c1"));
        assert_eq!(m.names["ana"], "Profa. Ana");
        // Nothing of the note's own map is read as a comment.
        assert!(edits.keys().all(|k| is_comment_key(k)));
        assert!(!is_comment_key("quark-cover") && !is_comment_key("highlight/x"));
    }

    #[test]
    fn a_reply_to_a_thread_removed_elsewhere_counts_as_removed() {
        // Bia answers on her device while Ana, on hers, removes the thread.
        let (_, answered) = built(
            "ana",
            vec![comment("c1", "Revise."), reply("c2", "c1", "Revisei.")],
        )
        .unwrap();
        let (mut ana, _) = built("ana", vec![comment("c1", "Revise.")]).unwrap();
        let mut removed = Edits::new();
        let remove = Checked::Other(CommentOp::Remove { id: "c1".into() });
        ana.check(remove, "ana", 8, &mut removed).unwrap();
        let mut merged = answered;
        merged.extend(removed);
        let mut m = Model::read(&stored(&merged));
        assert!(m.comments.is_empty());
        assert_eq!(m.orphans, vec!["c2".to_owned()]);
        // Its id stays taken, and the next change clears its words.
        assert!(m.check_new("c2", "de novo").is_err());
        let mut edits = Edits::new();
        m.bury_orphans(&mut edits);
        merged.extend(edits);
        let after = stored(&merged);
        assert!(after.iter().all(|(k, _)| !k.starts_with("rc:c2:t")));
        assert!(Model::read(&after).orphans.is_empty());
    }

    #[test]
    fn only_the_author_edits_or_removes_a_comment() {
        let (mut m, _) = built("ana", vec![comment("c1", "Revise.")]).unwrap();
        let mut edits = Edits::new();
        let edit = |text: &str| {
            Checked::Other(CommentOp::Edit {
                id: "c1".into(),
                text: text.into(),
            })
        };
        assert!(m.check(edit("Outro"), "bia", 8, &mut edits).is_err());
        let remove = || Checked::Other(CommentOp::Remove { id: "c1".into() });
        assert!(m.check(remove(), "bia", 8, &mut edits).is_err());
        assert!(edits.is_empty());
        // Anyone settles a thread; its author changes and removes it.
        let settle = Checked::Other(CommentOp::Resolve {
            id: "c1".into(),
            done: true,
        });
        m.check(settle, "bia", 8, &mut edits).unwrap();
        m.check(edit("Revise o método."), "ana", 8, &mut edits)
            .unwrap();
        assert_eq!(m.comments["c1"].text, "Revise o método.");
        m.check(remove(), "ana", 8, &mut edits).unwrap();
        assert!(m.comments.is_empty());
    }

    #[test]
    fn removing_a_thread_takes_its_replies_and_keeps_the_ids_taken() {
        let (mut m, mut edits) = built(
            "ana",
            vec![
                comment("c1", "a"),
                comment("c3", "c"),
                reply("c2", "c1", "b"),
            ],
        )
        .unwrap();
        m.check(
            Checked::Other(CommentOp::Remove { id: "c1".into() }),
            "ana",
            8,
            &mut edits,
        )
        .unwrap();
        let again = Model::read(&stored(&edits));
        assert_eq!(again.comments.keys().collect::<Vec<_>>(), ["c3"]);
        assert!(again.gone.contains("c1") && again.gone.contains("c2"));
        // A removed id is never used again, by a thread or a reply.
        assert!(built("ana", vec![comment("c1", "x"), comment("c1", "y")]).is_err());
        let mut m = again;
        let mut e = Edits::new();
        assert!(
            m.check(Checked::Other(reply("c2", "c3", "x")), "ana", 9, &mut e)
                .is_err()
        );
    }

    #[test]
    fn bad_comments_are_refused() {
        for ops in [
            vec![comment("c1", "   ")],
            vec![comment("c1", &"x".repeat(MAX_COMMENT + 1))],
            vec![comment("C1", "maiúscula no id")],
            vec![reply("c2", "nada", "sem fio")],
            vec![
                comment("c1", "a"),
                reply("c2", "c1", "b"),
                reply("c3", "c2", "resposta a resposta"),
            ],
            vec![CommentOp::SetName {
                name: "a\nb".into(),
            }],
            vec![CommentOp::Resolve {
                id: "c9".into(),
                done: true,
            }],
            // A thread must come with its pin worked out from the text.
            vec![],
        ] {
            if ops.is_empty() {
                let mut m = Model::default();
                let raw = Checked::Other(comment("c1", "a"));
                assert!(m.check(raw, "ana", 1, &mut Edits::new()).is_err());
            } else {
                assert!(built("ana", ops.clone()).is_err(), "{ops:?}");
            }
        }
        // The longest comment passes.
        assert!(built("ana", vec![comment("c1", &"é".repeat(MAX_COMMENT))]).is_ok());
    }

    #[test]
    fn damaged_or_half_arrived_entries_are_left_out() {
        let m = Model::read(&crate::keyed::elements(&[
            // A thread with a damaged pin, and one without an author.
            ("rc:c1:a", r#""não é pino""#),
            ("rc:c1:t", r#""a""#),
            ("rc:c1:w", r#""ana""#),
            ("rc:c2:a", r#""1.0-1.3""#),
            ("rc:c2:t", r#""b""#),
            // A whole one, and a reply to a thread that is not there.
            ("rc:c3:a", r#""1.0-1.3""#),
            ("rc:c3:t", r#""c""#),
            ("rc:c3:w", r#""ana""#),
            ("rc:c4:re", r#""c9""#),
            ("rc:c4:t", r#""d""#),
            ("rc:c4:w", r#""bia""#),
            // A removed comment whose fields arrived late.
            ("rc:c5:gone", "true"),
            ("rc:c5:a", r#""1.0-1.3""#),
            ("rc:c5:t", r#""e""#),
            ("rc:c5:w", r#""ana""#),
        ]));
        let mut ids: Vec<&String> = m.comments.keys().collect();
        ids.sort();
        // c4 is kept as data but shows only under its thread, which is
        // not there (see `comments_read`).
        assert_eq!(ids, ["c3", "c4"]);
        assert!(m.gone.contains("c5"));
    }

    #[test]
    fn too_many_comments_are_refused() {
        let mut m = Model::default();
        for i in 0..MAX_COMMENTS {
            m.gone.insert(format!("g{i}"));
        }
        assert!(
            m.check(
                Checked::Comment {
                    id: "c1".into(),
                    anchor: pin(),
                    quote: String::new(),
                    text: "a".into(),
                },
                "ana",
                1,
                &mut Edits::new()
            )
            .is_err()
        );
    }

    /// A vault with a text note of `words` numbered words.
    fn vault_with(words: usize) -> (tempfile::TempDir, Workspace, String) {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(
            dir.path(),
            "senha-de-teste-longa",
            qn_crypto::KdfParams::insecure_fast(),
        )
        .unwrap();
        let id = ws.create_note(None, NoteKind::Doc).unwrap().id;
        let text: Vec<String> = (0..words).map(|i| format!("p{i:04}")).collect();
        ws.set_note_text(&id, &text.join(" ")).unwrap();
        (dir, ws, id)
    }

    /// Comments `text` on the note's first word as thread `c1`, at the
    /// version shown now, and returns that version.
    fn comment_first_word(ws: &mut Workspace, id: &str, text: &str) -> String {
        let at = ws.doc(id).unwrap().version_token();
        let ops = vec![CommentOp::Comment {
            seen: None,
            id: "c1".into(),
            from: 0,
            to: 5,
            text: text.into(),
        }];
        ws.comments_apply(id, ops, &at).unwrap();
        at
    }

    #[test]
    fn a_removed_comment_leaves_the_history_when_versions_are_forgotten() {
        let (_d, mut ws, id) = vault_with(3);
        let at = comment_first_word(&mut ws, &id, "COMENTARIOSECRETO");
        let stored = crate::history::tests::stored_history;
        ws.comments_apply(&id, vec![CommentOp::Remove { id: "c1".into() }], &at)
            .unwrap();
        assert!(stored(&ws, &id).contains("COMENTARIOSECRETO"));
        ws.forget_note_versions(&id).unwrap();
        assert!(!stored(&ws, &id).contains("COMENTARIOSECRETO"));
        let at = ws.doc(&id).unwrap().version_token();
        assert!(ws.comments_read(&id, &at).unwrap().threads.is_empty());
    }

    /// A note whose thread `c1` was removed while Bia's reply `c2`
    /// (`RESPOSTASECRETA`) to it was on its way: the merge holds the
    /// reply, out of sight, its words kept.
    fn crossed_reply() -> (tempfile::TempDir, Workspace, String) {
        let (d, mut ws, id) = vault_with(3);
        comment_first_word(&mut ws, &id, "Revise.");
        let mut crossed = Edits::new();
        crossed.insert("rc:c2:re".into(), Some(json_str("c1")));
        crossed.insert("rc:c2:t".into(), Some(json_str("RESPOSTASECRETA")));
        crossed.insert("rc:c2:w".into(), Some(json_str("bia")));
        crossed.insert("rc:c2:at".into(), Some("8".into()));
        Model::default().bury("c1", &mut crossed);
        let update = ws.edits_update(&id, crossed).unwrap();
        ws.after_change(&id, update).unwrap();
        assert!(crate::history::tests::stored_history(&ws, &id).contains("RESPOSTASECRETA"));
        let at = ws.doc(&id).unwrap().version_token();
        assert!(ws.comments_read(&id, &at).unwrap().threads.is_empty());
        (d, ws, id)
    }

    #[test]
    fn a_reply_left_by_a_thread_removed_elsewhere_is_forgotten_too() {
        let (_d, mut ws, id) = crossed_reply();
        let stored = crate::history::tests::stored_history;
        // Forgetting earlier versions removes it for good first.
        ws.forget_note_versions(&id).unwrap();
        assert!(!stored(&ws, &id).contains("RESPOSTASECRETA"));
        let elements = ws.doc(&id).unwrap().canvas_elements_where(is_comment_key);
        assert!(Model::read(&elements).orphans.is_empty());
    }

    #[test]
    fn a_note_we_may_only_read_forgets_such_a_reply_without_writing() {
        let (_d, mut ws, id) = crossed_reply();
        ws.store.set_note_owner(&id, &[7; 16]).unwrap();
        ws.store.set_shared_role(&id, "reader").unwrap();
        let before = ws.doc(&id).unwrap().version();
        let text = ws.doc(&id).unwrap().text();
        ws.forget_note_versions(&id).unwrap();
        // Its words left this copy, and no change was made to send.
        assert!(!crate::history::tests::stored_history(&ws, &id).contains("RESPOSTASECRETA"));
        assert_eq!(ws.doc(&id).unwrap().version(), before);
        assert_eq!(ws.doc(&id).unwrap().text(), text);
        let at = ws.doc(&id).unwrap().version_token();
        assert!(ws.comments_read(&id, &at).unwrap().threads.is_empty());
        // Allowed to write later, this copy still holds the reply's id as
        // taken: a new comment cannot reuse it, as a thread or as a reply.
        ws.store.set_shared_role(&id, "editor").unwrap();
        let used = |r: Result<CommentsView>| matches!(&r, Err(CoreError::Invalid(why)) if why.contains("already used"));
        let thread = |id: &str| CommentOp::Comment {
            seen: None,
            id: id.into(),
            from: 0,
            to: 5,
            text: "nova".into(),
        };
        assert!(used(ws.comments_apply(&id, vec![thread("c2")], &at)));
        ws.comments_apply(&id, vec![thread("c3")], &at).unwrap();
        let at = ws.doc(&id).unwrap().version_token();
        assert!(used(ws.comments_apply(
            &id,
            vec![reply("c2", "c3", "oi")],
            &at
        )));
        assert!(!crate::history::tests::stored_history(&ws, &id).contains("RESPOSTASECRETA"));
    }

    #[test]
    fn a_reader_that_forgot_such_a_reply_still_takes_the_owners_fold() {
        let (_d, mut ws, id) = crossed_reply();
        // The owner's copy: the same history, the reply still in it (its
        // thread's removal not written for good there yet), then an edit.
        let all = ws.doc(&id).unwrap().export_all().unwrap();
        let owner = crate::doc::NoteDoc::load(11, None, &[all]).unwrap();
        let edit = crate::TextEdit {
            from: 0,
            to: 0,
            insert: "Novo ".into(),
        };
        owner.apply_edits(&[edit]).unwrap();
        let fold = owner.export_all().unwrap();
        ws.store.set_note_owner(&id, &[7; 16]).unwrap();
        ws.store.set_shared_role(&id, "reader").unwrap();
        ws.forget_note_versions(&id).unwrap();
        // The reader's copy forgot the reply while it still wins its
        // fields: the owner's history merges all the same, the new edit
        // arrives and the reply's words do not come back.
        let doc = ws.doc(&id).unwrap();
        doc.import(&fold).unwrap();
        assert!(doc.text().starts_with("Novo "), "{}", doc.text());
        assert!(!doc.history_json().contains("RESPOSTASECRETA"));
    }

    #[test]
    fn forgotten_words_of_an_older_version_cannot_be_commented() {
        let (_d, mut ws, id) = vault_with(3);
        let old = ws.doc(&id).unwrap().version_token();
        let cut = crate::TextEdit {
            from: 6,
            to: 11,
            insert: String::new(),
        };
        ws.edit_note(&id, &[cut]).unwrap();
        ws.forget_note_versions(&id).unwrap();
        // The editor still shows the old text: "p0001" is a blank in the
        // note's past now, which must not be kept as the quote.
        let on = |from, to| CommentOp::Comment {
            seen: None,
            id: format!("c{from}"),
            from,
            to,
            text: "veja".into(),
        };
        let refused = ws.comments_apply(&id, vec![on(6, 11)], &old);
        assert!(
            matches!(&refused, Err(CoreError::Invalid(why)) if why.contains("forgotten")),
            "{refused:?}"
        );
        // The editor saying it showed the real words changes nothing.
        let mut saw = on(6, 11);
        if let CommentOp::Comment { seen, .. } = &mut saw {
            *seen = Some("p0001".into());
        }
        assert!(ws.comments_apply(&id, vec![saw], &old).is_err());
        // Words still there are commented as before, quoted as they read.
        let v = ws.comments_apply(&id, vec![on(0, 5)], &old).unwrap();
        assert_eq!(v.threads[0].quote, "p0000");
    }

    #[test]
    fn windows_line_breaks_are_stored_as_one_so_comments_land_on_their_words() {
        let (_d, mut ws, id) = vault_with(0);
        // A body written whole, as the Assistant and imports do, with
        // Windows breaks: the editor counts each as one character.
        ws.set_note_text(&id, "aa\r\nbb\r\ncc target\rfim").unwrap();
        let shown = "aa\nbb\ncc target\nfim";
        let read = ws.read_note(&id).unwrap();
        assert_eq!(read.body, shown);
        let from = shown.find("target").unwrap();
        let v = ws
            .comments_apply(
                &id,
                vec![CommentOp::Comment {
                    id: "c1".into(),
                    from,
                    to: from + 6,
                    text: "fonte?".into(),
                    seen: Some("target".into()),
                }],
                &read.version,
            )
            .unwrap();
        let t = &v.threads[0];
        assert_eq!((t.from, t.to, t.quote.as_str()), (from, from + 6, "target"));
        // An edit typed with a break is stored the same way.
        let edit = crate::TextEdit {
            from: 0,
            to: 0,
            insert: "x\r\n".into(),
        };
        ws.edit_note(&id, &[edit]).unwrap();
        assert_eq!(ws.read_note(&id).unwrap().body, format!("x\n{shown}"));
    }

    #[test]
    fn a_body_stored_with_windows_breaks_is_set_right_when_opened() {
        let (_d, mut ws, id) = vault_with(0);
        // As a device from before this rule left it.
        let old = loro::LoroDoc::new();
        old.set_peer_id(99).unwrap();
        old.get_text("body").insert(0, "um\r\ndois alvo").unwrap();
        ws.doc(&id)
            .unwrap()
            .import(&old.export(loro::ExportMode::all_updates()).unwrap())
            .unwrap();
        assert!(ws.doc(&id).unwrap().text().contains('\r'));
        let read = ws.read_note(&id).unwrap();
        assert_eq!(read.body, "um\ndois alvo");
        assert_eq!(ws.doc(&id).unwrap().text(), "um\ndois alvo");
        let v = ws.comments_read(&id, &read.version).unwrap();
        assert!(v.threads.is_empty());
    }

    #[test]
    fn a_real_replacement_character_deleted_since_can_be_commented() {
        let (_d, mut ws, id) = vault_with(0);
        ws.set_note_text(&id, "A\u{FFFD}B resto").unwrap();
        let old = ws.doc(&id).unwrap().version_token();
        let cut = crate::TextEdit {
            from: 1,
            to: 2,
            insert: String::new(),
        };
        ws.edit_note(&id, &[cut]).unwrap();
        let on = |seen: Option<&str>| CommentOp::Comment {
            id: "c1".into(),
            from: 0,
            to: 3,
            text: "veja".into(),
            seen: seen.map(Into::into),
        };
        // Not told what the editor showed, the note cannot tell it from a
        // forgotten word and refuses, to be read again.
        assert!(ws.comments_apply(&id, vec![on(None)], &old).is_err());
        // Told, it keeps the character as written.
        let v = ws
            .comments_apply(&id, vec![on(Some("A\u{FFFD}B"))], &old)
            .unwrap();
        assert_eq!(v.threads[0].quote, "A\u{FFFD}B");
    }

    #[test]
    fn a_stored_comment_is_never_reported_as_refused() {
        let (_d, mut ws, id) = vault_with(3);
        let on = |id: &str| {
            vec![CommentOp::Comment {
                seen: None,
                id: id.into(),
                from: 0,
                to: 5,
                text: "veja".into(),
            }]
        };
        // The note's title cannot be remade: it stays owed, the comment
        // is stored.
        ws.fail_summarize = true;
        let at = ws.doc(&id).unwrap().version_token();
        let v = ws.comments_apply(&id, on("c1"), &at).unwrap();
        assert!(!v.unread);
        assert_eq!(v.threads.len(), 1);
        // The comments cannot be read back after the change: it is still
        // stored, and the window is told to read them again.
        let at = ws.doc(&id).unwrap().version_token();
        ws.fail_kept_reread = true;
        let v = ws.comments_apply(&id, on("c2"), &at).unwrap();
        assert!(v.unread && v.threads.is_empty());
        let at = ws.doc(&id).unwrap().version_token();
        assert_eq!(ws.comments_read(&id, &at).unwrap().threads.len(), 2);
    }

    #[test]
    fn a_time_no_date_can_hold_reads_as_unknown() {
        let (_, mut edits) =
            built("ana", vec![comment("c1", "Veja."), comment("c2", "Ok.")]).unwrap();
        edits.insert("rc:c1:at".into(), Some("9000000000000000000".into()));
        edits.insert("rc:c2:at".into(), Some("-5".into()));
        let m = Model::read(&stored(&edits));
        assert_eq!((m.comments["c1"].at, m.comments["c2"].at), (0, 0));
    }

    #[test]
    fn the_first_reading_of_many_deleted_threads_grows_with_their_number() {
        // Read on a note just loaded, so nothing was looked up before.
        let first_read = |n: usize| {
            let (_d, mut ws, id) = threads_on_deleted_words(n);
            ws.docs.remove(&id);
            let at = ws.doc(&id).unwrap().version_token();
            let v = ws.comments_read(&id, &at).unwrap();
            assert_eq!(v.threads.len(), n);
            ws.doc(&id).unwrap().history_passes()
        };
        // Each pass costs about the whole history, which grows with the
        // threads: the number of passes must not grow too, or the first
        // reading costs the square (one look into the past per pin took
        // two passes per thread). Counted, not timed, so a slow runner
        // never fails it and a real regression always does.
        let (small, large) = (first_read(200), first_read(800));
        assert!(large <= small, "{small} passes, then {large}");
        assert!(large * 50 < 800, "{large} passes for 800 threads");
    }

    /// A note of `n` words, each commented as its own thread and then
    /// deleted, one edit each, so each pin has its own past to look back
    /// through.
    fn threads_on_deleted_words(n: usize) -> (tempfile::TempDir, Workspace, String) {
        let (d, mut ws, id) = vault_with(n);
        for chunk in (0..n).collect::<Vec<_>>().chunks(MAX_COMMENT_OPS) {
            let at = ws.doc(&id).unwrap().version_token();
            let ops = chunk
                .iter()
                .map(|&i| CommentOp::Comment {
                    seen: None,
                    id: format!("c{i}"),
                    from: i * 6,
                    to: i * 6 + 5,
                    text: "veja".into(),
                })
                .collect();
            ws.comments_apply(&id, ops, &at).unwrap();
        }
        for i in (0..n).rev() {
            let edit = crate::TextEdit {
                from: i * 6,
                to: i * 6 + 5,
                insert: String::new(),
            };
            ws.edit_note(&id, &[edit]).unwrap();
        }
        (d, ws, id)
    }

    #[test]
    fn many_threads_on_deleted_text_still_read_quickly() {
        const N: usize = 320;
        let (_d, mut ws, id) = threads_on_deleted_words(N);
        let at = ws.doc(&id).unwrap().version_token();
        let started = std::time::Instant::now();
        let v = ws.comments_read(&id, &at).unwrap();
        let took = started.elapsed();
        assert_eq!(v.threads.len(), N);
        assert!(v.threads.iter().all(|t| t.place == CommentPlace::Gone));
        // A debug build on a slow runner: generous, but it catches a cost
        // that grows with the square of the history.
        assert!(took.as_secs() < 5, "{took:?}");
        // Both ends of every deleted word were looked up in the past.
        let looked_back = ws.doc(&id).unwrap().looked_back();
        assert!(looked_back >= N, "{looked_back}");
        // Each deleted word was looked up in the past once: reading again
        // after a keystroke (what the panel does as one types) goes back
        // into the history for none of them, counted rather than timed (the
        // first reading is now quick too, so a ratio of times would only
        // measure the runner's load).
        let edit = crate::TextEdit {
            from: 0,
            to: 0,
            insert: "x".into(),
        };
        ws.edit_note(&id, &[edit]).unwrap();
        let at = ws.doc(&id).unwrap().version_token();
        let started = std::time::Instant::now();
        let again = ws.comments_read(&id, &at).unwrap();
        let took_again = started.elapsed();
        assert_eq!(again.threads.len(), N);
        // Every deleted word's place moved one on, past the new letter.
        let moved: Vec<(String, usize)> = v
            .threads
            .iter()
            .map(|t| (t.id.clone(), t.from + 1))
            .collect();
        let read: Vec<(String, usize)> = again
            .threads
            .iter()
            .map(|t| (t.id.clone(), t.from))
            .collect();
        assert_eq!(read, moved);
        assert_eq!(ws.doc(&id).unwrap().looked_back(), looked_back);
        assert!(took_again < took, "{took_again:?} against {took:?}");
    }
}
