//! Highlights in a PDF that become notes (phase 16, deliverable 1).
//!
//! The reader shows a vault PDF; marking a passage there keeps the mark in
//! the vault, never in the PDF, and makes a text note with the passage,
//! its citation and the page it came from.
//!
//! Two notes hold the pieces, each in its element map, so both travel to
//! the account's other devices like any other change of a note (no new
//! kind of note, so no new sync protocol):
//!
//! - the note the PDF is attached to keeps one element per mark, under
//!   [`HIGHLIGHT_PREFIX`] and the mark's id: which file, which page, where
//!   on the page and what text, and which note the mark made;
//! - the note made from the mark keeps [`SOURCE_ELEMENT`]: which file and
//!   page it came from, so it can open the reader there again.
//!
//! What sync brings is read as untrusted: a mark whose record does not
//! hold together (a page of 0, a box outside the page, too much text) is
//! left out of the reader rather than drawn.
//!
//! > Analogy: the sticky tabs stay in your notebook, not on the library's
//! > book; each tab says "book X, page 12, third paragraph", and the card
//! > you wrote from it says the same, so either one leads back to the page.

use qn_cite::{Cite, Reference, Style, citation};
use qn_store::NoteKind;
use serde::{Deserialize, Serialize};

use crate::keyed::valid_id;
use crate::library::{escape_line, fill_or_trash, one_line};
use crate::{CoreError, NoteSummary, Result, Workspace, now_ms};

/// Where the note a PDF is attached to keeps each mark: this, then the
/// mark's id.
pub const HIGHLIGHT_PREFIX: &str = "highlight/";
/// Where a note made from a mark keeps the file and page it came from.
pub const SOURCE_ELEMENT: &str = "quark-source";
/// Longest passage one mark keeps, in characters: about a page of text.
pub const MAX_HIGHLIGHT_CHARS: usize = 4000;
/// Most boxes one mark draws: one per line of a passage that runs over a
/// page, with room for lines broken in pieces.
pub const MAX_HIGHLIGHT_RECTS: usize = 256;
/// Highest page number a mark may name.
pub const MAX_HIGHLIGHT_PAGE: u32 = 100_000;
/// Most marks one note lists; any past this are not drawn.
pub const MAX_HIGHLIGHTS: usize = 10_000;
/// Characters of the passage the new note takes as its title.
const TITLE_CHARS: usize = 80;
/// Slack allowed past the page's edge, for boxes rounded on the way.
const EDGE: f64 = 1e-3;

/// One box of a mark, as fractions of the page's width and height from its
/// top left corner, with the page turned as its file says. Fractions keep
/// the box in place at any zoom and on any screen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HighlightRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl HighlightRect {
    /// Whether the box is a real box on the page.
    fn fits(&self) -> bool {
        let finite = [self.x, self.y, self.w, self.h]
            .iter()
            .all(|v| v.is_finite());
        finite
            && self.x >= -EDGE
            && self.y >= -EDGE
            && self.w > 0.0
            && self.h > 0.0
            && self.x + self.w <= 1.0 + EDGE
            && self.y + self.h <= 1.0 + EDGE
    }
}

/// A mark as the reader draws it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Highlight {
    pub id: String,
    pub attachment: String,
    /// The page, counted from 1.
    pub page: u32,
    pub rects: Vec<HighlightRect>,
    pub text: String,
    /// The note the mark made, when it made one.
    pub note: Option<String>,
    pub created_at: i64,
}

/// A mark as stored in the element map.
#[derive(Serialize, Deserialize)]
struct Stored {
    attachment: String,
    page: u32,
    rects: Vec<HighlightRect>,
    text: String,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    at: i64,
}

/// Where a note made from a mark came from, as stored in it.
#[derive(Serialize, Deserialize)]
struct StoredSource {
    attachment: String,
    page: u32,
    #[serde(default)]
    highlight: Option<String>,
}

/// Where a note came from, for its "open in the PDF" button.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PdfSource {
    pub attachment: String,
    pub page: u32,
    pub highlight: Option<String>,
    /// The file's name when the file is here; `None` while it is still on
    /// its way from another device, or was removed.
    pub name: Option<String>,
    /// The note the file is attached to (where the marks live), when the
    /// file is here: the reader asks it whether new marks may be made.
    pub owner: Option<String>,
}

/// What marking a passage made.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HighlightMade {
    pub highlight: Highlight,
    pub note: NoteSummary,
}

