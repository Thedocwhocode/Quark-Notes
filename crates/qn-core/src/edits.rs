//! Signed edits in shared notes (finding 1 of the threat model).
//!
//! Readers hold the same note key as editors, so until now only the server
//! kept a reader from writing. Here every edit this app sends is signed by
//! its author, and an editor's edit carries the owner's pass for the key it
//! is sealed under (see `qn_crypto::signed`). A device that receives one
//! takes it only from the note's owner or from someone holding the owner's
//! pass for that key.
//!
//! Analogy: a shared notebook whose pages anyone with the key can reach.
//! From now on each page is initialled, and a contributor's page carries a
//! slip the owner signed for this lock. A page with no initials, or with a
//! slip the owner never signed, is left out, whoever slid it in.
//!
//! Where it starts. A note takes only signed edits from the key version
//! `signed_from` on, learned from places only the owner can write:
//!
//! - a note made by this version of the app is signed from its first key;
//! - a key change (epoch) made by this version of the app is marked signed,
//!   inside the owner's signature;
//! - an invite says, inside the owner's signature, from which version the
//!   note is signed;
//! - the account's other devices learn both through the manifest.
//!
//! Under older versions, unsigned updates are still taken: they are the
//! history written before the switch. A note shared before this version
//! moves to a signed key the first time its owner's device syncs it.

use qn_crypto::{EditorPass, PASS_LEN, PublicIdentity, Signed, open_signed, sign_edit};
use qn_sync_proto::{Fixed, UpdateId};

use crate::error::Result;
use crate::sync::account_of;
use crate::workspace::Workspace;

/// Meta key prefix: the first key version from which a note takes only
/// signed edits (4 bytes, big endian). This and [`EDITOR_PASS`] are spelled
/// out again in qn-store's `purge_note`, which drops them with the note.
pub(crate) const SIGNED_FROM: &str = "signed-from/";
/// Meta key prefix: the owner's newest pass for this account to edit a
/// shared note (version, 4 bytes big endian, then the pass).
pub(crate) const EDITOR_PASS: &str = "editor-pass/";

/// Why a received update was left out, for the sync errors list.
pub(crate) const UNSIGNED_REFUSED: &str =
    "an unsigned update to a note that takes only signed edits was skipped";
pub(crate) const NOT_AN_EDITOR: &str =
    "an edit by someone the note's owner did not let write was skipped";
pub(crate) const BAD_SIGNATURE: &str = "an edit whose signature does not hold was skipped";

impl Workspace {
    /// The first key version from which the note takes only signed edits,
    /// if known.
    pub(crate) fn signed_from(&self, note_id: &str) -> Result<Option<u32>> {
        Ok(self
            .store
            .meta(&format!("{SIGNED_FROM}{note_id}"))?
            .and_then(|b| <[u8; 4]>::try_from(b.as_slice()).ok())
            .map(u32::from_be_bytes))
    }

    /// Learns that the note takes only signed edits from `version` on.
    /// Only ever lowers what was known: every source is the owner's word,
    /// and an earlier start is the stricter one. Returns whether it changed.
    pub(crate) fn lower_signed_from(&self, note_id: &str, version: u32) -> Result<bool> {
        let version = version.max(1);
        if self.signed_from(note_id)?.is_some_and(|v| v <= version) {
            return Ok(false);
        }
        self.store
            .set_meta(&format!("{SIGNED_FROM}{note_id}"), &version.to_be_bytes())?;
        Ok(true)
    }

    /// Whether an update sealed under `version` must be signed.
    pub(crate) fn must_be_signed(&self, note_id: &str, version: u32) -> Result<bool> {
        Ok(self.signed_from(note_id)?.is_some_and(|v| version >= v))
    }

    /// The owner's newest pass for this account on a note shared with it.
    pub(crate) fn editor_pass(&self, note_id: &str) -> Result<Option<(u32, EditorPass)>> {
        let Some(raw) = self.store.meta(&format!("{EDITOR_PASS}{note_id}"))? else {
            return Ok(None);
        };
        if raw.len() != 4 + PASS_LEN {
            return Ok(None);
        }
        let version = u32::from_be_bytes(raw[..4].try_into().expect("4 bytes"));
        Ok(EditorPass::from_bytes(&raw[4..]).ok().map(|p| (version, p)))
    }

    /// Keeps a pass the owner gave this account, if it is for this account,
    /// signed by the note's owner, and newer than the one held. Returns
    /// whether it was kept.
    pub(crate) fn keep_editor_pass(
        &self,
        note_id: &str,
        version: u32,
        pass: &EditorPass,
    ) -> Result<bool> {
        if pass
            .verify(note_id, version, &self.identity.public())
            .is_err()
            || !self.is_owner_identity(note_id, &pass.owner)?
        {
            return Ok(false);
        }
        if self
            .editor_pass(note_id)?
            .is_some_and(|(v, _)| v >= version)
        {
            return Ok(false);
        }
        let mut raw = version.to_be_bytes().to_vec();
        raw.extend_from_slice(&pass.to_bytes());
        self.store
            .set_meta(&format!("{EDITOR_PASS}{note_id}"), &raw)?;
        Ok(true)
    }

