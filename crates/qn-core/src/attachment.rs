//! An article's PDF, kept inside the vault as an attachment of the note
//! that holds its reference.
//!
//! Each file has a key of its own, wrapped by the Master Key, and is kept
//! as sealed pieces (see `qn_crypto::AssetKey`), so it can later be shared
//! or synced apart from the note's text. The vault never keeps the same
//! article twice: a file it already holds (same SHA-256) or an article it
//! already has a PDF for (same DOI) is recognised and nothing new is kept.
//! Only a DOI the file's metadata gives is used to match: one the first
//! pages print may be an article they cite, so it is only shown.
//!
//! The PDF's own details (DOI, title, authors, journal) are read with
//! `qn_cite::read_pdf`. Adding a PDF to a folder puts it on the reference
//! the vault already has for that article, or makes one from those
//! details.

use qn_cite::{DoiSource, normalize_doi};
use qn_crypto::{AssetKey, WrappedAssetKey, file_fingerprint};
use qn_store::{AttachmentRow, NoteKind};
use serde::Serialize;

use crate::{CoreError, LeftNote, NoteSummary, Result, Workspace, new_id, now_ms};

/// The largest file kept as an attachment.
pub const MAX_ATTACHMENT_BYTES: usize = 100 * 1024 * 1024;

/// The longest file name kept (in characters).
const MAX_NAME: usize = 200;

/// Why a file was refused before anything was kept.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AttachmentError {
    #[error("the file is larger than {} MB", MAX_ATTACHMENT_BYTES / (1024 * 1024))]
    TooLarge,
    #[error("the file is not a PDF")]
    NotPdf,
    /// Only text notes hold a reference and its PDF; a board, a
    /// conversation or a memory does not.
    #[error("this kind of note does not take attachments")]
    WrongNote,
    #[error("the note is in the trash")]
    InTrash,
    /// The kept pieces no longer give back the file that was kept.
    #[error("the attachment is damaged")]
    Damaged,
}

/// An attachment as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AttachmentInfo {
    pub id: String,
    pub note_id: String,
    pub name: String,
    pub size: u64,
    pub doi: Option<String>,
    pub created_at: i64,
}

impl From<AttachmentRow> for AttachmentInfo {
    fn from(r: AttachmentRow) -> Self {
        Self {
            id: r.id,
            note_id: r.note_id,
            name: r.name,
            size: r.size,
            doi: r.doi,
            created_at: r.created_at,
        }
    }
}

/// What adding a PDF did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum PdfAdded {
    /// The file was kept, on `note`.
    Kept {
        note: NoteSummary,
        attachment: AttachmentInfo,
        /// The note was made for this PDF (otherwise the vault already had
        /// the article's reference).
        new_note: bool,
        /// Where the DOI came from ("metadata"), when the file had one.
        doi_from: Option<&'static str>,
        /// The one DOI the first pages print, when the metadata gave none:
        /// shown for the person to check, never kept or matched, since it
        /// may be an article those pages cite.
        printed_doi: Option<String>,
    },
    /// Nothing was kept: the vault already has this file (`same_file`) or
    /// another PDF of the same article, on `note`.
    AlreadyKept {
        note: NoteSummary,
        attachment: AttachmentInfo,
        same_file: bool,
    },
}