/// Whether an attachment id is one the vault could have made (a UUID): the
/// mark's record names it, and sync may bring anything.
pub(crate) fn valid_attachment(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// The passage as one line, or why it cannot be kept.
fn passage(text: &str) -> Result<String> {
    let line = one_line(text);
    if line.is_empty() {
        return Err(CoreError::Invalid("the highlight has no text".into()));
    }
    if line.chars().count() > MAX_HIGHLIGHT_CHARS {
        return Err(CoreError::Invalid(format!(
            "a highlight keeps at most {MAX_HIGHLIGHT_CHARS} characters"
        )));
    }
    Ok(line)
}

/// Whether a page and its boxes can be drawn.
fn valid_place(page: u32, rects: &[HighlightRect]) -> bool {
    (1..=MAX_HIGHLIGHT_PAGE).contains(&page)
        && !rects.is_empty()
        && rects.len() <= MAX_HIGHLIGHT_RECTS
        && rects.iter().all(HighlightRect::fits)
}

/// A stored mark read back, or `None` when its record does not hold
/// together (see the module notes).
pub(crate) fn read_mark(key: &str, json: &str) -> Option<Highlight> {
    let id = key.strip_prefix(HIGHLIGHT_PREFIX)?;
    let s: Stored = serde_json::from_str(json).ok()?;
    let ok = valid_id(id)
        && valid_attachment(&s.attachment)
        && valid_place(s.page, &s.rects)
        && passage(&s.text).is_ok_and(|p| p == s.text)
        && s.note.as_deref().is_none_or(|n| n.len() <= 64);
    ok.then(|| Highlight {
        id: id.to_owned(),
        attachment: s.attachment,
        page: s.page,
        rects: s.rects,
        text: s.text,
        note: s.note,
        created_at: s.at,
    })
}

/// A new mark's id: lowercase hex, as element ids are.
fn new_mark_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..20].to_owned()
}

/// The text of a note made from a mark: the passage's start as its title,
/// the passage as a quote, and where it came from, with the page. The
/// citation follows ABNT when the note the PDF hangs on is a reference;
/// otherwise the file's name stands in for it.
fn note_text(passage: &str, page: u32, reference: Option<&Reference>, file: &str) -> String {
    let short: String = passage.chars().take(TITLE_CHARS).collect();
    let title = if short.len() < passage.len() {
        format!("{}…", short.trim_end())
    } else {
        short
    };
    let page_text = page.to_string();
    let cited = reference
        .and_then(|r| {
            citation(
                &Style::abnt(),
                &[Cite {
                    reference: r,
                    page: Some(&page_text),
                }],
            )
            .ok()
        })
        .map(|f| f.text)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| format!("{}, p. {page}", one_line(file)));
    format!(
        "# {}\n\n> {}\n\n{}\n",
        escape_line(&title),
        escape_line(passage),
        escape_line(&one_line(&cited)),
    )
}

impl Workspace {
    /// The marks on attachment `attachment`, by page and then from the top
    /// of the page down. Marks whose record does not hold together are
    /// left out.
    pub fn pdf_highlights(&mut self, attachment: &str) -> Result<Vec<Highlight>> {
        let row = self.store.attachment(attachment)?;
        let mut marks: Vec<Highlight> = self.peek_doc(&row.note_id, |d| {
            d.canvas_elements()
                .iter()
                .filter_map(|(k, v)| read_mark(k, v))
                .filter(|h| h.attachment == attachment)
                .take(MAX_HIGHLIGHTS)
                .collect()
        })?;
        let top = |h: &Highlight| h.rects.iter().map(|r| r.y).fold(f64::INFINITY, f64::min);
        marks.sort_by(|a, b| {
            a.page
                .cmp(&b.page)
                .then(top(a).total_cmp(&top(b)))
                .then(a.created_at.cmp(&b.created_at))
        });
        Ok(marks)
    }

