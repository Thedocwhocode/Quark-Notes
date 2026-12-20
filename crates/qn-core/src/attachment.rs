//! An article's PDF, kept inside the vault as an attachment of the note
//! that holds its reference, and, since phase 20 deliverable 3b, an image
//! attached to a note.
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
//! `qn_leitor::try_read_pdf`: in the app, in a separate locked-down reader
//! process (phase 14, deliverable 5b), so a file built to exhaust memory
//! or time takes down only that reader. Adding a PDF to a folder puts it on the reference
//! the vault already has for that article, or makes one from those
//! details.
//!
//! An image comes from the window already turned into a PNG by the
//! browser's own decoder, and is read here strictly down to its pixels and
//! written again from scratch (`qn_imagem::sanitize`): only the pixels are
//! kept, never the metadata (the place a photo was taken, the camera) or
//! anything hidden in the file. A file another device lists is read the
//! same strict way before it is kept here.

use qn_cite::{DoiSource, normalize_doi};
use qn_crypto::{
    ASSET_CHUNK, ASSET_PIECE_MAX, AssetKey, NONCE_LEN, TAG_LEN, WrappedAssetKey, file_fingerprint,
};
use qn_store::{AttachmentRow, NoteKind};
use serde::Serialize;

use crate::manifest::ManifestAttachment;
use crate::{CoreError, LeftNote, NoteSummary, Result, Workspace, new_id, now_ms};

/// What [`Workspace::read_unless_kept`] found: a PDF the vault keeps
/// already, or the fingerprint, details and DOI of a new one.
#[allow(
    clippy::large_enum_variant,
    reason = "lives only for one match at the call site, never stored"
)]
enum Unkept {
    Kept(PdfAdded),
    New(String, qn_cite::PdfDetails, Option<String>),
}

/// The type of an attached PDF.
pub const PDF_MIME: &str = "application/pdf";
/// The type of an attached image: always a PNG the app wrote itself.
pub const PNG_MIME: &str = "image/png";

/// The largest file kept as an attachment.
pub const MAX_ATTACHMENT_BYTES: usize = 100 * 1024 * 1024;

/// The longest file name kept (in characters).
const MAX_NAME: usize = 200;

/// The largest sealed piece: a full piece of the file and, in the last
/// piece, the padding marker (see `qn_crypto::ASSET_PIECE_MAX`), with its
/// nonce and tag.
pub(crate) const MAX_SEALED_PIECE: usize = ASSET_PIECE_MAX + NONCE_LEN + TAG_LEN;

/// How many pieces a file of `size` bytes is sealed in (an empty file is
/// one empty piece).
pub(crate) fn piece_count(size: u64) -> u32 {
    if size == 0 {
        1
    } else {
        u32::try_from(size.div_ceil(ASSET_CHUNK as u64)).unwrap_or(u32::MAX)
    }
}

impl ManifestAttachment {
    /// Whether the file this entry describes is one the vault takes: no
    /// larger than [`MAX_ATTACHMENT_BYTES`], and sealed in exactly as many
    /// pieces as that size makes (phase 14 deliverable 3). The account's
    /// own devices always write such entries; one that is not (written by
    /// a stolen or broken device) is neither followed nor shown as on its
    /// way, and none of its pieces is kept, so a made-up count of millions
    /// of pieces costs this device nothing.
    pub(crate) fn fits(&self) -> bool {
        self.size <= MAX_ATTACHMENT_BYTES as u64 && self.pieces == piece_count(self.size)
    }
}

/// Why a file was refused before anything was kept.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AttachmentError {
    #[error("the file is larger than {} MB", MAX_ATTACHMENT_BYTES / (1024 * 1024))]
    TooLarge,
    #[error("the file is not a PDF")]
    NotPdf,
    /// Not an image the app keeps: the window sends a PNG of 8 bits per
    /// channel, and anything else (or a damaged one) is refused.
    #[error("the image could not be read")]
    NotImage,
    /// Only text notes hold a reference and its PDF; a board, a
    /// conversation or a memory does not.
    #[error("this kind of note does not take attachments")]
    WrongNote,
    #[error("the note is in the trash")]
    InTrash,
    /// The kept pieces no longer give back the file that was kept.
    #[error("the attachment is damaged")]
    Damaged,
    /// No clean copy can be made of the file (encrypted, unreadable or too
    /// large to rewrite); only the original can be saved, with a warning.
    #[error("no clean copy can be made of this file")]
    CannotClean,
    /// The isolated reader failed on the file (crashed, ran out of time or
    /// memory, answered garbage). Nothing was kept, so trying again later
    /// reads the file again instead of keeping it as one with no DOI.
    #[error("the PDF could not be read right now")]
    ReaderFailed,
}

/// An attachment as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AttachmentInfo {
    pub id: String,
    pub note_id: String,
    pub name: String,
    /// [`PDF_MIME`] or [`PNG_MIME`]: the window offers the PDF reader for
    /// the first and shows a picture of the second.
    pub mime: String,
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
            mime: r.mime,
            size: r.size,
            doi: r.doi,
            created_at: r.created_at,
        }
    }
}

/// A file the manifest lists for a note that is not here yet: another
/// device added it, and its pieces are on their way.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IncomingAttachment {
    pub id: String,
    pub note_id: String,
    pub name: String,
    pub size: u64,
    /// Pieces kept here so far, of `pieces`.
    pub received: u32,
    pub pieces: u32,
    /// The server emptied its upload before it was finished (the sending
    /// device stopped for a long time): it comes only if that device sends
    /// it again.
    pub interrupted: bool,
    pub created_at: i64,
}

