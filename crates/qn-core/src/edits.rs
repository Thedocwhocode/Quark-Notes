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
//!
//! Two signatures (ML-DSA part c3, v0.9.55). Every edit is now signed with
//! both of its author's keys, Ed25519 and ML-DSA-87, and an editor's pass
//! is the owner's hybrid one, which also vouches for the editor's ML-DSA
//! key. A note takes only such edits from `edits_pq_from` on, learned from
//! the same owner-only places as `signed_from` (a key change marked
//! `edits_pq`, an invite, the manifest, a note made by this version), and
//! only once the owner's ML-DSA key is known here: before that, nothing
//! could check the second signature anyway. Analogy: the initials on each
//! page are now in two inks, one that a future forger with a quantum
//! computer could copy and one they could not; the owner's slip names the
//! contributor's second ink too. An ML-DSA signature that can be checked
//! must hold even on older pages, where it is not yet required.
//!
//! Known limit, as in "Trocar na hora" for key changes: an editor whose
//! ML-DSA key neither the owner's pass nor a card here gives has their
//! edits checked with Ed25519 alone (the owner's pass still holds under
//! the owner's ML-DSA key).

use qn_crypto::{
    DsaKey, EditorPass, MAX_PASS_LEN, PASS_LEN, PassFor, PublicIdentity, Signed, open_signed,
    sign_edit_hybrid,
};
use qn_sync_proto::{AccountId, Fixed, UpdateId, from_hex, to_hex};

use crate::error::Result;
use crate::sync::account_of;
use crate::workspace::Workspace;

/// Meta key prefix: the first key version from which a note takes only
/// signed edits (4 bytes, big endian). This and [`EDITOR_PASS`] are spelled
/// out again in qn-store's `purge_note`, which drops them with the note.
pub(crate) const SIGNED_FROM: &str = "signed-from/";
/// Meta key prefix: the owner's newest pass for this account to edit a
/// shared note (version, 4 bytes big endian, then the pass, classic or
/// hybrid).
pub(crate) const EDITOR_PASS: &str = "editor-pass/";
/// Meta key prefix: the first key version from which a note takes only
/// edits signed with both keys (ML-DSA part c3), 4 bytes big endian. Also
/// dropped with the note in qn-store's `purge_note`.
pub(crate) const EDITS_PQ_FROM: &str = "edits-pq-from/";

/// Why a received update was left out, for the sync errors list.
pub(crate) const UNSIGNED_REFUSED: &str =
    "an unsigned update to a note that takes only signed edits was skipped";
pub(crate) const NOT_AN_EDITOR: &str =
    "an edit by someone the note's owner did not let write was skipped";
pub(crate) const BAD_SIGNATURE: &str = "an edit whose signature does not hold was skipped";
pub(crate) const PQ_MISSING: &str =
    "an edit without the post-quantum signature its note now needs was skipped";

impl Workspace {
    /// The first key version from which the note takes only signed edits,
    /// if known.
    pub(crate) fn signed_from(&self, note_id: &str) -> Result<Option<u32>> {
        Ok(self.store.meta_u32(&format!("{SIGNED_FROM}{note_id}"))?)
    }

    /// Learns that the note takes only signed edits from `version` on.
    /// Only ever lowers what was known: every source is the owner's word,
    /// and an earlier start is the stricter one. Returns whether it changed.
    pub(crate) fn lower_signed_from(&self, note_id: &str, version: u32) -> Result<bool> {
        self.lower_mark(&format!("{SIGNED_FROM}{note_id}"), version)
    }

    /// Lowers a per-note version mark to `version` (at least 1), never
    /// raising it, in one statement; returns whether it changed.
    fn lower_mark(&self, key: &str, version: u32) -> Result<bool> {
        let before = self.store.meta_u32(key)?;
        self.store.lower_meta_u32(key, version.max(1))?;
        Ok(self.store.meta_u32(key)? != before)
    }