    /// Marks a passage of attachment `attachment` and makes a text note
    /// from it, in the folder of the note the PDF is attached to. Both
    /// writes land or neither does: when the mark cannot be stored, the
    /// new note goes to the trash.
    pub fn add_pdf_highlight(
        &mut self,
        attachment: &str,
        page: u32,
        rects: &[HighlightRect],
        text: &str,
    ) -> Result<HighlightMade> {
        let row = self.store.attachment(attachment)?;
        let owner = row.note_id.clone();
        // A note shared with us to read only keeps no marks of ours.
        self.ensure_writable(&owner)?;
        if !valid_place(page, rects) {
            return Err(CoreError::Invalid(
                "the highlight is not on the page".into(),
            ));
        }
        let passage = passage(text)?;
        let reference = self.reference(&owner)?;
        let body = note_text(&passage, page, reference.as_ref(), &row.name);
        let folder = self.store.note(&owner)?.folder_id;
        let id = new_mark_id();
        let source = serde_json::to_string(&StoredSource {
            attachment: attachment.to_owned(),
            page,
            highlight: Some(id.clone()),
        })?;
        let made = self.create_note(folder.as_deref(), NoteKind::Doc)?;
        let mut mark = Highlight {
            id,
            attachment: attachment.to_owned(),
            page,
            rects: rects.to_vec(),
            text: passage,
            note: Some(made.id.clone()),
            created_at: now_ms(),
        };
        let note = fill_or_trash(
            self,
            &made,
            |ws, new| {
                // Marked before the passage goes in, so it is never open.
                ws.mark_like(&owner, new)?;
                let note = ws.canvas_put_with_text(new, SOURCE_ELEMENT, &source, Some(&body))?;
                ws.put_mark(&owner, &mark)?;
                Ok(note)
            },
            |ws, new| ws.trash_note(new).map(|_| ()),
        )?;
        mark.note = Some(note.id.clone());
        Ok(HighlightMade {
            highlight: mark,
            note,
        })
    }

    /// Takes mark `id` off attachment `attachment`. The note it made stays:
    /// it is the person's note now. Its review card goes too, with its
    /// answers. That part is tidying: it runs once the mark is gone, and
    /// its failure does not undo the removal or report it as failed (a
    /// card whose mark is gone is left out of the review anyway).
    pub fn remove_pdf_highlight(&mut self, attachment: &str, id: &str) -> Result<()> {
        if !valid_id(id) {
            return Err(CoreError::NotFound(format!("highlight {id}")));
        }
        let row = self.store.attachment(attachment)?;
        self.canvas_remove(&row.note_id, &format!("{HIGHLIGHT_PREFIX}{id}"))?;
        let _tidied = self.forget_review(id);
        Ok(())
    }

    /// Where note `note` came from, when it was made from a mark; with the
    /// file's name when the file is here.
    pub fn pdf_source(&mut self, note: &str) -> Result<Option<PdfSource>> {
        let json = self.peek_doc(note, |d| {
            d.canvas_elements()
                .into_iter()
                .find_map(|(k, v)| (k == SOURCE_ELEMENT).then_some(v))
        })?;
        let Some(s) = json.and_then(|j| serde_json::from_str::<StoredSource>(&j).ok()) else {
            return Ok(None);
        };
        if !valid_attachment(&s.attachment) || !(1..=MAX_HIGHLIGHT_PAGE).contains(&s.page) {
            return Ok(None);
        }
        let (name, owner) = match self.store.attachment(&s.attachment) {
            Ok(r) => (Some(r.name), Some(r.note_id)),
            Err(_) => (None, None),
        };
        Ok(Some(PdfSource {
            attachment: s.attachment,
            page: s.page,
            highlight: s.highlight.filter(|h| valid_id(h)),
            name,
            owner,
        }))
    }