    /// The pass, as the manifest carries it.
    pub(crate) fn editor_pass_text(&self, note_id: &str) -> Result<Option<String>> {
        Ok(self
            .editor_pass(note_id)?
            .map(|(v, p)| format!("{v}:{}", Fixed(p.to_bytes()).to_hex())))
    }

    /// Takes a pass from the manifest (written by another of our devices).
    pub(crate) fn take_editor_pass_text(&self, note_id: &str, text: &str) -> Result<()> {
        let Some((v, h)) = text.split_once(':') else {
            return Ok(());
        };
        let (Ok(v), Some(bytes)) = (v.parse::<u32>(), Fixed::<PASS_LEN>::from_hex(h)) else {
            return Ok(());
        };
        if let Ok(pass) = EditorPass::from_bytes(&bytes.0) {
            self.keep_editor_pass(note_id, v, &pass)?;
        }
        Ok(())
    }

    /// Whether `who` is the note's owner: the vault knows the owner's
    /// account (ours for our own notes), and an account is a hash of the
    /// identity, so the two cannot be told apart by anyone else.
    pub(crate) fn is_owner_identity(&self, note_id: &str, who: &PublicIdentity) -> Result<bool> {
        let owner = self
            .store
            .note_owner(note_id)?
            .unwrap_or_else(|| account_of(&self.identity.public()).0);
        Ok(account_of(who).0 == owner)
    }

    /// The plaintext to seal for one of our edits under key `version`, or
    /// `None` while it has to wait: a note that takes only signed edits
    /// from that key on, shared with us to edit, before the owner's pass
    /// for that key reached us.
    pub(crate) fn sign_outgoing(
        &self,
        note_id: &str,
        version: u32,
        id: &UpdateId,
        data: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        let ours = self.store.note_owner(note_id)?.is_none();
        let pass = if ours {
            None
        } else {
            self.editor_pass(note_id)?
                .filter(|(v, _)| *v == version)
                .map(|(_, p)| p)
        };
        if !ours && pass.is_none() && self.must_be_signed(note_id, version)? {
            return Ok(None);
        }
        Ok(Some(sign_edit(
            &self.identity,
            note_id,
            version,
            id,
            pass.as_ref(),
            data,
        )))
    }

    /// The CRDT bytes of an update received under key `version`, or why it
    /// is left out.
    pub(crate) fn check_incoming<'a>(
        &self,
        note_id: &str,
        version: u32,
        id: &Fixed<16>,
        plain: &'a [u8],
    ) -> Result<std::result::Result<&'a [u8], &'static str>> {
        let strict = self.must_be_signed(note_id, version)?;
        Ok(match open_signed(note_id, version, id, plain) {
            Err(_) => Err(BAD_SIGNATURE),
            Ok(Signed::Legacy(data)) => {
                if strict {
                    Err(UNSIGNED_REFUSED)
                } else {
                    Ok(data)
                }
            }
            Ok(Signed::Edit { author, pass, data }) => {
                let allowed = self.is_owner_identity(note_id, &author)?
                    || match pass {
                        Some(p) => self.is_owner_identity(note_id, &p.owner)?,
                        None => false,
                    };
                if allowed || !strict {
                    Ok(data)
                } else {
                    Err(NOT_AN_EDITOR)
                }
            }
        })
    }

    /// For tests outside this crate only, never called by the app: an edit
    /// signed as this account, with the pass it holds for `version` if
    /// any, as anyone holding the note's key could make one. End-to-end
    /// tests use it to play a reader who tries to write past the server.
    #[doc(hidden)]
    pub fn signed_edit_for_tests(
        &self,
        note_id: &str,
        version: u32,
        id: [u8; 16],
        data: &[u8],
    ) -> Result<Vec<u8>> {
        let pass = self
            .editor_pass(note_id)?
            .filter(|(v, _)| *v == version)
            .map(|(_, p)| p);
        Ok(sign_edit(
            &self.identity,
            note_id,
            version,
            &Fixed(id),
            pass.as_ref(),
            data,
        ))
    }

    /// The members the note's owner lets edit, for the passes of a new key.
    pub(crate) fn note_editors(&self, note_id: &str) -> Result<Vec<PublicIdentity>> {
        let mut out = Vec::new();
        for (_, code, role) in self.store.members_with_roles(note_id)? {
            if role == "reader" {
                continue;
            }
            // A code that does not read gets no key either (see `rotate`).
            if let Ok(p) = crate::sync::parse_share_code(&code) {
                out.push(p);
            }
        }
        Ok(out)
    }
}