    /// Whether an update sealed under `version` must be signed.
    pub(crate) fn must_be_signed(&self, note_id: &str, version: u32) -> Result<bool> {
        Ok(self.signed_from(note_id)?.is_some_and(|v| version >= v))
    }

    /// The first key version from which the note takes only edits signed
    /// with both keys, if known.
    pub(crate) fn edits_pq_from(&self, note_id: &str) -> Result<Option<u32>> {
        Ok(self.store.meta_u32(&format!("{EDITS_PQ_FROM}{note_id}"))?)
    }

    /// Learns that the note takes only edits signed with both keys from
    /// `version` on. Like [`Workspace::lower_signed_from`], only ever
    /// lowers what was known. Returns whether it changed.
    pub(crate) fn lower_edits_pq_from(&self, note_id: &str, version: u32) -> Result<bool> {
        self.lower_mark(&format!("{EDITS_PQ_FROM}{note_id}"), version)
    }

    /// Whether the note asks, from `version` on, for edits signed with
    /// ML-DSA too. It does not look at whether the owner's ML-DSA key is
    /// known here: `check_incoming` adds that itself before refusing,
    /// while the editor's side (`sign_outgoing`, `keep_editor_pass`) must
    /// follow the mark either way, so it stays out of this one.
    fn needs_pq(&self, note_id: &str, version: u32) -> Result<bool> {
        Ok(self.edits_pq_from(note_id)?.is_some_and(|v| version >= v))
    }

    /// Marks a note this version of the app just made: it takes only
    /// signed edits, signed with both keys, from its first key on.
    pub(crate) fn mark_new_note_signed(&self, note_id: &str) -> Result<()> {
        let one = 1u32.to_be_bytes();
        self.store
            .set_meta(&format!("{SIGNED_FROM}{note_id}"), &one)?;
        self.store
            .set_meta(&format!("{EDITS_PQ_FROM}{note_id}"), &one)?;
        Ok(())
    }

    /// The account that owns the note: the one the vault names, or ours for
    /// our own notes.
    pub(crate) fn note_owner_account(&self, note_id: &str) -> Result<AccountId> {
        Ok(self
            .store
            .note_owner(note_id)?
            .map_or_else(|| self.account(), Fixed))
    }

    /// The ML-DSA-87 key of the note's owner, when it is known here.
    fn note_owner_dsa(&self, note_id: &str) -> Result<Option<DsaKey>> {
        let owner = self.note_owner_account(note_id)?;
        self.account_dsa(&owner)
    }

    /// The owner's newest pass for this account on a note shared with it.
    pub(crate) fn editor_pass(&self, note_id: &str) -> Result<Option<(u32, EditorPass)>> {
        let Some(raw) = self.store.meta(&format!("{EDITOR_PASS}{note_id}"))? else {
            return Ok(None);
        };
        if !(4 + PASS_LEN..=4 + MAX_PASS_LEN).contains(&raw.len()) {
            return Ok(None);
        }
        let version = u32::from_be_bytes(raw[..4].try_into().expect("4 bytes"));
        Ok(EditorPass::from_bytes(&raw[4..]).ok().map(|p| (version, p)))
    }

    /// Our pass for key `version` exactly, if the one held is for it.
    fn pass_for(&self, note_id: &str, version: u32) -> Result<Option<EditorPass>> {
        Ok(self
            .editor_pass(note_id)?
            .filter(|(v, _)| *v == version)
            .map(|(_, p)| p))
    }