/// What adding a PDF, or an image, did. An image never makes a note, has
/// no DOI and is only ever kept already as the same file.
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
        let (sha, details, doi) = match self.read_unless_kept(bytes)? {
            Unkept::New(sha, details, doi) => (sha, details, doi),
            Unkept::Kept(found) => return Ok(found),
        };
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
            let attachment = self.keep(&id, name, bytes, sha, doi, PDF_MIME)?;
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
            r.extra
                .insert(crate::TITLE_FROM_FILE.into(), serde_json::Value::Bool(true));
        }
        let note = self.add_reference(folder_id, r)?;
        match self.keep(&note.id, name, bytes, sha, doi, PDF_MIME) {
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
        self.require_attachable(note_id)?;
        let (sha, details, doi) = match self.read_unless_kept(bytes)? {
            Unkept::New(sha, details, doi) => (sha, details, doi),
            Unkept::Kept(found) => return Ok(found),
        };
        let attachment = self.keep(note_id, name, bytes, sha, doi, PDF_MIME)?;
        Ok(PdfAdded::Kept {
            note: self.store.note(note_id)?.into(),
            attachment,
            new_note: false,
            doi_from: details.doi_source.map(doi_source_name),
            printed_doi: details.printed_doi,
        })
    }

    /// Attaches an image to the note `note_id` (phase 20, deliverable 3b).
    /// `bytes` is the PNG the window made from the picture with the
    /// browser's decoder; it is read strictly down to its pixels and
    /// written again ([`qn_imagem::sanitize`]), and only that new file is
    /// kept, under the same name ending in ".png". Nothing new is kept when
    /// the vault already has the very same image.
    pub fn attach_image(&mut self, note_id: &str, name: &str, bytes: &[u8]) -> Result<PdfAdded> {
        self.require_attachable(note_id)?;
        // The pixels are the person's: wiped from memory once kept.
        let clean = zeroize::Zeroizing::new(clean_image(bytes)?);
        let sha = file_fingerprint(&clean);
        if let Some(found) = self.already_kept(&sha, None)? {
            return Ok(found);
        }
        let attachment = self.keep(note_id, &png_name(name), &clean, sha, None, PNG_MIME)?;
        Ok(PdfAdded::Kept {
            note: self.store.note(note_id)?.into(),
            attachment,
            new_note: false,
            doi_from: None,
            printed_doi: None,
        })
    }

    /// Puts back a PDF brought from before a change of keys. Unlike
    /// [`Workspace::attach_pdf`], only these very bytes count as kept: two
    /// different files of the same article were both kept by the person
    /// (one on each device), and a match by DOI would throw out the only
    /// copy of one of them.
    ///
    /// An image (told by its first bytes: the carry keeps no type) is read
    /// the same strict way and kept as it was, with no DOI.
    pub(crate) fn attach_carried(&mut self, note_id: &str, name: &str, bytes: &[u8]) -> Result<()> {
        // An image is read strictly and written again here too, so a carried
        // copy never keeps a block the window's copy would have lost.
        let cleaned = match bytes.starts_with(&qn_imagem::SIGNATURE) {
            true => Some(zeroize::Zeroizing::new(clean_image(bytes)?)),
            false => {
                check_pdf(bytes)?;
                None
            }
        };
        let bytes = cleaned.as_deref().map_or(bytes, Vec::as_slice);
        self.require_attachable(note_id)?;
        let sha = file_fingerprint(bytes);
        if let Some(found) = self.store.attachment_by_sha256(&sha)? {
            // The same bytes are here already. A row of ours that the
            // manifest does not list was left by an earlier try whose
            // manifest write failed and whose undo failed too: list it now,
            // or the carry would let go of the only copy the other devices
            // could get.
            return self.list_left_out(&found);
        }
        if cleaned.is_some() {
            self.keep(note_id, &png_name(name), bytes, sha, None, PNG_MIME)?;
            return Ok(());
        }
        let details = self.read_details(bytes)?;
        let doi = normalize_doi(&details.reference.doi);
        self.keep(note_id, name, bytes, sha, doi, PDF_MIME)?;
        Ok(())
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

    /// A note's files still on their way here, oldest first: listed by the
    /// manifest, neither kept here nor kept under another id. Each says how
    /// many of its pieces came and whether its upload was left unfinished.
    pub fn incoming_attachments(&self, note_id: &str) -> Result<Vec<IncomingAttachment>> {
        self.store.note(note_id)?;
        let mut out = Vec::new();
        for entry in self.awaited_files()? {
            if entry.note != note_id {
                continue;
            }
            out.push(IncomingAttachment {
                received: self.store.inbox_count(&entry.id)?.min(entry.pieces),
                interrupted: self.store.upload_interrupted(&entry.id)?.is_some(),
                pieces: entry.pieces,
                name: clean_name(&entry.name),
                size: entry.size,
                created_at: entry.created,
                note_id: entry.note,
                id: entry.id,
            });
        }
        out.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        Ok(out)
    }

    /// The files this device waits for: listed by the manifest for a note
    /// it has, within the size and piece ceiling ([`ManifestAttachment::fits`]),
    /// and neither kept here nor kept under another id (the same
    /// bytes, by their keyed fingerprint). Sync follows each one's document
    /// (unless this device is the one sending it); the window lists them as
    /// on their way.
    pub(crate) fn awaited_files(&self) -> Result<Vec<ManifestAttachment>> {
        let listed = self.manifest.attachments();
        if listed.is_empty() {
            return Ok(Vec::new());
        }
        let index = self.mk.asset_index();
        let mut here = std::collections::HashSet::new();
        let mut same = std::collections::HashSet::new();
        for row in self.store.all_attachments()? {
            same.insert(index.fingerprint(&row.sha256));
            here.insert(row.id);
        }
        Ok(listed
            .into_iter()
            .filter(|a| {
                a.fits()
                    && !here.contains(&a.id)
                    && !same.contains(&a.fingerprint)
                    && self.store.note(&a.note).is_ok()
            })
            .collect())
    }

    /// The files on their way here ([`Self::awaited_files`]), each id with
    /// the note it belongs to.
    pub(crate) fn awaited_by_note(&self) -> Result<std::collections::BTreeMap<String, String>> {
        Ok(self
            .awaited_files()?
            .into_iter()
            .map(|a| (a.id, a.note))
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

    /// The bytes a copy saved outside the vault gets (phase 14 deliverable
    /// 5): by default the clean copy ([`qn_leitor::clean_pdf`], made in the
    /// isolated reader), without
    /// scripts, actions run on opening, forms, links or embedded files;
    /// the original only when `clean` is false, which the window offers
    /// with a warning. [`AttachmentError::CannotClean`] when no clean copy
    /// can be made.
    ///
    /// > Analogy: a package handed over with its leaflets, stickers and
    /// > hidden pockets taken out, keeping only the pages to read.
    ///
    /// An image was cleaned when it was kept; its clean copy is it read and
    /// written again all the same, so a file kept by an older version, or
    /// by a device that skipped the check, still leaves the vault plain.
    pub fn attachment_copy(&self, id: &str, clean: bool) -> Result<(AttachmentInfo, Vec<u8>)> {
        let (info, bytes) = self.attachment_file(id)?;
        if !clean {
            return Ok((info, bytes));
        }
        // The opened original is wiped once the copy is made, or refused.
        let bytes = zeroize::Zeroizing::new(bytes);
        let copy = if info.mime == PNG_MIME {
            qn_imagem::sanitize(&bytes).map_err(|_| AttachmentError::CannotClean)?
        } else {
            qn_leitor::clean_pdf(&bytes).ok_or(AttachmentError::CannotClean)?
        };
        Ok((info, copy))
    }

    /// Erases an attachment for good, here and (through the manifest) on
    /// the account's other devices. The manifest goes first, as for a
    /// note: if it cannot be written the file is still here and the
    /// removal can be tried again. If the file then cannot be erased here,
    /// the manifest takes it back, so the other devices do not erase a
    /// file this one still keeps.
    ///
    /// On the server, the file's document (its pieces) is queued for
    /// deletion in the same transaction that stores the manifest change,
    /// as when a note is erased, and goes once that change is all on the
    /// server (see `Workspace::deletes_owed`). Before v0.9.58 it stayed on
    /// the server and used the account's space for good (phase 14,
    /// deliverable 1).
    pub fn remove_attachment(&mut self, id: &str) -> Result<()> {
        let row = self.store.attachment(id)?;
        self.ensure_writable(&row.note_id)?;
        let entry = self.manifest_attachment(&row)?;
        let doc = self.asset_doc(id).0;
        // It waits for the index change even when deletions go first: our
        // other devices learn it went only from that change.
        let owed = self.server_deletes_queued(&[doc], true)?;
        self.write_manifest_with(
            |_, m| m.remove_attachment(id),
            |st| match &owed {
                Some(bytes) => st.set_meta(crate::sync::PENDING_DELETES, bytes),
                None => Ok(()),
            },
        )?;
        if let Err(e) = self.store.delete_attachment(id) {
            // If putting the entry back fails too, that error goes up
            // instead; the state still converges, because the next
            // projection of the manifest erases a local file it does not
            // list (`project_attachments`), here as on the other devices.
            // Listed again, so its pieces stay on the server too: the
            // deletion owed is cancelled in the same transaction that puts
            // the entry back, so a crash between the two cannot leave the
            // file listed with its server copy still due to go.
            let left = self.server_deletes_without(doc)?;
            self.write_manifest_with(
                |_, m| m.put_attachment(&entry),
                |st| match &left {
                    Some(owed) => crate::sync::store_pending_deletes(st, owed.as_deref()),
                    None => Ok(()),
                },
            )?;
            return Err(e.into());
        }
        // Nothing left to read in its document.
        self.store.reset_cursor(&doc.0)?;
        Ok(())
    }

    /// What the manifest says of a kept file, for the account's other
    /// devices: its wrapped key and a fingerprint that takes a key, never
    /// the plain SHA-256.
    pub(crate) fn manifest_attachment(&self, row: &AttachmentRow) -> Result<ManifestAttachment> {
        let key = String::from_utf8(row.key.clone()).map_err(|_| AttachmentError::Damaged)?;
        Ok(ManifestAttachment {
            id: row.id.clone(),
            note: row.note_id.clone(),
            name: row.name.clone(),
            mime: row.mime.clone(),
            size: row.size,
            doi: row.doi.clone(),
            key,
            fingerprint: self.mk.asset_index().fingerprint(&row.sha256),
            pieces: piece_count(row.size),
            created: row.created_at,
        })
    }

    /// Files the manifest lists that this device keeps under another id:
    /// the same file added on two devices at once is listed twice and kept
    /// here once (see [`Workspace::finish_attachment`]). Each comes with
    /// the row it is kept as.
    pub(crate) fn listed_copies(&self) -> Result<Vec<(ManifestAttachment, AttachmentRow)>> {
        let listed = self.manifest.attachments();
        if listed.is_empty() {
            return Ok(Vec::new());
        }
        let index = self.mk.asset_index();
        let kept: std::collections::HashMap<String, AttachmentRow> = self
            .store
            .all_attachments()?
            .into_iter()
            .map(|row| (index.fingerprint(&row.sha256), row))
            .collect();
        Ok(listed
            .into_iter()
            .filter(|entry| self.store.attachment(&entry.id).is_err())
            .filter_map(|entry| {
                let row = kept.get(&entry.fingerprint)?.clone();
                Some((entry, row))
            })
            .collect())
    }

    /// For a server or account that never had them, queues the pieces of
    /// each listed copy: the file kept here, sealed again under the copy's
    /// own key and id, so another device that keeps only that id can open
    /// it, also once the id kept here is gone. A copy that does not open
    /// with this vault's keys, or whose file does not match what it lists,
    /// is left out: no device of the account could open it either.
    pub(crate) fn queue_listed_copies(&mut self) -> Result<()> {
        self.queue_copies(None).map(|_| ())
    }

    /// Queues again the pieces of the one listed copy `id`, whose document
    /// the server emptied (protocol 13). Returns whether there was such a
    /// copy to queue: `false` when `id` is no longer listed, or is kept
    /// here under its own id, or cannot be sealed (see
    /// [`Workspace::queue_listed_copies`]).
    pub(crate) fn queue_copy(&mut self, id: &str) -> Result<bool> {
        Ok(self.queue_copies(Some(id))? > 0)
    }

    /// The shared body of [`Workspace::queue_listed_copies`] and
    /// [`Workspace::queue_copy`]: every listed copy, or only `only`, sealed
    /// and queued in one transaction. Returns how many were queued.
    fn queue_copies(&mut self, only: Option<&str>) -> Result<usize> {
        let mut sealed: Vec<(String, Vec<Vec<u8>>)> = Vec::new();
        for (entry, kept) in self.listed_copies()? {
            if only.is_some_and(|id| id != entry.id) {
                continue;
            }
            let Ok(wrapped) = serde_json::from_str::<WrappedAssetKey>(&entry.key) else {
                continue;
            };
            if wrapped.asset_id != entry.id {
                continue;
            }
            let Ok(key) = wrapped.unwrap(&self.mk) else {
                continue;
            };
            let bytes = zeroize::Zeroizing::new(self.attachment_file(&kept.id)?.1);
            if bytes.len() as u64 != entry.size {
                continue;
            }
            let pieces = key.seal_file(&entry.id, &bytes)?;
            if pieces.len() as u32 != entry.pieces {
                continue;
            }
            sealed.push((entry.id, pieces));
        }
        if sealed.is_empty() {
            return Ok(0);
        }
        self.store.transaction(|st| {
            for (id, pieces) in &sealed {
                st.put_copy_pieces(id, pieces)?;
            }
            Ok(())
        })?;
        Ok(sealed.len())
    }

    /// Keeps a file whose sealed pieces came from another device, once all
    /// of them are here and its note is. Returns the note when the file
    /// was kept.
    ///
    /// The file is opened and checked before it is kept: its key must be
    /// the one wrapped for this file, the pieces must open in their places
    /// (each one names the file, its place and how many pieces there are),
    /// and the file must have the size and the keyed fingerprint the
    /// manifest gives, and be a PDF. A file that fails is dropped and
    /// reported as [`AttachmentError::Damaged`]. The same file kept here
    /// already (under another id) is not kept twice.
    pub(crate) fn finish_attachment(
        &mut self,
        entry: &ManifestAttachment,
    ) -> Result<Option<String>> {
        if self.store.attachment(&entry.id).is_ok() {
            self.store.drop_inbox(&entry.id)?;
            return Ok(None);
        }
        // Counted first: the pieces are read only once they are all here.
        if self.store.inbox_count(&entry.id)? < entry.pieces
            || self.store.note(&entry.note).is_err()
        {
            return Ok(None);
        }
        let pieces = self.store.inbox_pieces(&entry.id)?;
        let damaged = |ws: &Self| -> Result<Option<String>> {
            ws.store.drop_inbox(&entry.id)?;
            Err(AttachmentError::Damaged.into())
        };
        let in_place = pieces
            .iter()
            .enumerate()
            .all(|(i, (seq, total, _))| *seq as usize == i && *total == entry.pieces);
        if !in_place || pieces.len() != entry.pieces as usize {
            return damaged(self);
        }
        let Ok(wrapped) = serde_json::from_str::<WrappedAssetKey>(&entry.key) else {
            return damaged(self);
        };
        if wrapped.asset_id != entry.id {
            return damaged(self);
        }
        let Ok(key) = wrapped.unwrap(&self.mk) else {
            return damaged(self);
        };
        let sealed: Vec<Vec<u8>> = pieces.into_iter().map(|(_, _, p)| p).collect();
        let Ok(bytes) = key.open_file(&entry.id, &sealed) else {
            return damaged(self);
        };
        let sha256 = file_fingerprint(&bytes);
        if bytes.len() as u64 != entry.size
            || self.mk.asset_index().fingerprint(&sha256) != entry.fingerprint
            || check_listed(&entry.mime, &bytes).is_err()
        {
            return damaged(self);
        }
        if self.store.attachment_by_sha256(&sha256)?.is_some() {
            // Not kept twice. Its pieces are fetched again from the start
            // if the copy kept here goes away while this one stays listed.
            // The cursor goes back first: if that fails, the pieces stay in
            // the inbox and the next session tries again.
            let (doc, _) = self.asset_doc(&entry.id);
            self.store.reset_cursor(&doc.0)?;
            self.store.drop_inbox(&entry.id)?;
            return Ok(None);
        }
        let row = AttachmentRow {
            id: entry.id.clone(),
            note_id: entry.note.clone(),
            name: clean_name(&entry.name),
            // Only the two types `check_listed` lets through come here.
            mime: entry.mime.clone(),
            size: entry.size,
            sha256,
            doi: entry.doi.as_deref().and_then(normalize_doi),
            key: entry.key.as_bytes().to_vec(),
            created_at: entry.created,
        };
        self.store.put_received_attachment(&row, &sealed)?;
        Ok(Some(entry.note.clone()))
    }

    /// Refuses to attach a file to `note_id` unless it is a document note,
    /// out of the trash, that this vault may change (checked in that order).
    fn require_attachable(&self, note_id: &str) -> Result<()> {
        let row = self.store.note(note_id)?;
        if row.kind != NoteKind::Doc {
            return Err(AttachmentError::WrongNote.into());
        }
        if row.trashed_at.is_some() {
            return Err(AttachmentError::InTrash.into());
        }
        self.ensure_writable(note_id)
    }

    /// Reads a PDF's details unless the vault already keeps these very
    /// bytes (checked first, before reading the file) or, by its DOI, a PDF
    /// of the same article. [`AttachmentError::ReaderFailed`] when the
    /// reader failed: keeping the file then would keep it as one with no
    /// DOI, and the same article could be kept twice.
    fn read_unless_kept(&mut self, bytes: &[u8]) -> Result<Unkept> {
        let sha = file_fingerprint(bytes);
        if let Some(found) = self.already_kept(&sha, None)? {
            return Ok(Unkept::Kept(found));
        }
        let details = self.read_details(bytes)?;
        let doi = normalize_doi(&details.reference.doi);
        if let Some(found) = self.already_kept(&sha, doi.as_deref())? {
            return Ok(Unkept::Kept(found));
        }
        Ok(Unkept::New(sha, details, doi))
    }

    /// A PDF's details from the isolated reader, or
    /// [`AttachmentError::ReaderFailed`] when the reader failed.
    // `self` is used only by the test hook.
    #[cfg_attr(not(test), allow(clippy::unused_self))]
    fn read_details(&mut self, bytes: &[u8]) -> Result<qn_cite::PdfDetails> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_pdf_reader) {
            return Err(AttachmentError::ReaderFailed.into());
        }
        Ok(qn_leitor::try_read_pdf(bytes).ok_or(AttachmentError::ReaderFailed)?)
    }

    /// What the vault already keeps for this file (`doi` = `None`) or for
    /// this article.
    fn already_kept(&mut self, sha: &str, doi: Option<&str>) -> Result<Option<PdfAdded>> {
        let (found, same_file) = match doi {
            None => (self.store.attachment_by_sha256(sha)?, true),
            Some(doi) => (self.store.attachment_by_doi(doi)?, false),
        };
        let Some(found) = found else { return Ok(None) };
        // Shown as kept, so it must reach the other devices too.
        self.list_left_out(&found)?;
        Ok(Some(PdfAdded::AlreadyKept {
            note: self.store.note(&found.note_id)?.into(),
            attachment: found.into(),
            same_file,
        }))
    }

    /// Writes the manifest entry of a file of one of our own notes that is
    /// kept here but not listed (see [`Workspace::keep`]). A file already
    /// listed, or one on a note shared with us (listed in its owner's
    /// manifest, never ours), is left as it is.
    fn list_left_out(&mut self, row: &AttachmentRow) -> Result<()> {
        if self.manifest.attachment(&row.id).is_some()
            || self.store.note_owner(&row.note_id)?.is_some()
        {
            return Ok(());
        }
        let entry = self.manifest_attachment(row)?;
        self.write_manifest(|_, m| m.put_attachment(&entry))
    }

    /// Seals and keeps the file on `note_id`.
    fn keep(
        &mut self,
        note_id: &str,
        name: &str,
        bytes: &[u8],
        sha256: String,
        doi: Option<String>,
        mime: &str,
    ) -> Result<AttachmentInfo> {
        let id = new_id();
        let key = AssetKey::generate()?;
        let pieces = key.seal_file(&id, bytes)?;
        let wrapped = serde_json::to_vec(&key.wrap(&self.mk, &id)?)?;
        let row = AttachmentRow {
            id,
            note_id: note_id.to_string(),
            name: clean_name(name),
            mime: mime.into(),
            size: bytes.len() as u64,
            sha256,
            doi,
            key: wrapped,
            created_at: now_ms(),
        };
        self.store.put_attachment(&row, &pieces)?;
        // The account's other devices learn of it through the manifest. If
        // that cannot be written, the file is not kept either, so it is
        // never here without being listed there.
        let listed = self
            .manifest_attachment(&row)
            .and_then(|entry| self.write_manifest(|_, m| m.put_attachment(&entry)));
        if let Err(e) = listed {
            let _ = self.store.delete_attachment(&row.id);
            return Err(e);
        }
        Ok(row.into())
    }
}