impl Workspace {
    /// Adds a PDF to `folder_id`: it goes on the reference the vault
    /// already has for the article (same DOI, or same title, year and first
    /// author), or on a new reference made from the details inside the
    /// file, named after the file when it has no title.
    pub fn add_pdf(
        &mut self,
        folder_id: Option<&str>,
        name: &str,
        bytes: &[u8],
    ) -> Result<PdfAdded> {
        check_pdf(bytes)?;
        if let Some(f) = folder_id {
            self.require_folder(f)?;
        }
        let sha = file_fingerprint(bytes);
        if let Some(found) = self.already_kept(&sha, None)? {
            return Ok(found);
        }
        let details = qn_cite::read_pdf(bytes);
        let doi = normalize_doi(&details.reference.doi);
        if let Some(found) = self.already_kept(&sha, doi.as_deref())? {
            return Ok(found);
        }
        let doi_from = details.doi_source.map(doi_source_name);
        let printed_doi = details.printed_doi;

        let mut r = details.reference;
        if let Some(fp) = r.fingerprint()
            && let Some((id, _)) = self
                .references(None)?
                .into_iter()
                // A note shared with us to read only is not ours to add
                // to: the PDF gets a reference of its own.
                .find(|(id, known)| {
                    known.fingerprint().as_ref() == Some(&fp)
                        && self.is_writable(id).unwrap_or(false)
                })
        {
            let attachment = self.keep(&id, name, bytes, sha, doi)?;
            return Ok(PdfAdded::Kept {
                note: self.store.note(&id)?.into(),
                attachment,
                new_note: false,
                doi_from,
                printed_doi,
            });
        }

        if r.title.is_empty() {
            r.title = title_from_name(name);
        }
        let note = self.add_reference(folder_id, r)?;
        match self.keep(&note.id, name, bytes, sha, doi) {
            Ok(attachment) => Ok(PdfAdded::Kept {
                note: self.store.note(&note.id)?.into(),
                attachment,
                new_note: true,
                doi_from,
                printed_doi,
            }),
            // The reference was made for this file alone; without it, it
            // goes to the trash, or is named as left in the folder.
            Err(e) => match self.trash_note(&note.id) {
                Ok(_) => Err(e),
                Err(_) => Err(CoreError::ImportLeftNotes {
                    cause: Box::new(e),
                    left: vec![LeftNote::from(&note)],
                }),
            },
        }
    }

    /// Attaches a PDF to the note `note_id`, unless the vault already has
    /// this file or a PDF of the same article.
    pub fn attach_pdf(&mut self, note_id: &str, name: &str, bytes: &[u8]) -> Result<PdfAdded> {
        check_pdf(bytes)?;
        let row = self.store.note(note_id)?;
        if row.kind != NoteKind::Doc {
            return Err(AttachmentError::WrongNote.into());
        }
        if row.trashed_at.is_some() {
            return Err(AttachmentError::InTrash.into());
        }
        self.ensure_writable(note_id)?;
        let sha = file_fingerprint(bytes);
        if let Some(found) = self.already_kept(&sha, None)? {
            return Ok(found);
        }
        let details = qn_cite::read_pdf(bytes);
        let doi = normalize_doi(&details.reference.doi);
        if let Some(found) = self.already_kept(&sha, doi.as_deref())? {
            return Ok(found);
        }
        let attachment = self.keep(note_id, name, bytes, sha, doi)?;
        Ok(PdfAdded::Kept {
            note: self.store.note(note_id)?.into(),
            attachment,
            new_note: false,
            doi_from: details.doi_source.map(doi_source_name),
            printed_doi: details.printed_doi,
        })
    }

    /// A note's attachments, oldest first.
    pub fn attachments(&self, note_id: &str) -> Result<Vec<AttachmentInfo>> {
        self.store.note(note_id)?;
        Ok(self
            .store
            .attachments(note_id)?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    /// An attachment's file, opened and checked against the hash it was
    /// kept with.
    pub fn attachment_file(&self, id: &str) -> Result<(AttachmentInfo, Vec<u8>)> {
        let row = self.store.attachment(id)?;
        let wrapped: WrappedAssetKey = serde_json::from_slice(&row.key)?;
        if wrapped.asset_id != row.id {
            return Err(AttachmentError::Damaged.into());
        }
        let key = wrapped.unwrap(&self.mk)?;
        let pieces = self.store.attachment_pieces(id)?;
        let bytes = key
            .open_file(&row.id, &pieces)
            .map_err(|_| AttachmentError::Damaged)?;
        if file_fingerprint(&bytes) != row.sha256 || bytes.len() as u64 != row.size {
            return Err(AttachmentError::Damaged.into());
        }
        Ok((row.into(), bytes))
    }

    /// Erases an attachment for good.
    pub fn remove_attachment(&mut self, id: &str) -> Result<()> {
        let row = self.store.attachment(id)?;
        self.ensure_writable(&row.note_id)?;
        self.store.delete_attachment(id)?;
        Ok(())
    }

    /// What the vault already keeps for this file (`doi` = `None`) or for
    /// this article.
    fn already_kept(&self, sha: &str, doi: Option<&str>) -> Result<Option<PdfAdded>> {
        let (found, same_file) = match doi {
            None => (self.store.attachment_by_sha256(sha)?, true),
            Some(doi) => (self.store.attachment_by_doi(doi)?, false),
        };
        let Some(found) = found else { return Ok(None) };
        Ok(Some(PdfAdded::AlreadyKept {
            note: self.store.note(&found.note_id)?.into(),
            attachment: found.into(),
            same_file,
        }))
    }

    /// Seals and keeps the file on `note_id`.
    fn keep(
        &mut self,
        note_id: &str,
        name: &str,
        bytes: &[u8],
        sha256: String,
        doi: Option<String>,
    ) -> Result<AttachmentInfo> {
        let id = new_id();
        let key = AssetKey::generate()?;
        let pieces = key.seal_file(&id, bytes)?;
        let wrapped = serde_json::to_vec(&key.wrap(&self.mk, &id)?)?;
        let row = AttachmentRow {
            id,
            note_id: note_id.to_string(),
            name: clean_name(name),
            mime: "application/pdf".into(),
            size: bytes.len() as u64,
            sha256,
            doi,
            key: wrapped,
            created_at: now_ms(),
        };
        self.store.put_attachment(&row, &pieces)?;
        Ok(row.into())
    }
}

fn check_pdf(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(AttachmentError::TooLarge.into());
    }
    if !qn_cite::looks_like_pdf(bytes) {
        return Err(AttachmentError::NotPdf.into());
    }
    Ok(())
}

fn doi_source_name(s: DoiSource) -> &'static str {
    match s {
        DoiSource::Metadata => "metadata",
    }
}