    /// Keeps a pass the owner gave this account, if it is for this account,
    /// signed by the note's owner (with both keys when the owner's ML-DSA
    /// key is known and the pass is hybrid; a classic pass where the note
    /// now needs hybrid ones is of no use and is not kept), and newer than
    /// the one held, or the hybrid one for the same key. Returns whether
    /// it was kept.
    pub(crate) fn keep_editor_pass(
        &self,
        note_id: &str,
        version: u32,
        pass: &EditorPass,
    ) -> Result<bool> {
        let me = self.identity.public();
        if pass.verify(note_id, version, &me).is_err()
            || !self.is_owner_identity(note_id, &pass.owner)?
        {
            return Ok(false);
        }
        let owner_dsa = self.note_owner_dsa(note_id)?;
        let pq_holds = match (&owner_dsa, pass.is_hybrid()) {
            (Some(k), true) => pass.verify_pq(note_id, version, &me, k).is_ok(),
            (Some(_), false) => !self.needs_pq(note_id, version)?,
            (None, _) => true,
        };
        // A pass that vouches for an ML-DSA key other than ours would have
        // every reader refuse our edits under it: better to keep waiting,
        // with the edits safe here, than to send them all to be refused.
        if !pq_holds
            || pass
                .editor_dsa()
                .is_some_and(|k| *k != self.identity.dsa_key())
        {
            return Ok(false);
        }
        if self.editor_pass(note_id)?.is_some_and(|(v, old)| {
            v > version || (v == version && (old.is_hybrid() || !pass.is_hybrid()))
        }) {
            return Ok(false);
        }
        let mut raw = version.to_be_bytes().to_vec();
        raw.extend_from_slice(&pass.to_bytes());
        self.store
            .set_meta(&format!("{EDITOR_PASS}{note_id}"), &raw)?;
        Ok(true)
    }

    /// The pass, as the manifest carries it (version, a colon, the pass in
    /// hex of its own length).
    pub(crate) fn editor_pass_text(&self, note_id: &str) -> Result<Option<String>> {
        Ok(self
            .editor_pass(note_id)?
            .map(|(v, p)| format!("{v}:{}", to_hex(&p.to_bytes()))))
    }

    /// Takes a pass from the manifest (written by another of our devices).
    pub(crate) fn take_editor_pass_text(&self, note_id: &str, text: &str) -> Result<()> {
        if let Some((v, pass)) = parse_pass_text(text) {
            self.keep_editor_pass(note_id, v, &pass)?;
        }
        Ok(())
    }