/// Refuses a file over the size limit or one that is not a PDF.
fn check_pdf(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(AttachmentError::TooLarge.into());
    }
    if !qn_cite::looks_like_pdf(bytes) {
        return Err(AttachmentError::NotPdf.into());
    }
    Ok(())
}

/// Refuses an image another device listed unless it is already in the
/// clean form this app writes ([`qn_imagem::sanitize`] gives it back byte
/// for byte): one with metadata or hidden blocks was never cleaned, so it
/// is not kept.
fn check_clean_image(bytes: &[u8]) -> Result<()> {
    let clean = zeroize::Zeroizing::new(clean_image(bytes)?);
    if clean.as_slice() != bytes {
        return Err(AttachmentError::Damaged.into());
    }
    Ok(())
}

/// The image read strictly and written again, or why it was refused.
fn clean_image(bytes: &[u8]) -> Result<Vec<u8>> {
    qn_imagem::sanitize(bytes).map_err(image_error)
}

/// What the window is told when an image is refused: too large, or not an
/// image the app keeps (the reason inside stays in the log of the test
/// that finds it; the person needs only to know to send another picture).
fn image_error(e: qn_imagem::ImageError) -> CoreError {
    match e {
        qn_imagem::ImageError::TooLarge => AttachmentError::TooLarge.into(),
        _ => AttachmentError::NotImage.into(),
    }
}

