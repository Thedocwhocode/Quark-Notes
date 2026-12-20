//! The playground: one note as you see it, beside what the sync server
//! would receive for it.
//!
//! Analogy: a sealed envelope held up next to the letter inside. The
//! envelope is built by the very machine that posts the real ones (the
//! same signing and sealing an edit goes through on its way out), so what
//! the screen shows is not a drawing of the encryption but the thing
//! itself. Nothing here is sent: the envelope is built, checked and thrown
//! away.

use qn_crypto::{NONCE_LEN, NoteKey, TAG_LEN};
use qn_sync_proto::{ClientMsg, Fixed, ItemKind, encode, to_hex};
use serde::Serialize;
use serde_bytes::ByteBuf;

use crate::{CoreError, Result, Workspace};

/// How much of the ciphertext the screen shows in full; the rest is
/// counted, not listed (a long note would fill the window with hex).
pub const CIPHER_HEAD: usize = 96;

/// The clear header of a synced blob: the key version (4 bytes) and the
/// update id (16 bytes). See `qn_crypto::split_update`.
const HEADER_LEN: usize = 4 + 16;

/// The fewest letters a word needs to be looked for in the sealed bytes:
/// shorter ones turn up in random bytes by chance often enough to mislead.
const MIN_WORD: usize = 4;

/// The most distinct words looked for, so a long note stays quick.
const MAX_WORDS: usize = 64;

/// Why a note's envelope is not built: nothing of it would go now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Held {
    /// A note shared with you to read only: you send nothing for it.
    ReadOnly,
    /// A note you may edit, still waiting for its owner's signed pass for
    /// the current key; its edits wait on this device until it comes.
    AwaitingPass,
}

/// The sealed blob, cut into the parts a reader can name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sealed {
    /// The note key's version, in clear, so a device knows which key to
    /// try. It says how many times the note's key changed, nothing else.
    pub key_version: u32,
    /// A random id for this piece (hex), in clear, so the server can say
    /// which piece it stored. It is random: two notes never share one.
    pub update_id: String,
    /// The random nonce (hex) that makes the same text seal differently
    /// every time.
    pub nonce: String,
    /// The first [`CIPHER_HEAD`] bytes of the ciphertext (hex).
    pub cipher_head: String,
    /// The whole ciphertext's length in bytes, padding included.
    pub cipher_len: usize,
    /// The 16-byte authentication tag (hex): a changed byte anywhere and
    /// the blob no longer opens.
    pub tag: String,
    /// The note's own bytes before sealing (its CRDT state).
    pub plain_len: usize,
    /// The same with your signature added, which is what gets sealed.
    pub signed_len: usize,
    /// The whole blob the server would store.
    pub blob_len: usize,
    /// The whole message on the wire: the blob plus the server document
    /// id, the piece id and its kind, encoded.
    pub frame_len: usize,
}

/// What the checks on the blob found, each run on the real bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Checks {
    /// Opened again with the note's key, the blob gives back exactly what
    /// was sealed.
    pub opens_with_key: bool,
    /// A different key of the same version cannot open it.
    pub other_key_refused: bool,
    /// How many of the note's words were looked for in the sealed bytes.
    pub words_looked_for: usize,
    /// Those found there, in clear: expected none.
    pub words_found: Vec<String>,
}

/// One note side by side: as you see it, and as the server would get it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Playground {
    pub note_id: String,
    pub title: String,
    /// The note's text, as the editor shows it.
    pub body: String,
    /// The server's name for the note's document (hex): a hash of the
    /// account and a random salt, never of the title.
    pub doc: String,
    /// The account the document lives under (hex), a pseudonym made from
    /// public keys: the server never learns a name or an e-mail.
    pub account: String,
    /// Why no envelope was built, when none was.
    pub held: Option<Held>,
    pub sealed: Option<Sealed>,
    pub checks: Option<Checks>,
    /// Sync is switched on: when off, nothing of this leaves the device.
    pub sync_on: bool,
    /// The cloud AI is switched on: the AI tasks then send the text to the
    /// cloud provider protected only by TLS, not by this envelope.
    pub cloud_on: bool,
}