    /// Whether `who` is the note's owner: the vault knows the owner's
    /// account (ours for our own notes), and an account is a hash of the
    /// identity, so the two cannot be told apart by anyone else.
    pub(crate) fn is_owner_identity(&self, note_id: &str, who: &PublicIdentity) -> Result<bool> {
        Ok(account_of(who) == self.note_owner_account(note_id)?)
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
            self.pass_for(note_id, version)?
        };
        // An editor waits for the pass the note needs: any pass once it
        // takes only signed edits, the owner's hybrid one once it takes
        // only edits signed with both keys.
        let waits = !ours
            && ((pass.is_none() && self.must_be_signed(note_id, version)?)
                || (!pass.as_ref().is_some_and(EditorPass::is_hybrid)
                    && self.needs_pq(note_id, version)?));
        if waits {
            return Ok(None);
        }
        Ok(Some(sign_edit_hybrid(
            &self.identity,
            note_id,
            version,
            id,
            pass.as_ref(),
            data,
        )?))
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
        let owner_dsa = self.note_owner_dsa(note_id)?;
        // From `edits_pq_from` on, with the owner's key known, the note
        // takes only edits signed with both keys: an unsigned one too is
        // refused, even where the mark for signed edits (learned apart) is
        // missing or later (CodeRabbit on PR 88).
        let pq_strict = owner_dsa.is_some() && self.needs_pq(note_id, version)?;
        let (author, pass, data, pq) = match open_signed(note_id, version, id, plain) {
            Err(_) => return Ok(Err(BAD_SIGNATURE)),
            Ok(Signed::Legacy(data)) => {
                return Ok(if strict {
                    Err(UNSIGNED_REFUSED)
                } else if pq_strict {
                    Err(PQ_MISSING)
                } else {
                    Ok(data)
                });
            }
            Ok(Signed::Edit {
                author,
                pass,
                data,
                pq,
            }) => (author, pass, data, pq),
        };
        let by_owner = self.is_owner_identity(note_id, &author)?;
        let owners_pass = match &pass {
            Some(p) if !by_owner => self.is_owner_identity(note_id, &p.owner)?,
            _ => false,
        };
        // Every ML-DSA signature that can be checked here must hold, even
        // where it is not yet required: the owner's on the pass, and the
        // author's on the edit, with the key the owner's pass vouches for
        // or else the author's card.
        let pass_pq = match (&pass, &owner_dsa) {
            (Some(p), Some(k)) if owners_pass && p.is_hybrid() => {
                Some(p.verify_pq(note_id, version, &author, k).is_ok())
            }
            _ => None,
        };
        let author_dsa = if by_owner {
            owner_dsa
        } else if let Some(k) = pass
            .as_ref()
            .filter(|_| owners_pass)
            .and_then(EditorPass::editor_dsa)
        {
            Some(k.clone())
        } else {
            self.signer_dsa(&author)?
        };
        let edit_pq = match (&pq, &author_dsa) {
            (Some(proof), Some(k)) => Some(proof.verify(k).is_ok()),
            _ => None,
        };
        if pass_pq == Some(false) || edit_pq == Some(false) {
            return Ok(Err(BAD_SIGNATURE));
        }
        if !(by_owner || owners_pass) {
            return Ok(if strict || pq_strict {
                Err(NOT_AN_EDITOR)
            } else {
                Ok(data)
            });
        }
        // From `edits_pq_from` on, with the owner's key known: both
        // signatures on the edit, and an editor's pass is the owner's
        // hybrid one, holding under the owner's ML-DSA key.
        if pq_strict && (pq.is_none() || (!by_owner && pass_pq != Some(true))) {
            return Ok(Err(PQ_MISSING));
        }
        Ok(Ok(data))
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
        let pass = self.pass_for(note_id, version)?;
        Ok(sign_edit_hybrid(
            &self.identity,
            note_id,
            version,
            &Fixed(id),
            pass.as_ref(),
            data,
        )?)
    }

    /// The members the note's owner lets edit, for the passes of a new key,
    /// each with their ML-DSA key when a card here gives it (the pass then
    /// vouches for it, so readers without that card can check their edits).
    pub(crate) fn note_editors(&self, note_id: &str) -> Result<Vec<PassFor>> {
        let mut out = Vec::new();
        for (_, code, role) in self.store.members_with_roles(note_id)? {
            if role == "reader" {
                continue;
            }
            // A code that does not read gets no key either (see `rotate`).
            if let Ok(p) = crate::sync::parse_share_code(&code) {
                out.push((p, self.signer_dsa(&p)?));
            }
        }
        Ok(out)
    }
}

/// Seals `signed`, one of our edits from [`Workspace::sign_outgoing`] over
/// `data_len` bytes of CRDT data, with what comes before the data (its
/// signatures and pass, the same size for every edit by this author under
/// this pass) left out of the padding's rounding: rounded whole, a short
/// edit past those 5 to 12 KiB would land where the size classes are fine
/// enough to tell edits of a few characters apart.
pub(crate) fn seal_edit(
    key: &qn_crypto::NoteKey,
    note_id: &str,
    id: &UpdateId,
    signed: &[u8],
    data_len: usize,
) -> Result<Vec<u8>> {
    let fixed = signed.len().saturating_sub(data_len);
    Ok(key.seal_update_after(note_id, id, signed, fixed)?)
}

/// A pass written as `version:hex`, as the manifest carries it; `None` for
/// anything else (see [`parse_pass_hex`]).
pub(crate) fn parse_pass_text(text: &str) -> Option<(u32, EditorPass)> {
    let (v, h) = text.split_once(':')?;
    Some((v.parse().ok()?, parse_pass_hex(h)?))
}

/// A pass written in hex, as an invite carries it; `None` for anything
/// else, a text longer than a hybrid pass refused before it is decoded.
pub(crate) fn parse_pass_hex(hex: &str) -> Option<EditorPass> {
    if hex.len() > 2 * MAX_PASS_LEN {
        return None;
    }
    EditorPass::from_bytes(&from_hex(hex)?).ok()
}