/// Checks a file another device listed against the type the manifest
/// gives it: a PDF, or an image already in the clean form. Any other type is
/// refused, so a device that writes something else never gets it kept here.
fn check_listed(mime: &str, bytes: &[u8]) -> Result<()> {
    match mime {
        PDF_MIME => check_pdf(bytes),
        PNG_MIME => check_clean_image(bytes),
        _ => Err(AttachmentError::Damaged.into()),
    }
}

/// The name an image is kept under: the name it came with, its ending
/// changed to ".png", since that is what is kept. The stem is cut first so
/// the ending always fits within [`MAX_NAME`].
fn png_name(name: &str) -> String {
    let base = clean_name_or(name, "imagem.png");
    let stem = match base.rsplit_once('.') {
        Some((stem, _)) if !stem.trim().is_empty() => stem,
        // Only an ending, like ".webp": the image gets the plain name.
        Some(_) => "imagem",
        None => base.as_str(),
    };
    let stem: String = stem.chars().take(MAX_NAME - ".png".len()).collect();
    format!("{}.png", stem.trim_end())
}

/// The name stored for where a DOI was found.
fn doi_source_name(s: DoiSource) -> &'static str {
    match s {
        DoiSource::Metadata => "metadata",
    }
}

/// The file's own name, without any folder in front, control characters,
/// marks that turn the text's direction or a name too long to show;
/// "artigo.pdf" when nothing is left.
fn clean_name(name: &str) -> String {
    clean_name_or(name, "artigo.pdf")
}

