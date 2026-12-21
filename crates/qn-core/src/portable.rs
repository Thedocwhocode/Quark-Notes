//! "Exportar tudo" (phase 20, deliverable 8d): every note of the vault in
//! an open form the person can take anywhere, as data protection laws call
//! portability. Each note becomes a JSON file that holds all of it (kind,
//! title, folder, dates, text and every element, comments and records
//! included), and the kinds people read as text also get a text file. The
//! window's side writes the files and decides which guarded notes go in.

use std::collections::HashMap;

use qn_store::{NoteKind, NoteRow};

use crate::{AttachmentInfo, Result, Workspace};

/// The format named in each note's JSON, raised if its shape ever changes.
pub const PORTABLE_FORMAT: &str = "quark-notes/nota/v1";

/// One note, ready to be written out.
#[derive(Clone, Debug, PartialEq)]
pub struct PortableNote {
    pub id: String,
    /// The note's kind, as the vault names it ("doc", "table", ...).
    pub kind: &'static str,
    pub title: String,
    /// The names of the folders the note sits in, outermost first; empty
    /// at the vault's root.
    pub folder: Vec<String>,
    /// The note in full, as JSON text.
    pub json: String,
    /// The note as a text people read, when its kind has one: the file's
    /// ending and its text (a text note's Markdown, a code note's code, a
    /// mind map's outline).
    pub text: Option<(&'static str, String)>,
    /// The note's files kept here, oldest first.
    pub attachments: Vec<AttachmentInfo>,
    /// The ids of the note's files still on their way here: named in the
    /// export's list as not read, so it never looks whole when it is not.
    pub incoming: Vec<String>,
    /// Part of its content may not be here yet (its document was not read
    /// to its end on this device, or an update in it did not open): it
    /// goes out with what is here and the list names it as maybe
    /// incomplete, like a photocopy stamped "faltam páginas".
    pub incomplete: bool,
}

impl Workspace {
    /// Every note of the vault, of any kind, in the trash or not, oldest
    /// first, each with whether it is guarded now.
    pub fn portable_ids(&self) -> Result<Vec<(String, bool)>> {
        Ok(self
            .store
            .every_note()?
            .into_iter()
            .map(|r| (r.id, r.guarded))
            .collect())
    }