    /// Stores one mark in the note its PDF is attached to. Fails only when
    /// the mark was not stored.
    fn put_mark(&mut self, owner: &str, mark: &Highlight) -> Result<()> {
        let json = serde_json::to_string(&Stored {
            attachment: mark.attachment.clone(),
            page: mark.page,
            rects: mark.rects.clone(),
            text: mark.text.clone(),
            note: mark.note.clone(),
            at: mark.created_at,
        })?;
        self.ensure_writable(owner)?;
        let update = self
            .doc(owner)?
            .canvas_put(&format!("{HIGHLIGHT_PREFIX}{}", mark.id), &json)?;
        // Once stored, the mark is kept even if the note's title could not
        // be remade: the note it points at must not go to the trash then.
        self.after_change_kept(owner, update).map(drop)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A box from its four numbers.
    pub(crate) fn rect(x: f64, y: f64, w: f64, h: f64) -> HighlightRect {
        HighlightRect { x, y, w, h }
    }

    #[test]
    fn boxes_must_lie_on_the_page() {
        assert!(valid_place(1, &[rect(0.1, 0.2, 0.5, 0.02)]));
        assert!(valid_place(3, &[rect(0.0, 0.0, 1.0, 1.0)]));
        for bad in [
            rect(-0.1, 0.2, 0.5, 0.02),
            rect(0.6, 0.2, 0.5, 0.02),
            rect(0.1, 0.99, 0.5, 0.02),
            rect(0.1, 0.2, 0.0, 0.02),
            rect(0.1, 0.2, f64::NAN, 0.02),
            rect(0.1, f64::INFINITY, 0.5, 0.02),
        ] {
            assert!(!valid_place(1, &[bad]), "{bad:?}");
        }
        assert!(!valid_place(0, &[rect(0.1, 0.2, 0.5, 0.02)]));
        assert!(!valid_place(
            MAX_HIGHLIGHT_PAGE + 1,
            &[rect(0.1, 0.2, 0.5, 0.02)]
        ));
        assert!(!valid_place(1, &[]));
        let many = vec![rect(0.1, 0.2, 0.5, 0.001); MAX_HIGHLIGHT_RECTS + 1];
        assert!(!valid_place(1, &many));
    }

    #[test]
    fn a_passage_is_one_line_and_not_too_long() {
        assert_eq!(passage("  a\n  b\tc ").unwrap(), "a b c");
        assert!(passage(" \n ").is_err());
        assert!(passage(&"a".repeat(MAX_HIGHLIGHT_CHARS)).is_ok());
        assert!(passage(&"a".repeat(MAX_HIGHLIGHT_CHARS + 1)).is_err());
    }

    #[test]
    fn marks_from_sync_that_do_not_hold_together_are_left_out() {
        let good = r#"{"attachment":"0a1b-2c","page":2,"rects":[{"x":0.1,"y":0.2,"w":0.3,"h":0.02}],"text":"um trecho","note":"n1","at":5}"#;
        let mark = read_mark("highlight/abc123", good).unwrap();
        assert_eq!(
            (mark.id.as_str(), mark.page, mark.note.as_deref()),
            ("abc123", 2, Some("n1"))
        );
        assert!(read_mark("other/abc123", good).is_none());
        assert!(read_mark("highlight/ABC", good).is_none());
        for bad in [
            good.replace(r#""page":2"#, r#""page":0"#),
            good.replace(r#""x":0.1"#, r#""x":0.9"#),
            good.replace("0a1b-2c", "../etc"),
            good.replace("um trecho", "  "),
            good.replace("um trecho", "duas\\nlinhas"),
            good.replace(
                r#""rects":[{"x":0.1,"y":0.2,"w":0.3,"h":0.02}]"#,
                r#""rects":[]"#,
            ),
            "not json".to_owned(),
        ] {
            assert!(read_mark("highlight/abc123", &bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_note_quotes_the_passage_and_names_its_source() {
        let text = note_text("*Resultado* importante", 12, None, "artigo.pdf");
        assert_eq!(
            text,
            "# \\*Resultado\\* importante\n\n> \\*Resultado\\* importante\n\nartigo.pdf, p. 12\n"
        );
        let long = "palavra ".repeat(30);
        let long = one_line(&long);
        let title = note_text(&long, 1, None, "a.pdf");
        let first = title.lines().next().unwrap();
        assert!(first.ends_with('…'), "{first}");
        assert!(first.chars().count() <= TITLE_CHARS + 3, "{first}");
    }

    /// A vault in `dir` with one PDF on a reference note made from it:
    /// the vault, the note and the file's id.
    pub(crate) fn vault_with_pdf(dir: &std::path::Path) -> (Workspace, NoteSummary, String) {
        let mut w = Workspace::create(
            dir,
            "senha-de-teste-longa",
            crate::KdfParams::insecure_fast(),
        )
        .unwrap()
        .0;
        let f = w.create_folder("Artigos", None).unwrap();
        let bytes = crate::attachment::tests::pdf("Insulina no diabetes", None, "a");
        let crate::PdfAdded::Kept {
            note, attachment, ..
        } = w.add_pdf(Some(&f.id), "silva2021.pdf", &bytes).unwrap()
        else {
            panic!("the PDF was not kept")
        };
        (w, note, attachment.id)
    }

    #[test]
    fn a_mark_makes_a_cited_note_that_leads_back_to_its_page() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, reference, file) = vault_with_pdf(d.path());
        let boxes = [rect(0.1, 0.30, 0.8, 0.02), rect(0.1, 0.32, 0.4, 0.02)];
        let made = w
            .add_pdf_highlight(&file, 3, &boxes, "A insulina reduziu\n a glicemia.")
            .unwrap();
        // The note sits beside the reference, quotes the passage and cites it.
        assert_eq!(made.note.folder_id, reference.folder_id);
        assert_eq!(made.note.title, "A insulina reduziu a glicemia.");
        let body = w.read_note(&made.note.id).unwrap().body;
        assert!(body.contains("> A insulina reduziu a glicemia."), "{body}");
        assert!(body.contains("(Silva, 2021, p. 3)"), "{body}");
        // It knows its file and page, and so does the mark.
        let source = w.pdf_source(&made.note.id).unwrap().unwrap();
        assert_eq!(
            (source.attachment.as_str(), source.page),
            (file.as_str(), 3)
        );
        assert_eq!(
            source.highlight.as_deref(),
            Some(made.highlight.id.as_str())
        );
        assert_eq!(source.name.as_deref(), Some("silva2021.pdf"));
        assert_eq!(source.owner.as_deref(), Some(reference.id.as_str()));
        let marks = w.pdf_highlights(&file).unwrap();
        assert_eq!(marks, vec![made.highlight.clone()]);
        assert_eq!(marks[0].note.as_deref(), Some(made.note.id.as_str()));
        assert!(w.pdf_source(&reference.id).unwrap().is_none());

        // Kept after the vault is locked and opened again.
        drop(w);
        let mut w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert_eq!(w.pdf_highlights(&file).unwrap().len(), 1);

        // Taking the mark off leaves the note, which is the person's now.
        w.remove_pdf_highlight(&file, &made.highlight.id).unwrap();
        assert!(w.pdf_highlights(&file).unwrap().is_empty());
        assert!(w.pdf_source(&made.note.id).unwrap().is_some());
    }

    #[test]
    fn marks_come_by_page_then_from_the_top_down() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, _, file) = vault_with_pdf(d.path());
        let low = w
            .add_pdf_highlight(&file, 2, &[rect(0.1, 0.8, 0.5, 0.02)], "baixo")
            .unwrap();
        let high = w
            .add_pdf_highlight(&file, 2, &[rect(0.1, 0.1, 0.5, 0.02)], "alto")
            .unwrap();
        let first = w
            .add_pdf_highlight(&file, 1, &[rect(0.1, 0.9, 0.5, 0.02)], "um")
            .unwrap();
        let ids: Vec<String> = w
            .pdf_highlights(&file)
            .unwrap()
            .into_iter()
            .map(|h| h.id)
            .collect();
        assert_eq!(
            ids,
            vec![first.highlight.id, high.highlight.id, low.highlight.id]
        );
    }

    #[test]
    fn a_mark_off_the_page_or_without_text_makes_no_note() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, _, file) = vault_with_pdf(d.path());
        let notes = w.notes(None).unwrap().len();
        let off = w.add_pdf_highlight(&file, 1, &[rect(0.9, 0.1, 0.5, 0.02)], "fora");
        assert!(matches!(off, Err(CoreError::Invalid(_))), "{off:?}");
        let blank = w.add_pdf_highlight(&file, 1, &[rect(0.1, 0.1, 0.5, 0.02)], " \n ");
        assert!(matches!(blank, Err(CoreError::Invalid(_))), "{blank:?}");
        let page = w.add_pdf_highlight(&file, 0, &[rect(0.1, 0.1, 0.5, 0.02)], "zero");
        assert!(matches!(page, Err(CoreError::Invalid(_))), "{page:?}");
        assert_eq!(w.notes(None).unwrap().len(), notes);
        assert!(
            w.add_pdf_highlight("nao-existe", 1, &[rect(0.1, 0.1, 0.5, 0.02)], "x")
                .is_err()
        );
        assert!(w.pdf_highlights(&file).unwrap().is_empty());
    }

    /// The mark is stored but the PDF's note can't remake its title just
    /// then: the mark and its note both stay, and the title is remade later.
    #[test]
    fn a_stored_mark_keeps_its_note_when_the_title_is_late() {
        let d = tempfile::tempdir().unwrap();
        let (mut w, reference, file) = vault_with_pdf(d.path());
        w.fail_summarize_of = Some(reference.id.clone());
        let made = w
            .add_pdf_highlight(&file, 1, &[rect(0.1, 0.1, 0.5, 0.02)], "Trecho guardado.")
            .unwrap();
        assert_eq!(w.fail_summarize_of, None, "the PDF's note was saved");
        let marks = w.pdf_highlights(&file).unwrap();
        assert_eq!(marks[0].note.as_deref(), Some(made.note.id.as_str()));
        // The note is in its folder, not in the trash.
        let folder = made.note.folder_id.as_deref();
        assert!(
            w.notes(folder)
                .unwrap()
                .iter()
                .any(|n| n.id == made.note.id)
        );
        assert!(w.summaries_owed.contains(&reference.id));
        // The next save of that note remakes what was owed.
        w.add_pdf_highlight(&file, 2, &[rect(0.1, 0.1, 0.5, 0.02)], "Outro.")
            .unwrap();
        assert!(w.summaries_owed.is_empty());
    }

    #[test]
    fn mark_ids_are_valid_element_ids() {
        let id = new_mark_id();
        assert!(valid_id(&id), "{id}");
        assert_ne!(id, new_mark_id());
    }
}