/// [`clean_name`], with `fallback` for a name that cleans down to nothing.
fn clean_name_or(name: &str, fallback: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && !turns_direction(*c))
        .take(MAX_NAME)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() || clean == "." || clean == ".." {
        fallback.into()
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
pub(crate) mod tests {
    use super::*;
    use crate::KdfParams;
    use lopdf::content::{Content, Operation};
    use lopdf::{Document, Object, Stream, dictionary};

    pub(crate) const PASSWORD: &str = "senha-de-teste-longa";

    /// A new vault in `dir`, made fast for tests.
    pub(crate) fn ws(dir: &std::path::Path) -> Workspace {
        Workspace::create(dir, PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0
    }

    /// A one-page PDF. `xmp` is put in the catalog; `pad` makes two files
    /// with the same details differ.
    pub(crate) fn pdf(title: &str, doi: Option<&str>, pad: &str) -> Vec<u8> {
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
    fn a_carried_pdf_is_kept_beside_another_file_of_the_same_article() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let here = pdf(
            "Insulin in type 2 diabetes",
            Some("10.1000/CARRY.1"),
            "aqui",
        );
        kept(w.attach_pdf(&note, "aqui.pdf", &here).unwrap());
        assert_eq!(count(&w, &note), 1);
        // The other device had another file of the same article: it comes
        // along as its own file, not swapped for the one already here.
        let there = pdf("Insulin in type 2 diabetes", Some("10.1000/CARRY.1"), "la");
        w.attach_carried(&note, "la.pdf", &there).unwrap();
        assert_eq!(count(&w, &note), 2);
        let files: Vec<Vec<u8>> = w
            .attachments(&note)
            .unwrap()
            .iter()
            .map(|f| w.attachment_file(&f.id).unwrap().1)
            .collect();
        assert!(files.contains(&here) && files.contains(&there));
        // The very same bytes again (an interrupted carry run twice) add
        // nothing.
        w.attach_carried(&note, "la.pdf", &there).unwrap();
        assert_eq!(count(&w, &note), 2);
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

    /// Phase 14 deliverable 5: a copy saved outside the vault is clean by
    /// default (no script run on opening, no embedded file), keeps the
    /// pages to read, and the original comes back only when asked for; a
    /// file no clean copy can be made of says so.
    #[test]
    fn a_saved_copy_is_clean_unless_the_original_is_asked_for() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let mut doc = Document::load_mem(&pdf_printing("Texto do artigo")).unwrap();
        let script = doc.add_object(dictionary! {
            "S" => "JavaScript", "JS" => Object::string_literal("app.alert('oi')"),
        });
        let embedded = doc.add_object(Stream::new(dictionary! {}, b"MZ programa".to_vec()));
        // A script in a page's presentation steps, a navigation node's action.
        let step = doc.add_object(dictionary! {
            "S" => "JavaScript", "JS" => Object::string_literal("passo_escondido()"),
        });
        let first = *doc.get_pages().values().next().unwrap();
        let node = dictionary! { "Type" => "NavNode", "NA" => step };
        doc.get_object_mut(first)
            .and_then(Object::as_dict_mut)
            .unwrap()
            .set("PresSteps", node);
        let catalog = doc.catalog_mut().unwrap();
        catalog.set("OpenAction", script);
        catalog.set("AF", vec![Object::Reference(embedded)]);
        let mut hostile = Vec::new();
        doc.save_to(&mut hostile).unwrap();
        let (_, att, _) = kept(w.add_pdf(None, "a.pdf", &hostile).unwrap());

        let (info, original) = w.attachment_copy(&att.id, false).unwrap();
        assert_eq!(info.id, att.id);
        assert_eq!(original, hostile);
        let (_, clean) = w.attachment_copy(&att.id, true).unwrap();
        for bad in [
            &b"JavaScript"[..],
            b"OpenAction",
            b"MZ programa",
            b"passo_escondido",
        ] {
            assert!(contains(&original, bad));
            assert!(!contains(&clean, bad), "{}", String::from_utf8_lossy(bad));
        }
        assert!(qn_cite::first_pages_text(&clean, 1, 1000).contains("Texto do artigo"));

        // A file that is a PDF only by its first bytes has no clean copy.
        let (_, broken, _) = kept(w.add_pdf(None, "b.pdf", b"%PDF-1.5\nnada aqui").unwrap());
        assert!(matches!(
            w.attachment_copy(&broken.id, true).unwrap_err(),
            CoreError::Attachment(AttachmentError::CannotClean)
        ));
        assert!(w.attachment_copy(&broken.id, false).is_ok());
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
    fn a_file_that_cannot_be_erased_here_stays_on_the_list_for_the_other_devices() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &pdf("", None, "a")).unwrap());
        w.store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_erase BEFORE DELETE ON attachments \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(w.remove_attachment(&att.id).is_err());
        assert_eq!(count(&w, &note.id), 1);
        assert!(w.manifest.attachment(&att.id).is_some());

        // Once the file can be erased, removing it works as usual.
        w.store()
            .run_sql_for_tests("DROP TRIGGER fail_erase")
            .unwrap();
        w.remove_attachment(&att.id).unwrap();
        assert_eq!(count(&w, &note.id), 0);
        assert!(w.manifest.attachment(&att.id).is_none());
    }

    /// Phase 14, deliverable 1: removing a file queues its document (its
    /// pieces) for deletion on the server, in the same step as the list
    /// change; before v0.9.58 the pieces stayed there and used the account's
    /// space for good. A removal that is undone here queues nothing.
    #[test]
    fn removing_a_file_deletes_its_pieces_on_the_server_too() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (_, att, _) = kept(w.add_pdf(None, "a.pdf", &pdf("", None, "a")).unwrap());
        let doc = w.asset_doc(&att.id).0;
        let owed = |w: &Workspace| -> Vec<[u8; 16]> {
            w.pending_deletes()
                .unwrap()
                .into_iter()
                .map(|p| p.doc)
                .collect()
        };
        w.store()
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_erase BEFORE DELETE ON attachments \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(w.remove_attachment(&att.id).is_err());
        assert!(owed(&w).is_empty(), "the file is listed again, so it stays");
        w.store()
            .run_sql_for_tests("DROP TRIGGER fail_erase")
            .unwrap();
        w.remove_attachment(&att.id).unwrap();
        assert_eq!(owed(&w), vec![doc.0]);
    }

    /// Phase 14, deliverable 1: erasing a note of ours queues its own
    /// document ahead of its files. When deletions go before the index
    /// change (a full index), the note's receipt then reaches our other
    /// devices before any of its files leaves the server, so a connection
    /// that drops in between never leaves the note listed there with a file
    /// that is already gone.
    #[test]
    fn erasing_a_note_queues_it_ahead_of_its_files() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &pdf("", None, "a")).unwrap());
        let (note_doc, ours) = w.note_doc(&note.id).unwrap();
        assert!(ours);
        let file_doc = w.asset_doc(&att.id).0;
        w.trash_note(&note.id).unwrap();
        w.purge_note(&note.id).unwrap();
        let owed: Vec<([u8; 16], bool)> = w
            .pending_deletes()
            .unwrap()
            .into_iter()
            .map(|p| (p.doc, p.behind_index))
            .collect();
        assert_eq!(owed, vec![(note_doc.0, false), (file_doc.0, false)]);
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

    // ------------------------------------------------------------- sync

    use crate::SyncSession;
    use qn_sync_proto::{ClientMsg, Fixed, Item, ItemKind, ServerMsg, asset_salt, doc_id};
    use serde_bytes::ByteBuf;

    /// A PDF big enough for `pieces` sealed pieces.
    fn big_pdf(title: &str, pieces: usize) -> Vec<u8> {
        let bytes = pdf(title, None, &"x".repeat((pieces - 1) * ASSET_CHUNK + 10));
        assert_eq!(piece_count(bytes.len() as u64) as usize, pieces);
        bytes
    }

    fn sha_of(w: &Workspace, id: &str) -> String {
        w.store.attachment(id).unwrap().sha256
    }

    /// The pieces this poll sends for one file, as `(update id, blob)`.
    fn pushes(out: &[ClientMsg], doc: qn_sync_proto::DocId) -> Vec<([u8; 16], Vec<u8>)> {
        out.iter()
            .filter_map(|m| match m {
                ClientMsg::Push {
                    doc: d,
                    update,
                    data,
                    kind: ItemKind::Data,
                } if *d == doc => Some((update.0, data.to_vec())),
                _ => None,
            })
            .collect()
    }

    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn a_kept_file_is_listed_for_the_other_devices_without_its_plain_hash() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &big_pdf("Listed", 3)).unwrap());
        let sha = sha_of(&w, &att.id);
        let entry = w.manifest.attachment(&att.id).unwrap();
        assert_eq!(entry.note, note.id);
        assert_eq!(entry.pieces, 3);
        assert_eq!(entry.size, att.size);
        assert_ne!(entry.fingerprint, sha);
        assert_eq!(entry.fingerprint, w.mk.asset_index().fingerprint(&sha));
        let wrapped: WrappedAssetKey = serde_json::from_str(&entry.key).unwrap();
        assert_eq!(wrapped.asset_id, att.id);
        // Not even the sealed manifest holds the plain hash.
        for u in w.store.unsynced_manifest(10_000).unwrap() {
            assert!(!contains(&u.data, sha.as_bytes()));
        }

        // Removing the file removes it from the list too.
        w.remove_attachment(&att.id).unwrap();
        assert!(w.manifest.attachment(&att.id).is_none());

        // Erasing a note takes its files off the list with it.
        let (note, att, _) = kept(w.add_pdf(None, "b.pdf", &pdf("Erased", None, "b")).unwrap());
        assert!(w.manifest.attachment(&att.id).is_some());
        w.trash_note(&note.id).unwrap();
        w.purge_note(&note.id).unwrap();
        assert!(w.manifest.attachment(&att.id).is_none());
    }

    #[test]
    fn files_kept_before_they_travelled_are_listed_once_on_open() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (_, att, _) = kept(w.add_pdf(None, "a.pdf", &pdf("Old", None, "a")).unwrap());
        // As a vault from before: the file is here, the list knows nothing.
        w.write_manifest(|_, m| m.remove_attachment(&att.id))
            .unwrap();
        w.store.delete_meta("attachments_backfilled").unwrap();
        drop(w);
        let w = Workspace::unlock(d.path(), PASSWORD).unwrap();
        assert!(w.manifest.attachment(&att.id).is_some());
        assert_eq!(w.attachment_file(&att.id).unwrap().0.id, att.id);
    }

    #[test]
    fn pieces_go_up_a_few_at_a_time_under_keyed_names() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (_, att, _) = kept(w.add_pdf(None, "a.pdf", &big_pdf("Six", 6)).unwrap());
        let sha = sha_of(&w, &att.id);
        let raw_sha: Vec<u8> = (0..32)
            .map(|i| u8::from_str_radix(&sha[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let doc = doc_id(&w.account(), &asset_salt(&att.id));
        let mut s = SyncSession::ready_for_tests();
        let out = w.sync_poll(&mut s).unwrap();
        assert!(out.iter().any(|m| matches!(m, ClientMsg::Subscribe { docs }
            if docs.iter().any(|d| d.doc == doc && d.salt == Some(asset_salt(&att.id))))));
        let first = pushes(&out, doc);
        assert_eq!(first.len(), 4, "only a few pieces at once");
        let index = w.mk.asset_index();
        for (i, (id, blob)) in first.iter().enumerate() {
            assert_eq!(*id, index.piece_id(&att.id, i as u32));
            let (place, total, _) = qn_crypto::split_piece(blob).unwrap();
            assert_eq!((place, total), (i as u32, 6));
            assert!(!contains(blob, sha.as_bytes()) && !contains(blob, &raw_sha));
        }
        // A second poll sends nothing more while those are on their way.
        assert!(pushes(&w.sync_poll(&mut s).unwrap(), doc).is_empty());

        // Each answer frees a slot for the next piece, until all are up.
        let mut sent = first.len();
        let mut queue: Vec<[u8; 16]> = first.iter().map(|(id, _)| *id).collect();
        let mut seq = 0;
        while let Some(id) = queue.pop() {
            seq += 1;
            let out = w
                .sync_handle(
                    &mut s,
                    ServerMsg::Ack {
                        doc,
                        update: Fixed(id),
                        seq,
                        duplicate: false,
                    },
                )
                .unwrap();
            for (id, _) in pushes(&out, doc) {
                sent += 1;
                queue.push(id);
            }
        }
        assert_eq!(sent, 6);
        assert!(w.store.unpushed_pieces(100).unwrap().is_empty());
        // What this device sent is not fetched back on the next connection.
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 6);

        // A new connection does not follow a file that is all up.
        let s = {
            let mut s = SyncSession::ready_for_tests();
            w.sync_poll(&mut s).unwrap();
            s
        };
        assert!(!s.followed_for_tests().contains(&doc));
    }

    /// As if another device had added the same file at the same moment:
    /// listed again under an id and key of its own, kept here once. Returns
    /// the twin's id and key.
    fn list_twin(w: &mut Workspace, of: &str) -> (String, AssetKey) {
        let key = AssetKey::generate().unwrap();
        let id = new_id();
        let mut entry = w.manifest.attachment(of).unwrap();
        entry.id = id.clone();
        entry.key = serde_json::to_string(&key.wrap(&w.mk, &id).unwrap()).unwrap();
        w.write_manifest(|_, m| m.put_attachment(&entry)).unwrap();
        (id, key)
    }

    #[test]
    fn a_file_listed_twice_reaches_a_new_server_under_both_ids() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let bytes = big_pdf("Twice", 3);
        let (_, att, _) = kept(w.add_pdf(None, "a.pdf", &bytes).unwrap());
        w.enable_sync("ws://127.0.0.1:1/v1/sync").unwrap();
        let (twin, key) = list_twin(&mut w, &att.id);
        // Only one copy is kept, so nothing of the twin's waits to be sent.
        assert!(w.store.copies_to_push().unwrap().is_empty());
        assert!(w.store.attachment(&twin).is_err());

        // A new server has neither file: the twin's pieces are sealed again
        // from the copy kept here, under its own key and id.
        w.enable_sync("ws://127.0.0.1:2/v1/sync").unwrap();
        assert_eq!(w.store.copies_to_push().unwrap(), vec![twin.clone()]);
        let doc = doc_id(&w.account(), &asset_salt(&twin));
        let mut s = SyncSession::ready_for_tests();
        let out = w.sync_poll(&mut s).unwrap();
        assert!(s.followed_for_tests().contains(&doc));
        let mut sent = pushes(&out, doc);
        let index = w.mk.asset_index();
        let mut seq = 0;
        let mut queue: Vec<[u8; 16]> = sent.iter().map(|(id, _)| *id).collect();
        while let Some(id) = queue.pop() {
            seq += 1;
            assert!(seq <= 3, "a piece the server has is not sent again");
            let out = w
                .sync_handle(
                    &mut s,
                    ServerMsg::Ack {
                        doc,
                        update: Fixed(id),
                        seq,
                        duplicate: false,
                    },
                )
                .unwrap();
            let more = pushes(&out, doc);
            queue.extend(more.iter().map(|(id, _)| *id));
            sent.extend(more);
        }
        assert_eq!(sent.len(), 3);
        let mut pieces = vec![Vec::new(); 3];
        for (id, blob) in &sent {
            let (place, total, sealed) = qn_crypto::split_piece(blob).unwrap();
            assert_eq!(total, 3);
            assert_eq!(*id, index.piece_id(&twin, place));
            pieces[place as usize] = sealed.to_vec();
        }
        // A device that keeps only the twin opens it as the file.
        assert_eq!(key.open_file(&twin, &pieces).unwrap(), bytes);
        // Once the server has them they go, and nothing follows the twin.
        assert!(w.store.copies_to_push().unwrap().is_empty());
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        assert!(!s.followed_for_tests().contains(&doc));

        // A twin taken off the list meanwhile is not sent.
        w.enable_sync("ws://127.0.0.1:3/v1/sync").unwrap();
        assert_eq!(w.store.copies_to_push().unwrap(), vec![twin.clone()]);
        w.write_manifest(|_, m| m.remove_attachment(&twin)).unwrap();
        let mut s = SyncSession::ready_for_tests();
        let out = w.sync_poll(&mut s).unwrap();
        assert!(pushes(&out, doc).is_empty());
        assert!(w.store.copies_to_push().unwrap().is_empty());
    }

    #[test]
    fn a_copy_queued_halfway_keeps_what_was_queued_before() {
        let d = tempfile::tempdir().unwrap();
        let w = ws(d.path());
        w.store.put_copy_pieces("b", &[b"r0".to_vec()]).unwrap();
        w.store
            .run_sql_for_tests(
                "CREATE TRIGGER no_second_piece BEFORE INSERT ON attachment_copies
                 WHEN new.seq = 1 BEGIN SELECT RAISE(ABORT, 'full disk'); END;",
            )
            .unwrap();
        // Alone and inside a transaction, a failed put undoes its delete.
        assert!(
            w.store
                .put_copy_pieces("b", &[b"s0".to_vec(), b"s1".to_vec()])
                .is_err()
        );
        let mut w = w;
        assert!(
            w.store
                .transaction(|st| st.put_copy_pieces("b", &[b"t0".to_vec(), b"t1".to_vec()]))
                .is_err()
        );
        assert_eq!(w.store.copy_pieces(10).unwrap(), vec![("b".into(), 0, 1)]);
        assert_eq!(w.store.copy_piece("b", 0).unwrap(), b"r0");
    }

    /// Takes the file off this device as if it had never come, keeping it
    /// in the manifest, and returns its sealed pieces as the server would
    /// send them.
    fn send_back(w: &mut Workspace, id: &str) -> Vec<Item> {
        let pieces = w.store.attachment_pieces(id).unwrap();
        let total = pieces.len() as u32;
        w.store.delete_attachment(id).unwrap();
        pieces
            .iter()
            .enumerate()
            .map(|(i, p)| Item {
                seq: i as u64 + 1,
                data: ByteBuf::from(qn_crypto::piece_blob(i as u32, total, p)),
                kind: ItemKind::Data,
            })
            .collect()
    }

    fn follow(w: &mut Workspace, id: &str) -> (SyncSession, qn_sync_proto::DocId) {
        let doc = doc_id(&w.account(), &asset_salt(id));
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        assert!(s.followed_for_tests().contains(&doc));
        (s, doc)
    }

    fn deliver(
        w: &mut Workspace,
        s: &mut SyncSession,
        doc: qn_sync_proto::DocId,
        items: Vec<Item>,
    ) {
        w.sync_handle(
            s,
            ServerMsg::Updates {
                doc,
                items,
                live: false,
            },
        )
        .unwrap();
    }

    #[test]
    fn a_file_that_comes_in_pieces_is_kept_once_all_are_here() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let bytes = big_pdf("Arrives", 3);
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &bytes).unwrap());
        let mut items = send_back(&mut w, &att.id);
        let (mut s, doc) = follow(&mut w, &att.id);
        let last = items.pop().unwrap();
        deliver(&mut w, &mut s, doc, items);
        assert!(
            w.store.attachment(&att.id).is_err(),
            "waits for every piece"
        );
        assert!(s.take_changes().attachments.is_empty());
        deliver(&mut w, &mut s, doc, vec![last]);
        let changes = s.take_changes();
        assert!(changes.errors.is_empty(), "{:?}", changes.errors);
        assert!(changes.attachments.contains(&note.id));
        let (info, back) = w.attachment_file(&att.id).unwrap();
        assert_eq!(back, bytes);
        assert_eq!(info.name, "a.pdf");
        // Its pieces are on the server already, and the inbox is empty.
        assert!(w.store.unpushed_pieces(10).unwrap().is_empty());
        assert!(w.store.inbox_attachments().unwrap().is_empty());
    }

    #[test]
    fn pieces_out_of_place_or_from_another_file_are_never_kept() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (_, att, _) = kept(w.add_pdf(None, "a.pdf", &big_pdf("Moved", 2)).unwrap());
        let mut items = send_back(&mut w, &att.id);
        // The two pieces swap places.
        let a = qn_crypto::split_piece(&items[0].data).unwrap().2.to_vec();
        let b = qn_crypto::split_piece(&items[1].data).unwrap().2.to_vec();
        items[0].data = ByteBuf::from(qn_crypto::piece_blob(0, 2, &b));
        items[1].data = ByteBuf::from(qn_crypto::piece_blob(1, 2, &a));
        let (mut s, doc) = follow(&mut w, &att.id);
        deliver(&mut w, &mut s, doc, items);
        let changes = s.take_changes();
        assert_eq!(changes.errors.len(), 1, "{:?}", changes.errors);
        assert!(changes.attachments.is_empty());
        assert!(w.store.attachment(&att.id).is_err());
        assert!(w.store.inbox_attachments().unwrap().is_empty());

        // A piece claiming another count, or too big, is skipped.
        let d2 = tempfile::tempdir().unwrap();
        let mut w = ws(d2.path());
        let (_, att, _) = kept(w.add_pdf(None, "b.pdf", &pdf("Count", None, "c")).unwrap());
        let items = send_back(&mut w, &att.id);
        let sealed = qn_crypto::split_piece(&items[0].data).unwrap().2.to_vec();
        let (mut s, doc) = follow(&mut w, &att.id);
        let bad = vec![
            Item {
                seq: 1,
                data: ByteBuf::from(qn_crypto::piece_blob(0, 2, &sealed)),
                kind: ItemKind::Data,
            },
            Item {
                seq: 2,
                data: ByteBuf::from(qn_crypto::piece_blob(
                    0,
                    1,
                    &std::iter::repeat_n(0u8, MAX_SEALED_PIECE + 1).collect::<Vec<_>>(),
                )),
                kind: ItemKind::Data,
            },
        ];
        deliver(&mut w, &mut s, doc, bad);
        let errors = s.take_changes().errors;
        assert_eq!(errors.len(), 2, "{errors:?}");
        // Each was turned away as a piece, before anything was opened.
        assert!(
            errors
                .iter()
                .all(|e| e.contains("a piece of an attached file")),
            "{errors:?}"
        );
        assert!(w.store.inbox_attachments().unwrap().is_empty());
        // The real piece still makes the file.
        deliver(
            &mut w,
            &mut s,
            doc,
            vec![Item {
                seq: 3,
                data: ByteBuf::from(qn_crypto::piece_blob(0, 1, &sealed)),
                kind: ItemKind::Data,
            }],
        );
        assert!(w.store.attachment(&att.id).is_ok());
    }

    #[test]
    fn a_file_dropped_as_a_twin_comes_again_once_its_twin_is_removed() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let bytes = pdf("Twins", None, "t");
        let (_, first, _) = kept(w.add_pdf(None, "a.pdf", &bytes).unwrap());
        let items = send_back(&mut w, &first.id);
        let (mut s, doc) = follow(&mut w, &first.id);
        // Meanwhile the same file is kept here under another id.
        let (_, twin, _) = kept(w.add_pdf(None, "b.pdf", &bytes).unwrap());
        deliver(&mut w, &mut s, doc, items.clone());
        assert!(s.take_changes().errors.is_empty());
        assert!(w.store.attachment(&first.id).is_err(), "not kept twice");
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 0);

        // The twin goes away; the first file is still listed and comes again.
        w.remove_attachment(&twin.id).unwrap();
        let (mut s, doc) = follow(&mut w, &first.id);
        deliver(&mut w, &mut s, doc, items);
        let changes = s.take_changes();
        assert!(changes.errors.is_empty(), "{:?}", changes.errors);
        let (_, back) = w.attachment_file(&first.id).unwrap();
        assert_eq!(back, bytes);
    }

    #[test]
    fn a_twin_whose_cursor_cannot_go_back_stays_in_the_inbox() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let bytes = pdf("Twins", None, "t");
        let (_, first, _) = kept(w.add_pdf(None, "a.pdf", &bytes).unwrap());
        let items = send_back(&mut w, &first.id);
        let (mut s, doc) = follow(&mut w, &first.id);
        kept(w.add_pdf(None, "b.pdf", &bytes).unwrap());
        // Putting the cursor back fails once every piece is here.
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_reset BEFORE DELETE ON sync_cursors \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(
            w.sync_handle(
                &mut s,
                ServerMsg::Updates {
                    doc,
                    items,
                    live: false,
                },
            )
            .is_err()
        );
        // The pieces are still here, so nothing is lost.
        assert!(w.store.inbox_attachments().unwrap().contains(&first.id));
        w.store
            .run_sql_for_tests("DROP TRIGGER fail_reset")
            .unwrap();

        // The next session finishes the drop: cursor back, inbox empty.
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        let changes = s.take_changes();
        assert!(changes.errors.is_empty(), "{:?}", changes.errors);
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 0);
        assert!(w.store.inbox_attachments().unwrap().is_empty());
    }

    #[test]
    fn a_file_whose_pieces_all_came_is_kept_when_the_next_session_starts() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let bytes = big_pdf("Stopped", 2);
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &bytes).unwrap());
        let items = send_back(&mut w, &att.id);
        let (mut s, doc) = follow(&mut w, &att.id);
        // Keeping the file fails after the last piece came in.
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER fail_keep BEFORE INSERT ON attachments \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END;",
            )
            .unwrap();
        assert!(
            w.sync_handle(
                &mut s,
                ServerMsg::Updates {
                    doc,
                    items,
                    live: false,
                },
            )
            .is_err()
        );
        assert!(w.store.attachment(&att.id).is_err());
        assert_eq!(w.store.cursor(&doc.0).unwrap(), 2);
        w.store.run_sql_for_tests("DROP TRIGGER fail_keep").unwrap();

        // No piece comes again, but the next session keeps the file.
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        let changes = s.take_changes();
        assert!(changes.errors.is_empty(), "{:?}", changes.errors);
        assert!(changes.attachments.contains(&note.id));
        let (_, back) = w.attachment_file(&att.id).unwrap();
        assert_eq!(back, bytes);
        assert!(w.store.inbox_attachments().unwrap().is_empty());
    }

    fn found() -> qn_cite::Reference {
        qn_cite::Reference {
            title: "Early vasopressin in septic shock".into(),
            authors: vec![qn_cite::Name::new("Ana", "Lima")],
            container: "Journal of Emergency Medicine".into(),
            issued: Some(qn_cite::Date {
                year: 2020,
                month: None,
                day: None,
            }),
            doi: "10.1016/J.JEM.2020.1".into(),
            ..qn_cite::Reference::default()
        }
    }

    #[test]
    fn the_record_and_its_text_are_stored_as_one_change() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, _, _) = kept(
            w.add_pdf(None, "scan_042.pdf", &pdf("", None, "s"))
                .unwrap(),
        );
        let stored = w.store.updates(&note.id).unwrap().len();
        // From here on, a second stored change of the note fails.
        w.store
            .run_sql_for_tests(
                "CREATE TEMP TABLE seen (x INTEGER); \
                 CREATE TEMP TRIGGER once BEFORE INSERT ON note_updates \
                 WHEN (SELECT count(*) FROM seen) >= 1 \
                 BEGIN SELECT RAISE(ABORT, 'falha de teste'); END; \
                 CREATE TEMP TRIGGER count_seen AFTER INSERT ON note_updates \
                 BEGIN INSERT INTO seen VALUES (1); END;",
            )
            .unwrap();
        w.fill_reference(&note.id, &found(), None).unwrap();
        assert_eq!(w.store.updates(&note.id).unwrap().len(), stored + 1);
        let r = w.reference(&note.id).unwrap().unwrap();
        assert_eq!(r.title, "Early vasopressin in septic shock");
        assert_eq!(
            w.read_note(&note.id).unwrap().body,
            crate::library::reference_text(&r)
        );
    }

    #[test]
    fn a_record_named_after_its_file_is_filled_and_its_text_written_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, _, _) = kept(
            w.add_pdf(None, "scan_042.pdf", &pdf("", None, "s"))
                .unwrap(),
        );
        let before = w.reference(&note.id).unwrap().unwrap();
        assert_eq!(before.title, "scan 042");

        let set = w
            .fill_reference(&note.id, &found(), Some("intervention"))
            .unwrap();
        assert_eq!(set, ["title", "authors", "journal", "year", "doi", "study"]);
        let r = w.reference(&note.id).unwrap().unwrap();
        assert_eq!(r.title, "Early vasopressin in septic shock");
        assert_eq!(r.authors[0].family, "Lima");
        assert_eq!(r.container, "Journal of Emergency Medicine");
        assert_eq!(r.issued.map(|d| d.year), Some(2020));
        assert_eq!(r.doi, "10.1016/j.jem.2020.1");
        assert_eq!(
            r.extra.get(crate::STUDY_KEY).and_then(|v| v.as_str()),
            Some("intervention")
        );
        assert!(!r.extra.contains_key(crate::TITLE_FROM_FILE));
        // The text was the one made from the record, so it follows it.
        let body = w.read_note(&note.id).unwrap().body;
        assert!(
            body.starts_with("# Early vasopressin in septic shock\n"),
            "{body}"
        );
        assert!(body.contains("10.1016/j.jem.2020.1"));
        assert_eq!(
            w.store.note(&note.id).unwrap().title,
            "Early vasopressin in septic shock"
        );

        // Filled once, a second reading changes nothing.
        let mut other = found();
        other.title = "Something else".into();
        assert!(
            w.fill_reference(&note.id, &other, Some("other"))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            w.reference(&note.id).unwrap().unwrap().title,
            "Early vasopressin in septic shock"
        );
    }

    #[test]
    fn a_registrys_details_fill_only_the_empty_ones() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, _, _) = kept(
            w.add_pdf(None, "scan_042.pdf", &pdf("", None, "s"))
                .unwrap(),
        );
        let mut first = qn_cite::Reference {
            volume: "12".into(),
            pages: "  ".into(),
            ..qn_cite::Reference::default()
        };
        assert_eq!(
            w.fill_reference(&note.id, &first, None).unwrap(),
            ["volume"]
        );
        first = qn_cite::Reference {
            volume: "99".into(),
            issue: " 3 ".into(),
            pages: "101-110".into(),
            publisher: "Cardio Press".into(),
            ..qn_cite::Reference::default()
        };
        assert_eq!(
            w.fill_reference(&note.id, &first, None).unwrap(),
            ["issue", "pages", "publisher"]
        );
        let r = w.reference(&note.id).unwrap().unwrap();
        assert_eq!(r.volume, "12", "a volume already there stays");
        assert_eq!(r.issue, "3");
        assert_eq!(r.pages, "101-110");
        assert_eq!(r.publisher, "Cardio Press");
    }

    #[test]
    fn what_the_record_has_stays_and_a_text_the_person_changed_is_theirs() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        // The PDF gives a title, an author and the year.
        let (note, _, _) = kept(
            w.add_pdf(None, "a.pdf", &pdf("Statins after stroke", None, "s"))
                .unwrap(),
        );
        w.set_note_text(&note.id, "# My own notes on statins\n")
            .unwrap();
        let set = w.fill_reference(&note.id, &found(), None).unwrap();
        assert_eq!(set, ["journal", "doi"]);
        let r = w.reference(&note.id).unwrap().unwrap();
        assert_eq!(r.title, "Statins after stroke");
        assert_eq!(r.authors.len(), 1);
        assert_eq!(r.authors[0].family, "Silva");
        assert_eq!(r.issued.map(|d| d.year), Some(2021));
        assert_eq!(r.container, "Journal of Emergency Medicine");
        assert_eq!(
            w.read_note(&note.id).unwrap().body,
            "# My own notes on statins\n"
        );
    }

    #[test]
    fn a_null_or_empty_kind_of_study_from_an_import_is_filled() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        w.import_references(
            None,
            r#"[{"id": "a", "type": "article-journal", "title": "Statins after stroke",
                 "quark-study-type": null},
                {"id": "b", "type": "article-journal", "title": "Vasopressin in shock",
                 "quark-study-type": " "},
                {"id": "c", "type": "article-journal", "title": "Fluids in sepsis",
                 "quark-study-type": "qualitative"}]"#,
        )
        .unwrap();
        let notes = w.notes(None).unwrap();
        let id = |t: &str| {
            notes
                .iter()
                .find(|n| n.title.starts_with(t))
                .unwrap()
                .id
                .clone()
        };
        for t in ["Statins", "Vasopressin"] {
            let set = w
                .fill_reference(&id(t), &qn_cite::Reference::default(), Some("intervention"))
                .unwrap();
            assert_eq!(set, ["study"], "{t}");
            let r = w.reference(&id(t)).unwrap().unwrap();
            assert_eq!(
                r.extra.get(crate::STUDY_KEY).and_then(|v| v.as_str()),
                Some("intervention")
            );
        }
        // One the record already names stays.
        let set = w
            .fill_reference(
                &id("Fluids"),
                &qn_cite::Reference::default(),
                Some("intervention"),
            )
            .unwrap();
        assert!(set.is_empty());
    }

    #[test]
    fn the_file_name_mark_is_left_out_of_an_export() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        kept(w.add_pdf(None, "scan.pdf", &pdf("", None, "s")).unwrap());
        let csl = w.export_references(None, "csl-json", false).unwrap().text;
        assert!(csl.contains("\"scan\""), "{csl}");
        assert!(!csl.contains(crate::TITLE_FROM_FILE), "{csl}");
    }

    #[test]
    fn a_note_without_a_record_has_nothing_to_fill() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let n = w.create_note(None, qn_store::NoteKind::Doc).unwrap();
        assert!(matches!(
            w.fill_reference(&n.id, &found(), None),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn a_note_erased_on_another_device_is_reported_for_its_files() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, _, _) = kept(w.add_pdf(None, "a.pdf", &pdf("Gone", None, "g")).unwrap());
        w.write_manifest(|_, m| m.remove_note(&note.id)).unwrap();
        let erased = w.project_manifest().unwrap();
        assert!(erased.contains(&note.id));
        assert!(w.store.note(&note.id).is_err());
    }

    #[test]
    fn a_file_the_list_drops_is_erased_and_the_same_file_is_not_fetched_twice() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let (note, att, _) = kept(
            w.add_pdf(None, "a.pdf", &pdf("Dropped", None, "a"))
                .unwrap(),
        );
        // Another device removed it.
        w.write_manifest(|_, m| m.remove_attachment(&att.id))
            .unwrap();
        w.store.put_inbox_piece("left-over", 0, 1, b"x").unwrap();
        let mut errors = Vec::new();
        let changed = w.project_attachments(&mut errors).unwrap();
        assert!(errors.is_empty());
        assert!(changed.contains(&note.id));
        assert!(w.store.attachment(&att.id).is_err());
        assert!(w.store.inbox_attachments().unwrap().is_empty());

        // The same file listed under another id, as another device kept it:
        // this device has it already, so it is not followed.
        let (_, att, _) = kept(w.add_pdf(None, "b.pdf", &pdf("Twice", None, "b")).unwrap());
        let mut other = w.manifest.attachment(&att.id).unwrap();
        other.id = new_id();
        w.write_manifest(|_, m| m.put_attachment(&other)).unwrap();
        let mut s = SyncSession::ready_for_tests();
        w.sync_poll(&mut s).unwrap();
        assert!(
            !s.followed_for_tests()
                .contains(&doc_id(&w.account(), &asset_salt(&other.id)))
        );
    }

    /// A file kept here that the manifest does not list (an earlier try
    /// failed to write the manifest and failed to undo too) is listed the
    /// next time the same bytes come: by a carry after a change of keys,
    /// or by the person adding the same file again, which shows it as
    /// kept and so must reach the other devices.
    #[test]
    fn a_file_kept_but_not_listed_is_listed_when_it_comes_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let bytes = pdf("Esquecido", None, "e");
        let (note, att, _) = kept(w.add_pdf(None, "a.pdf", &bytes).unwrap());
        w.write_manifest(|_, m| m.remove_attachment(&att.id))
            .unwrap();
        w.attach_carried(&note.id, "a.pdf", &bytes).unwrap();
        assert!(
            w.manifest.attachment(&att.id).is_some(),
            "listed by the carry"
        );
        assert_eq!(w.attachments(&note.id).unwrap().len(), 1, "not kept twice");

        w.write_manifest(|_, m| m.remove_attachment(&att.id))
            .unwrap();
        assert!(matches!(
            w.attach_pdf(&note.id, "a.pdf", &bytes).unwrap(),
            PdfAdded::AlreadyKept { .. }
        ));
        assert!(
            w.manifest.attachment(&att.id).is_some(),
            "listed when added again"
        );
    }

    #[test]
    fn the_library_counts_each_articles_pdfs() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let f = w.create_folder("Artigos", None).unwrap();
        let (note, _, _) = kept(
            w.add_pdf(Some(&f.id), "a.pdf", &pdf("Insulin", None, "a"))
                .unwrap(),
        );
        kept(
            w.attach_pdf(&note.id, "b.pdf", &pdf("", None, "b"))
                .unwrap(),
        );
        let rows = w.library(Some(&f.id)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].note.id, note.id);
        assert_eq!(rows[0].pdfs, 2);
        assert_eq!(rows[0].reference.title, "Insulin");
    }

    /// A photo as the window would send it: a PNG with a comment and the
    /// place it was taken in blocks of their own, which the vault drops.
    fn photo(shade: u8) -> Vec<u8> {
        let pixels: Vec<u8> = (0..6u8 * 4 * 4).map(|i| i.wrapping_mul(shade)).collect();
        let image = qn_imagem::Image::new(6, 4, true, pixels).unwrap();
        let plain = qn_imagem::encode(&image).unwrap();
        // The signature and the header block (8 + 25 bytes) come first.
        let (head, rest) = plain.split_at(33);
        let mut out = head.to_vec();
        qn_imagem::chunk(&mut out, *b"tEXt", b"Comment\0segredo");
        qn_imagem::chunk(&mut out, *b"eXIf", b"MM\0*Ubatuba -23.43 -45.08");
        out.extend_from_slice(rest);
        out
    }

    #[test]
    fn an_image_is_kept_as_a_plain_png_named_after_its_file() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        let sent = photo(3);
        let (note, att, new_note) = kept(w.attach_image(&n.id, "praia.jpeg", &sent).unwrap());
        assert_eq!(note.id, n.id);
        assert!(!new_note);
        assert_eq!(att.name, "praia.png");
        assert_eq!(att.mime, PNG_MIME);
        assert_eq!(att.doi, None);
        let (info, back) = w.attachment_file(&att.id).unwrap();
        assert_eq!(info, att);
        assert_eq!(back, qn_imagem::sanitize(&sent).unwrap());
        assert!(!contains(&back, b"segredo") && !contains(&back, b"Ubatuba"));
        assert_eq!(
            qn_imagem::decode(&back).unwrap(),
            qn_imagem::decode(&sent).unwrap()
        );
        // Its clean copy is the same plain file; the original copy too,
        // since nothing else was ever kept.
        assert_eq!(w.attachment_copy(&att.id, true).unwrap().1, back);
        assert_eq!(w.attachment_copy(&att.id, false).unwrap().1, back);
        // Names: no ending, a dotted name, or nothing left after cleaning.
        assert_eq!(png_name("captura"), "captura.png");
        assert_eq!(png_name("v1.2 final.webp"), "v1.2 final.png");
        assert_eq!(png_name("../\u{202E}"), "imagem.png");
        assert_eq!(png_name(".webp"), "imagem.png");
        // A long name keeps its ending: the stem is cut, not the ".png".
        let long = png_name(&format!("{}.jpeg", "x".repeat(500)));
        assert_eq!(long.chars().count(), MAX_NAME);
        assert!(long.ends_with("x.png"));
    }

    #[test]
    fn the_same_image_is_kept_once_and_what_is_not_one_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let a = w.create_note(None, NoteKind::Doc).unwrap();
        let b = w.create_note(None, NoteKind::Doc).unwrap();
        let (_, first, _) = kept(w.attach_image(&a.id, "a.png", &photo(3)).unwrap());
        // The same pixels with other metadata are the same kept file.
        let mut again = photo(3);
        qn_imagem::chunk(&mut again, *b"zzZz", b"");
        let found = w.attach_image(&b.id, "b.png", &photo(3)).unwrap();
        assert!(matches!(
            found,
            PdfAdded::AlreadyKept { ref attachment, same_file: true, .. } if attachment.id == first.id
        ));
        assert_eq!(count(&w, &b.id), 0);
        for bad in [&b"\xFF\xD8\xFF\xE0 a jpeg"[..], b"%PDF-1.4", &again] {
            let err = w.attach_image(&b.id, "x.png", bad).unwrap_err();
            assert!(
                matches!(err, CoreError::Attachment(AttachmentError::NotImage)),
                "{err:?}"
            );
        }
        // A header asking for a side over the limit is too large.
        let mut huge = qn_imagem::SIGNATURE.to_vec();
        let mut header = (qn_imagem::MAX_SIDE + 1).to_be_bytes().to_vec();
        header.extend_from_slice(&1u32.to_be_bytes());
        header.extend_from_slice(&[8, 2, 0, 0, 0]);
        qn_imagem::chunk(&mut huge, *b"IHDR", &header);
        let err = w.attach_image(&b.id, "x.png", &huge).unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::TooLarge)
        ));
        // Only a text note outside the trash takes one.
        let board = w.create_note(None, NoteKind::Canvas).unwrap();
        let err = w.attach_image(&board.id, "x.png", &photo(5)).unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::WrongNote)
        ));
        assert_eq!(count(&w, &b.id), 0);
    }

    #[test]
    fn an_image_that_comes_in_pieces_is_read_before_it_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        let (_, att, _) = kept(w.attach_image(&n.id, "a.png", &photo(7)).unwrap());
        let (_, bytes) = w.attachment_file(&att.id).unwrap();
        let items = send_back(&mut w, &att.id);
        let (mut s, doc) = follow(&mut w, &att.id);
        deliver(&mut w, &mut s, doc, items);
        let changes = s.take_changes();
        assert!(changes.errors.is_empty(), "{:?}", changes.errors);
        let (info, back) = w.attachment_file(&att.id).unwrap();
        assert_eq!((info.mime.as_str(), back), (PNG_MIME, bytes));

        // A file listed as an image that is not one is never kept: a
        // device that skipped the check cannot get it past this one.
        let fake = qn_imagem::SIGNATURE
            .iter()
            .copied()
            .chain(*b"not a png at all")
            .collect::<Vec<u8>>();
        let sha = file_fingerprint(&fake);
        let bad = w.keep(&n.id, "b.png", &fake, sha, None, PNG_MIME).unwrap();
        let items = send_back(&mut w, &bad.id);
        let (mut s, doc) = follow(&mut w, &bad.id);
        deliver(&mut w, &mut s, doc, items);
        assert_eq!(s.take_changes().errors.len(), 1);
        assert!(w.store.attachment(&bad.id).is_err());

        // Nor is a real image that was never cleaned: its metadata blocks
        // would reach this device untouched.
        let raw = photo(7);
        let sha = file_fingerprint(&raw);
        let dirty = w.keep(&n.id, "d.png", &raw, sha, None, PNG_MIME).unwrap();
        let items = send_back(&mut w, &dirty.id);
        let (mut s, doc) = follow(&mut w, &dirty.id);
        deliver(&mut w, &mut s, doc, items);
        assert_eq!(s.take_changes().errors.len(), 1);
        assert!(w.store.attachment(&dirty.id).is_err());

        // Nor is a PDF listed under another type.
        let other = pdf("Other", None, "o");
        let sha = file_fingerprint(&other);
        let odd = w
            .keep(&n.id, "c.pdf", &other, sha, None, "text/html")
            .unwrap();
        let items = send_back(&mut w, &odd.id);
        let (mut s, doc) = follow(&mut w, &odd.id);
        deliver(&mut w, &mut s, doc, items);
        assert_eq!(s.take_changes().errors.len(), 1);
        assert!(w.store.attachment(&odd.id).is_err());
    }

    #[test]
    fn a_carried_image_is_kept_as_an_image() {
        let d = tempfile::tempdir().unwrap();
        let mut w = ws(d.path());
        let n = w.create_note(None, NoteKind::Doc).unwrap();
        let clean = qn_imagem::sanitize(&photo(9)).unwrap();
        // A copy that still has its metadata is cleaned before it is kept.
        w.attach_carried(&n.id, "a.jpeg", &photo(9)).unwrap();
        let list = w.attachments(&n.id).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            (
                list[0].mime.as_str(),
                list[0].doi.as_deref(),
                list[0].name.as_str()
            ),
            (PNG_MIME, None, "a.png")
        );
        assert_eq!(w.attachment_file(&list[0].id).unwrap().1, clean);
        // A damaged one is refused like a damaged PDF, and nothing is kept.
        let err = w
            .attach_carried(&n.id, "b.png", &clean[..clean.len() - 3])
            .unwrap_err();
        assert!(matches!(
            err,
            CoreError::Attachment(AttachmentError::NotImage)
        ));
        assert_eq!(count(&w, &n.id), 1);
    }
}