    /// Whether note `id` must count as guarded for the export now, or
    /// `None` when it was deleted for good since it was listed. Marked
    /// (itself or by its folder), or a kind that keeps words of guarded
    /// notes inside it: a conversation with an answer drawn from one, a
    /// manuscript with a version of a guarded chapter, a matrix with cells
    /// about a guarded article. A note gone from this device counts as
    /// guarded there, as in [`Workspace::note_guarded_or_gone`]: what it
    /// was can no longer be read, and the words may still be its. Like a
    /// letter quoting a sealed one: it goes in the sealed pile too. A
    /// content that cannot be read here is an error, never "not guarded":
    /// the caller names the note as not read.
    pub fn portable_guarded(&mut self, id: &str) -> Result<Option<bool>> {
        let row = match self.store.note(id) {
            Ok(row) => row,
            Err(qn_store::StoreError::NotFound(_)) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if row.guarded {
            return Ok(Some(true));
        }
        let drawn_on: Vec<String> = match row.kind {
            NoteKind::Chat => self.peek_doc(id, |d| {
                crate::memory::chat_messages_of(d)
                    .iter()
                    .flat_map(crate::ChatMessage::held_by)
                    .map(str::to_owned)
                    .collect()
            })?,
            NoteKind::Manuscript => return Ok(Some(self.manuscript_chapters_guarded(id)?)),
            NoteKind::Matrix => {
                match self.peek_doc(id, |d| crate::matrix::matrix_articles(&d.canvas_elements()))? {
                    Some(notes) => notes,
                    None => return Ok(Some(true)),
                }
            }
            _ => Vec::new(),
        };
        // Each note looked up once, however many answers or rows name it.
        let mut seen = std::collections::HashSet::new();
        for note in drawn_on.iter().filter(|n| seen.insert(n.as_str())) {
            if self.note_guarded_or_gone(note)? {
                return Ok(Some(true));
            }
        }
        Ok(Some(false))
    }

    /// Note `id` in an open form. Reads its content: the caller decides
    /// first whether a guarded note may go out. A note whose content may
    /// not all be here yet goes out with what is here, marked
    /// [`PortableNote::incomplete`]. Its document is read once and not kept
    /// in memory after, so an export of the whole vault does not leave every
    /// note open.
    pub fn portable_note(&mut self, id: &str) -> Result<PortableNote> {
        let row = self.store.note(id)?;
        let incomplete = self.store.note_awaiting(id)?;
        let folder = self.folder_path(row.folder_id.as_deref())?;
        let kind = row.kind;
        let (content, text) = self.peek_doc(id, |d| {
            let text = match kind {
                NoteKind::Doc => Some(("md", d.text())),
                NoteKind::Code => Some(("txt", d.text())),
                NoteKind::Mindmap => Some(("md", crate::mindmap::outline_of(d))),
                _ => None,
            };
            (d.portable(), text)
        })?;
        let attachments = self.attachments(id)?;
        let incoming = self
            .incoming_attachments(id)?
            .into_iter()
            .map(|a| a.id)
            .collect();
        let json = note_json(&row, &folder, content);
        Ok(PortableNote {
            id: row.id,
            kind: row.kind.as_str(),
            title: row.title,
            folder,
            json,
            text,
            attachments,
            incoming,
            incomplete,
        })
    }

    /// The names of folder `id` and the folders around it, outermost first.
    fn folder_path(&self, id: Option<&str>) -> Result<Vec<String>> {
        let folders: HashMap<String, (Option<String>, String)> = self
            .folders()?
            .into_iter()
            .map(|f| (f.id, (f.parent_id, f.name)))
            .collect();
        let mut path = Vec::new();
        let mut at = id.map(str::to_owned);
        // A folder loop (which the vault never makes) ends at the count of
        // folders instead of going round for ever.
        while let Some(f) = at.take().filter(|_| path.len() <= folders.len()) {
            let Some((parent, name)) = folders.get(&f) else {
                break;
            };
            path.push(name.clone());
            at.clone_from(parent);
        }
        path.reverse();
        Ok(path)
    }
}

/// Note `row`'s JSON file: what it is, where it sits and when, then its
/// whole content.
fn note_json(row: &NoteRow, folder: &[String], content: serde_json::Value) -> String {
    let mut out = serde_json::Map::new();
    out.insert("format".into(), PORTABLE_FORMAT.into());
    out.insert("id".into(), row.id.clone().into());
    out.insert("kind".into(), row.kind.as_str().into());
    out.insert("title".into(), row.title.clone().into());
    out.insert("folder".into(), folder.to_vec().into());
    out.insert("createdAt".into(), row.created_at.into());
    out.insert("updatedAt".into(), row.updated_at.into());
    out.insert("trashedAt".into(), row.trashed_at.into());
    out.insert("pinned".into(), row.pinned.into());
    out.insert("sensitive".into(), row.sensitive.into());
    out.insert("guarded".into(), row.guarded.into());
    out.insert("content".into(), content);
    // A map of JSON values always writes; the fallback is never taken.
    serde_json::to_string_pretty(&serde_json::Value::Object(out)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::tests::ws;

    /// The JSON file of a note, read back.
    fn json_of(note: &PortableNote) -> serde_json::Value {
        serde_json::from_str(&note.json).unwrap()
    }

    #[test]
    fn every_note_of_any_kind_goes_out_whole() {
        let (_d, mut ws) = ws();
        let outer = ws.create_folder("Pesquisa", None).unwrap();
        let inner = ws.create_folder("Artigos", Some(&outer.id)).unwrap();
        let doc = ws.create_note(Some(&inner.id), NoteKind::Doc).unwrap();
        ws.set_note_text(&doc.id, "# Ideias\n\nprimeira").unwrap();
        ws.canvas_put(&doc.id, "c:1", r#"{"text":"um comentário"}"#)
            .unwrap();
        let table = ws.create_note(None, NoteKind::Table).unwrap();
        let gone = ws.create_note(None, NoteKind::Doc).unwrap();
        ws.set_note_text(&gone.id, "# Rascunho").unwrap();
        ws.trash_note(&gone.id).unwrap();

        let ids: Vec<String> = ws
            .portable_ids()
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        for id in [&doc.id, &table.id, &gone.id] {
            assert!(ids.contains(id), "{id} missing from {ids:?}");
        }

        let note = ws.portable_note(&doc.id).unwrap();
        assert_eq!(note.folder, ["Pesquisa", "Artigos"]);
        assert_eq!(note.text, Some(("md", "# Ideias\n\nprimeira".to_owned())));
        let json = json_of(&note);
        assert_eq!(json["format"], PORTABLE_FORMAT);
        assert_eq!(json["kind"], "doc");
        assert_eq!(json["title"], "Ideias");
        assert_eq!(json["folder"], serde_json::json!(["Pesquisa", "Artigos"]));
        assert_eq!(json["content"]["text"], "# Ideias\n\nprimeira");
        // An element kept as JSON text comes out as that JSON.
        assert_eq!(json["content"]["elements"]["c:1"]["text"], "um comentário");

        let trashed = json_of(&ws.portable_note(&gone.id).unwrap());
        assert!(trashed["trashedAt"].is_i64());
        let t = ws.portable_note(&table.id).unwrap();
        assert_eq!((t.kind, t.text.clone()), ("table", None));
        assert!(t.folder.is_empty());
    }

    #[test]
    fn a_guarded_note_is_named_guarded() {
        let (_d, mut ws) = ws();
        let note = ws.create_note(None, NoteKind::Doc).unwrap();
        let plain = ws.create_note(None, NoteKind::Doc).unwrap();
        ws.set_note_sensitive(&note.id, true).unwrap();
        let ids = ws.portable_ids().unwrap();
        assert!(ids.contains(&(note.id.clone(), true)));
        assert!(ids.contains(&(plain.id.clone(), false)));
        let json = json_of(&ws.portable_note(&note.id).unwrap());
        assert_eq!(
            (json["sensitive"].as_bool(), json["guarded"].as_bool()),
            (Some(true), Some(true))
        );
        assert_eq!(ws.portable_guarded(&note.id).unwrap(), Some(true));
        assert_eq!(ws.portable_guarded(&plain.id).unwrap(), Some(false));
        ws.trash_note(&plain.id).unwrap();
        ws.purge_note(&plain.id).unwrap();
        assert_eq!(ws.portable_guarded(&plain.id).unwrap(), None);
    }

    /// A conversation with an answer drawn from a guarded note (marked
    /// itself or by its folder) counts as guarded for the export: the
    /// answer may repeat the note's words. One drawn from open notes only
    /// does not.
    #[test]
    fn a_conversation_drawing_on_a_guarded_note_counts_as_guarded() {
        let (_d, mut ws) = ws();
        let secret = ws.create_note(None, NoteKind::Doc).unwrap().id;
        let open = ws.create_note(None, NoteKind::Doc).unwrap().id;
        let answer = |note: &str| {
            let mut m = crate::ChatMessage::assistant("Segundo a nota [1].");
            m.sources = vec![crate::ChatSource {
                n: 1,
                note_id: note.to_owned(),
                title: "Nota".into(),
                seq: 0,
            }];
            m
        };
        let start = |ws: &mut Workspace, note: &str| {
            let first = [crate::ChatMessage::user("Pergunta"), answer(note)];
            ws.start_chat_with(&first).unwrap().0.id
        };
        let on_secret = start(&mut ws, &secret);
        let on_open = start(&mut ws, &open);
        assert_eq!(ws.portable_guarded(&on_secret).unwrap(), Some(false));
        ws.set_note_sensitive(&secret, true).unwrap();
        assert_eq!(ws.portable_guarded(&on_secret).unwrap(), Some(true));
        assert_eq!(ws.portable_guarded(&on_open).unwrap(), Some(false));
        // A note guarded by its folder counts too.
        let folder = ws.create_folder("Pacientes", None).unwrap().id;
        ws.set_folder_sensitive(&folder, true).unwrap();
        ws.rename_note_folder(&open, Some(&folder)).unwrap();
        assert_eq!(ws.portable_guarded(&on_open).unwrap(), Some(true));
    }

    /// The export reads each note without keeping it open: a pass over the
    /// whole vault leaves in memory only what was open before.
    #[test]
    fn the_export_leaves_no_note_open() {
        let (_d, mut ws) = ws();
        let kinds = [
            NoteKind::Doc,
            NoteKind::Code,
            NoteKind::Mindmap,
            NoteKind::Chat,
            NoteKind::Matrix,
            NoteKind::Manuscript,
        ];
        let ids: Vec<String> = kinds
            .iter()
            .map(|k| ws.create_note(None, *k).unwrap().id)
            .collect();
        ws.docs.clear();
        let open = ws.create_note(None, NoteKind::Doc).unwrap().id;
        ws.set_note_text(&open, "aberta").unwrap();
        for id in ids.iter().chain([&open]) {
            assert_eq!(ws.portable_guarded(id).unwrap(), Some(false));
            assert!(!ws.portable_note(id).unwrap().incomplete);
        }
        assert_eq!(ws.docs.keys().collect::<Vec<_>>(), [&open]);
        // A mind map's outline is the same read either way.
        let map = &ids[2];
        let outline = ws.portable_note(map).unwrap().text.unwrap().1;
        assert_eq!(outline, ws.mindmap_outline(map).unwrap());
    }

    #[test]
    fn a_file_still_on_its_way_is_named() {
        let (_d, mut ws) = ws();
        let bytes = crate::attachment::tests::pdf("Laudo", None, "");
        let (note, att) = match ws.add_pdf(None, "laudo.pdf", &bytes).unwrap() {
            crate::PdfAdded::Kept {
                note, attachment, ..
            } => (note.id, attachment.id),
            other => panic!("expected Kept, got {other:?}"),
        };
        let kept = ws.portable_note(&note).unwrap();
        assert_eq!((kept.attachments.len(), kept.incoming.len()), (1, 0));
        // Kept on another device only: this one still waits for it.
        ws.store.delete_attachment(&att).unwrap();
        let waiting = ws.portable_note(&note).unwrap();
        assert!(waiting.attachments.is_empty());
        assert_eq!(waiting.incoming, [att]);
    }
}