impl Workspace {
    /// Builds the playground for note `id`: its text beside the blob the
    /// sync server would store for a full copy of it, sealed and signed
    /// the way an edit is, then checked. Nothing is sent.
    pub fn playground(&mut self, id: &str) -> Result<Playground> {
        let mut content = self.read_note(id)?;
        // A table, a mind map, a dashboard, a matrix, a screening and a
        // manuscript keep no body text: a table and a matrix show their
        // cells the way the search index reads them, a map its outline, a
        // dashboard its block labels, a manuscript its sections' note ids,
        // levels and goals.
        match qn_store::NoteKind::parse(content.note.kind) {
            qn_store::NoteKind::Table => {
                content.body = crate::table::table_summary(&self.doc(id)?.canvas_elements()).2;
            }
            qn_store::NoteKind::Mindmap => {
                content.body = crate::mindmap::mindmap_outline(&self.mindmap_read(id)?);
            }
            qn_store::NoteKind::Dashboard => {
                content.body =
                    crate::dashboard::dashboard_summary(&self.doc(id)?.canvas_elements()).2;
            }
            qn_store::NoteKind::Matrix => {
                // As the index reads it: a guarded article's cells stay out
                // (phase 20, 8b2b3).
                let elements = self.doc(id)?.canvas_elements();
                content.body =
                    crate::matrix::matrix_summary(&elements, |n| self.article_guarded(n)).2;
            }
            qn_store::NoteKind::Screening => {
                content.body =
                    crate::screening::screening_summary(&self.doc(id)?.canvas_elements()).2;
            }
            qn_store::NoteKind::Manuscript => {
                content.body =
                    crate::manuscript::manuscript_outline(&self.doc(id)?.canvas_elements());
            }
            _ => {}
        }
        let (doc, _) = self.note_doc(id)?;
        let mut out = Playground {
            note_id: id.to_owned(),
            title: content.note.title.clone(),
            body: content.body,
            doc: doc.to_hex(),
            account: self.account().to_hex(),
            held: None,
            sealed: None,
            checks: None,
            sync_on: self.sync_config()?.is_some(),
            cloud_on: self.cloud_choice()?.on,
        };
        if !self.is_writable(id)? {
            out.held = Some(Held::ReadOnly);
            return Ok(out);
        }
        let plain = self.note_snapshot(id)?;
        let key = self.sealing_key(id)?;
        let update = Fixed(qn_crypto::random_bytes::<16>()?);
        let Some(signed) = self.sign_outgoing(id, key.version, &update, &plain)? else {
            out.held = Some(Held::AwaitingPass);
            return Ok(out);
        };
        let blob = crate::edits::seal_edit(&key, id, &update, &signed, plain.len())?;
        let frame = encode(&ClientMsg::Push {
            doc,
            update,
            data: ByteBuf::from(blob.clone()),
            kind: ItemKind::Data,
        })
        .map_err(|e| CoreError::Invalid(format!("the playground's frame did not encode ({e})")))?;
        out.checks = Some(check_blob(id, &key, &blob, &signed, &out.body)?);
        out.sealed = Some(cut_blob(
            &key,
            &blob,
            plain.len(),
            signed.len(),
            frame.len(),
        ));
        Ok(out)
    }
}

/// Cuts a blob from `NoteKey::seal_update` into its named parts:
/// `version ‖ update id ‖ nonce ‖ ciphertext ‖ tag`.
fn cut_blob(
    key: &NoteKey,
    blob: &[u8],
    plain_len: usize,
    signed_len: usize,
    frame_len: usize,
) -> Sealed {
    let body = &blob[HEADER_LEN..];
    let (nonce, rest) = body.split_at(NONCE_LEN);
    let (cipher, tag) = rest.split_at(rest.len() - TAG_LEN);
    Sealed {
        key_version: key.version,
        update_id: to_hex(&blob[4..HEADER_LEN]),
        nonce: to_hex(nonce),
        cipher_head: to_hex(&cipher[..cipher.len().min(CIPHER_HEAD)]),
        cipher_len: cipher.len(),
        tag: to_hex(tag),
        plain_len,
        signed_len,
        blob_len: blob.len(),
        frame_len,
    }
}