/// The file's own name, without any folder in front, control characters,
/// marks that turn the text's direction or a name too long to show;
/// "artigo.pdf" when nothing is left.
fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && !turns_direction(*c))
        .take(MAX_NAME)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() || clean == "." || clean == ".." {
        "artigo.pdf".into()
    } else {
        clean.to_string()
    }
}

/// A mark that turns the direction of the text after it. Shown, it makes a
/// name look like another: with U+202E, "leia" + mark + "fdp.exe" shows as
/// "leiaexe.pdf".
fn turns_direction(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A title for a PDF with none inside: its file name, without ".pdf" and
/// with "_" read as spaces.
fn title_from_name(name: &str) -> String {
    let n = clean_name(name);
    let stem = match n.len().checked_sub(4) {
        Some(at) if n.is_char_boundary(at) && n[at..].eq_ignore_ascii_case(".pdf") => &n[..at],
        _ => &n,
    };
    let t = stem.replace('_', " ");
    let t = t.trim();
    if t.is_empty() {
        n.clone()
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KdfParams;
    use lopdf::content::{Content, Operation};
    use lopdf::{Document, Object, Stream, dictionary};

    const PASSWORD: &str = "senha-de-teste-longa";

    fn ws(dir: &std::path::Path) -> Workspace {
        Workspace::create(dir, PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0
    }

    /// A one-page PDF. `xmp` is put in the catalog; `pad` makes two files
    /// with the same details differ.
    fn pdf(title: &str, doi: Option<&str>, pad: &str) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let content_id =
            doc.add_object(Stream::new(dictionary! {}, format!("% {pad}").into_bytes()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            }),
        );
        let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
        if !title.is_empty() || doi.is_some() {
            let doi_tag = doi
                .map(|d| format!("<prism:doi>{d}</prism:doi>"))
                .unwrap_or_default();
            let title_tag = if title.is_empty() {
                String::new()
            } else {
                format!(
                    "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{title}</rdf:li></rdf:Alt></dc:title>"
                )
            };
            let xmp = format!(
                "<x:xmpmeta><rdf:RDF><rdf:Description>{title_tag}\
                 <dc:creator><rdf:Seq><rdf:li>Maria Silva</rdf:li></rdf:Seq></dc:creator>\
                 {doi_tag}<prism:coverDate>2021-01-01</prism:coverDate>\
                 </rdf:Description></rdf:RDF></x:xmpmeta>"
            );
            let id = doc.add_object(Stream::new(
                dictionary! { "Type" => "Metadata" },
                xmp.into_bytes(),
            ));
            catalog.set("Metadata", id);
        }
        let catalog_id = doc.add_object(catalog);
        doc.trailer.set("Root", catalog_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    /// A one-page PDF with no metadata that prints `text`.
    fn pdf_printing(text: &str) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(text)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font_id } },
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    fn kept(r: PdfAdded) -> (NoteSummary, AttachmentInfo, bool) {
        match r {
            PdfAdded::Kept {
                note,
                attachment,
                new_note,
                ..
            } => (note, attachment, new_note),
            other => panic!("expected Kept, got {other:?}"),
        }
    }

    fn count(w: &Workspace, note: &str) -> usize {
        w.attachments(note).unwrap().len()
    }

    #[test]
    fn a_pdf_makes_its_reference_and_comes_back_as_it_went_in() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let f = w.create_folder("Artigos", None).unwrap();
        let bytes = pdf("Insulin in type 2 diabetes", Some("10.1000/ABC.1"), "a");
        let r = w
            .add_pdf(Some(&f.id), "C:\\docs\\silva2021.pdf", &bytes)
            .unwrap();
        let PdfAdded::Kept { doi_from, .. } = &r else {
            panic!()
        };
        assert_eq!(*doi_from, Some("metadata"));
        let (note, att, new_note) = kept(r);
        assert!(new_note);
        assert_eq!(note.folder_id.as_deref(), Some(f.id.as_str()));
        assert_eq!(note.title, "Insulin in type 2 diabetes");
        assert_eq!(att.name, "silva2021.pdf");
        assert_eq!(att.doi.as_deref(), Some("10.1000/abc.1"));
        assert_eq!(att.size, bytes.len() as u64);
        let reference = w.reference(&note.id).unwrap().unwrap();
        assert_eq!(reference.doi, "10.1000/abc.1");
        assert_eq!(reference.authors[0].family, "Silva");
        assert!(!reference.id.is_empty(), "a citation key is given");

        let (info, back) = w.attachment_file(&att.id).unwrap();
        assert_eq!(back, bytes);
        assert_eq!(info, att);
        // Kept sealed: no piece holds the file in clear.
        let pieces = w.store().attachment_pieces(&att.id).unwrap();
        assert!(pieces.iter().all(|p| !p.windows(5).any(|x| x == b"%PDF-")));

        drop(w);
        let w = Workspace::unlock(d.path(), PASSWORD).unwrap();
        assert_eq!(w.attachments(&note.id).unwrap(), vec![att.clone()]);
        assert_eq!(w.attachment_file(&att.id).unwrap().1, bytes);
    }

    #[test]
    fn the_same_file_or_article_is_not_kept_twice() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let first = pdf("A title long enough", Some("10.1000/x"), "a");
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &first).unwrap());
        let notes_before = w.notes(None).unwrap().len();

        match w.add_pdf(None, "copy.pdf", &first).unwrap() {
            PdfAdded::AlreadyKept {
                note: n,
                attachment,
                same_file,
            } => {
                assert!(same_file);
                assert_eq!(n.id, note.id);
                assert_eq!(attachment.id, att.id);
            }
            other => panic!("{other:?}"),
        }
        // Another file of the same article (say, the publisher's version).
        let second = pdf(
            "A title long enough",
            Some("https://doi.org/10.1000/X"),
            "b",
        );
        match w.add_pdf(None, "other.pdf", &second).unwrap() {
            PdfAdded::AlreadyKept {
                same_file, note: n, ..
            } => {
                assert!(!same_file);
                assert_eq!(n.id, note.id);
            }
            other => panic!("{other:?}"),
        }
        // Attaching to some other note is recognised the same way.
        let other = w.create_note(None, NoteKind::Doc).unwrap();
        assert!(matches!(
            w.attach_pdf(&other.id, "x.pdf", &second).unwrap(),
            PdfAdded::AlreadyKept {
                same_file: false,
                ..
            }
        ));
        assert_eq!(count(&w, &note.id), 1);
        assert_eq!(count(&w, &other.id), 0);
        assert_eq!(w.notes(None).unwrap().len(), notes_before + 1);
    }

    #[test]
    fn a_doi_printed_on_the_page_is_shown_but_never_matched_or_kept() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        // The vault has the PDF of an article the new one cites.
        let cited = pdf("The cited article", Some("10.1000/cited"), "a");
        let (cited_note, _, _) = kept(w.add_pdf(None, "cited.pdf", &cited).unwrap());

        let citing = pdf_printing("As shown before (doi:10.1000/cited).");
        let PdfAdded::Kept {
            note,
            attachment,
            new_note,
            doi_from,
            printed_doi,
        } = w.add_pdf(None, "citing.pdf", &citing).unwrap()
        else {
            panic!("a PDF that only cites the kept article is kept too")
        };
        assert!(new_note);
        assert_ne!(note.id, cited_note.id);
        assert_eq!(doi_from, None);
        assert_eq!(printed_doi.as_deref(), Some("10.1000/cited"));
        assert_eq!(attachment.doi, None);
        assert_eq!(w.reference(&note.id).unwrap().unwrap().doi, "");

        // Another file of the cited article still finds the cited one.
        let again = pdf("The cited article", Some("10.1000/cited"), "b");
        match w.add_pdf(None, "again.pdf", &again).unwrap() {
            PdfAdded::AlreadyKept {
                note: n, same_file, ..
            } => {
                assert!(!same_file);
                assert_eq!(n.id, cited_note.id);
            }
            other => panic!("{other:?}"),
        }
        // Attaching to a note works the same way.
        let other = w.create_note(None, NoteKind::Doc).unwrap();
        let PdfAdded::Kept {
            attachment,
            printed_doi,
            ..
        } = w
            .attach_pdf(
                &other.id,
                "c.pdf",
                &pdf_printing("See doi:10.1000/cited, p. 3"),
            )
            .unwrap()
        else {
            panic!("attached")
        };
        assert_eq!(attachment.doi, None);
        assert_eq!(printed_doi.as_deref(), Some("10.1000/cited"));
    }

    #[test]
    fn a_pdf_of_an_imported_reference_goes_on_that_reference() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let f = w.create_folder("Lib", None).unwrap();
        let report = w
            .import_references(
                Some(&f.id),
                "@article{lima2020, title={Statins and the heart}, author={Lima, Ana}, year={2020}, doi={10.5555/STAT}}",
            )
            .unwrap();
        let imported = report.added[0].id.clone();
        let (note, _, new_note) = kept(
            w.add_pdf(None, "statins.pdf", &pdf("", Some("10.5555/stat"), "a"))
                .unwrap(),
        );
        assert!(!new_note);
        assert_eq!(note.id, imported);
        assert_eq!(count(&w, &imported), 1);
        assert_eq!(w.notes(None).unwrap().len(), 1, "no new note");
    }

    #[test]
    fn a_pdf_with_nothing_inside_is_named_after_its_file() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, att, new_note) = kept(
            w.add_pdf(None, "smith_2021_review.pdf", &pdf("", None, "a"))
                .unwrap(),
        );
        assert!(new_note);
        assert_eq!(note.title, "smith 2021 review");
        assert_eq!(att.doi, None);
        // A second, different file without a DOI is a second reference.
        let (other, _, _) = kept(w.add_pdf(None, "notes.pdf", &pdf("", None, "b")).unwrap());
        assert_ne!(other.id, note.id);
    }

    #[test]
    fn what_is_not_a_pdf_or_too_large_is_refused_and_nothing_is_made() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let err = w
            .add_pdf(None, "a.pdf", b"PK\x03\x04 not a pdf")
            .unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::NotPdf)
        ));
        let mut big = b"%PDF-1.4\n".to_vec();
        big.resize(MAX_ATTACHMENT_BYTES + 1, b' ');
        let err = w.add_pdf(None, "a.pdf", &big).unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::TooLarge)
        ));
        assert!(w.notes(None).unwrap().is_empty());
        assert!(
            w.add_pdf(Some("no-such-folder"), "a.pdf", &pdf("", None, "a"))
                .is_err()
        );
        assert!(w.notes(None).unwrap().is_empty());
    }

    #[test]
    fn only_a_text_note_outside_the_trash_takes_a_pdf() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let board = w.create_note(None, NoteKind::Canvas).unwrap();
        let err = w
            .attach_pdf(&board.id, "a.pdf", &pdf("", None, "a"))
            .unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::WrongNote)
        ));
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        w.trash_note(&n.id).unwrap();
        let err = w
            .attach_pdf(&n.id, "a.pdf", &pdf("", None, "a"))
            .unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::InTrash)
        ));
        w.restore_note(&n.id).unwrap();
        kept(w.attach_pdf(&n.id, "a.pdf", &pdf("", None, "a")).unwrap());
        assert_eq!(count(&w, &n.id), 1);
    }

    #[test]
    fn a_note_shared_to_read_only_takes_no_pdf_and_loses_none() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let report = w
            .import_references(
                None,
                "@article{lima2020, title={Statins and the heart}, author={Lima, Ana}, year={2020}, doi={10.5555/STAT}}",
            )
            .unwrap();
        let shared = report.added[0].id.clone();
        let (_, att, _) = kept(
            w.attach_pdf(&shared, "first.pdf", &pdf("", None, "a"))
                .unwrap(),
        );
        w.store.set_note_owner(&shared, &[7; 16]).unwrap();
        w.store.set_shared_role(&shared, "reader").unwrap();
        let err = w
            .attach_pdf(&shared, "b.pdf", &pdf("", None, "b"))
            .unwrap_err();
        assert!(matches!(err, CoreError::ReadOnly(_)));
        let err = w.remove_attachment(&att.id).unwrap_err();
        assert!(matches!(err, CoreError::ReadOnly(_)));
        assert_eq!(count(&w, &shared), 1);
        // The same article added from a folder gets a reference of its own.
        let (note, _, new_note) = kept(
            w.add_pdf(None, "statins.pdf", &pdf("", Some("10.5555/stat"), "c"))
                .unwrap(),
        );
        assert!(new_note);
        assert_ne!(note.id, shared);
    }

    #[test]
    fn a_damaged_attachment_is_reported_not_given_back() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (_, att, _) = kept(w.add_pdf(None, "a.pdf", &pdf("", None, "a")).unwrap());
        w.store()
            .run_sql_for_tests(&format!(
                "UPDATE attachment_pieces SET data = zeroblob(64) WHERE attachment_id = '{}'",
                att.id
            ))
            .unwrap();
        let err = w.attachment_file(&att.id).unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::Damaged)
        ));
    }

    #[test]
    fn when_the_file_cannot_be_kept_the_reference_made_for_it_goes_to_the_trash() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        w.store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_attachment BEFORE INSERT ON attachment_pieces \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(
            w.add_pdf(None, "a.pdf", &pdf("A title long enough", None, "a"))
                .is_err()
        );
        assert!(w.notes(None).unwrap().is_empty());
        assert_eq!(w.store().trashed().unwrap().len(), 1);
        assert!(
            w.store()
                .attachment_by_sha256(&file_fingerprint(&pdf("A title long enough", None, "a")))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn removing_an_attachment_or_erasing_its_note_drops_the_file() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &pdf("", None, "a")).unwrap());
        w.remove_attachment(&att.id).unwrap();
        assert_eq!(count(&w, &note.id), 0);
        assert!(w.store().attachment_pieces(&att.id).unwrap().is_empty());
        assert!(w.remove_attachment(&att.id).is_err());

        let (_, att2, _) = kept(
            w.attach_pdf(&note.id, "b.pdf", &pdf("", None, "b"))
                .unwrap(),
        );
        w.trash_note(&note.id).unwrap();
        assert!(w.attachment_file(&att2.id).is_ok(), "the trash keeps it");
        w.purge_note(&note.id).unwrap();
        assert!(w.store().attachment(&att2.id).is_err());
        assert!(w.store().attachment_pieces(&att2.id).unwrap().is_empty());
    }

    #[test]
    fn names_are_cleaned_and_titles_come_from_them() {
        assert_eq!(
            clean_name("C:\\Users\\ana\\artigo final.pdf"),
            "artigo final.pdf"
        );
        assert_eq!(clean_name("/tmp/../x.pdf"), "x.pdf");
        assert_eq!(clean_name("a\u{0}b\n.pdf"), "ab.pdf");
        assert_eq!(clean_name(""), "artigo.pdf");
        assert_eq!(clean_name(".."), "artigo.pdf");
        assert_eq!(clean_name(&"x".repeat(500)).chars().count(), MAX_NAME);
        assert_eq!(
            title_from_name("smith_2021_diabetes.pdf"),
            "smith 2021 diabetes"
        );
        assert_eq!(title_from_name("RELATORIO.PDF"), "RELATORIO");
        assert_eq!(title_from_name("Revisao.Pdf"), "Revisao");
        assert_eq!(title_from_name("ação.pdf"), "ação");
        // A name that would show as "...fdp.exe" loses the mark that turns it.
        assert_eq!(clean_name("leia\u{202E}fdp.exe"), "leiafdp.exe");
        assert_eq!(clean_name("a\u{2067}b\u{2069}\u{200F}.pdf"), "ab.pdf");
    }
}