/// Runs the three checks on a blob: it opens back to `signed` with `key`,
/// a different key of the same version cannot open it, and none of the
/// words of `text` shows in it in clear.
fn check_blob(
    note_id: &str,
    key: &NoteKey,
    blob: &[u8],
    signed: &[u8],
    text: &str,
) -> Result<Checks> {
    let opens_with_key = key.open_update(note_id, blob).ok().as_deref() == Some(signed);
    let mut other = NoteKey::generate()?;
    other.version = key.version;
    let other_key_refused = other.open_update(note_id, blob).is_err();
    let words = words_of(text);
    let words_found = words
        .iter()
        .filter(|w| contains(blob, w.as_bytes()))
        .cloned()
        .collect();
    Ok(Checks {
        opens_with_key,
        other_key_refused,
        words_looked_for: words.len(),
        words_found,
    })
}

/// The distinct words of `text` long enough to look for, in order of first
/// appearance, at most [`MAX_WORDS`].
fn words_of(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.split(|c: char| !c.is_alphanumeric()) {
        if w.chars().count() < MIN_WORD || out.iter().any(|o| o == w) {
            continue;
        }
        out.push(w.to_owned());
        if out.len() == MAX_WORDS {
            break;
        }
    }
    out
}

/// Whether `needle` appears anywhere in `hay`.
fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_skip_short_and_repeated_ones() {
        assert_eq!(
            words_of("A sepse grave, sepse e choque: lactato > 4."),
            vec!["sepse", "grave", "choque", "lactato"]
        );
    }

    #[test]
    fn words_stop_at_the_cap() {
        let text: String = (0..200).map(|i| format!("palavra{i} ")).collect();
        assert_eq!(words_of(&text).len(), MAX_WORDS);
    }

    #[test]
    fn contains_finds_and_misses() {
        assert!(contains(b"xxsepsexx", b"sepse"));
        assert!(!contains(b"xxsepxsexx", b"sepse"));
    }

    #[test]
    fn a_blob_is_cut_where_it_was_joined() {
        let key = NoteKey::generate().unwrap();
        let id = Fixed([5u8; 16]);
        let blob = key.seal_update("n1", &id, b"texto da nota").unwrap();
        let cut = cut_blob(&key, &blob, 13, 13, 0);
        assert_eq!(cut.key_version, 1);
        assert_eq!(cut.update_id, "05".repeat(16));
        assert_eq!(cut.nonce.len(), NONCE_LEN * 2);
        assert_eq!(cut.tag.len(), TAG_LEN * 2);
        assert_eq!(
            HEADER_LEN + NONCE_LEN + cut.cipher_len + TAG_LEN,
            blob.len()
        );
        assert_eq!(cut.blob_len, blob.len());
    }

    #[test]
    fn checks_pass_on_a_real_blob_and_fail_on_a_clear_one() {
        let key = NoteKey::generate().unwrap();
        let id = Fixed([6u8; 16]);
        let blob = key.seal_update("n1", &id, b"lactato alto").unwrap();
        let ok = check_blob("n1", &key, &blob, b"lactato alto", "lactato alto").unwrap();
        assert!(ok.opens_with_key && ok.other_key_refused);
        assert_eq!(ok.words_looked_for, 2);
        assert!(ok.words_found.is_empty());
        // A blob that carried the text in clear is caught.
        let mut leaky = blob;
        leaky.extend_from_slice(b"lactato");
        let bad = check_blob("n1", &key, &leaky, b"lactato alto", "lactato alto").unwrap();
        assert!(!bad.opens_with_key);
        assert_eq!(bad.words_found, vec!["lactato"]);
    }
}
