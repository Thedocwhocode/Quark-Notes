//! Key epochs: how a note changes key when someone loses access.
//!
//! Analogy: changing the lock on a shared flat. The owner cuts a new key,
//! puts one copy in a sealed envelope for each person who still lives there
//! (and one for themself), and pins the bundle to the door, signed. Whoever
//! was asked to leave finds no envelope with their name, so edits sealed
//! with the new key stay closed to them.
//!
//! The bundle travels inside the note's own log, so it always arrives
//! before the first edit sealed with the new key. It also carries the old
//! key sealed under the new one, so a device that only knows the newest
//! key can still walk back and read older history.
//!
//! On the wire ([`KeyEpoch::to_wire`], entrega 8b2) the epoch leaves out
//! its note id, in itself and in every envelope: whoever reads it already
//! knows which note's log it came from and puts the id back
//! ([`KeyEpoch::from_wire`]) before checking the signatures, which still
//! cover it. The server keeps the epoch without learning the note's id.
//!
//! From the ML-DSA delivery on, the owner also signs the epoch with
//! ML-DSA-87 (`pq_signature`, see [`crate::dsa`]). That one signature is
//! enough for the envelopes inside too: it covers each envelope's Ed25519
//! signature, which changes with any change to the envelope.

use serde::{Deserialize, Serialize};

use crate::{
    CryptoError, DsaKey, EditorPass, Identity, NoteKey, PASS_LEN, PublicIdentity, Recipient,
    ShareEnvelope, Signatory, aad, open, open_share, seal, seal_share,
};

/// Context bytes signed inside the envelopes of an epoch.
const EPOCH_CONTEXT: &[u8] = b"key-epoch";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEpoch {
    /// Empty on the wire (see [`KeyEpoch::to_wire`]); epochs from before
    /// entrega 8b2 still carry it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note_id: String,
    pub version: u32,
    pub owner: PublicIdentity,
    pub envelopes: Vec<ShareEnvelope>,
    /// The previous key, sealed under the new one.
    #[serde(with = "crate::b64")]
    pub prev: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
    /// Set on epochs made since signed edits: from this key on, the note
    /// takes only signed edits. Covered by the signature, so a server
    /// cannot take it off to let unsigned bytes back in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signed: bool,
    /// The editors' passes for this key (see [`EditorPass`]), sealed under
    /// it so the server does not learn who may edit.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub passes: Vec<u8>,
    /// The owner's ML-DSA-87 signature over the same bytes as `signature`.
    /// Absent on epochs from before ML-DSA; an app from before it ignores
    /// the field and checks `signature` as always.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub pq_signature: Vec<u8>,
    /// Set on epochs made since ML-DSA part c3: from this key on, every
    /// edit carries its author's ML-DSA signature too, and the passes are
    /// hybrid. Covered by the signature, like `signed`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edits_pq: bool,
}

/// An editor a new key cuts a pass for: their identity and, when the owner
/// holds their checked card with one, their ML-DSA-87 key (see
/// [`EditorPass::issue_hybrid`]).
pub type PassFor = (PublicIdentity, Option<DsaKey>);

/// Binds the sealed list of editor passes to its note and key version.
fn passes_aad(note_id: &str, version: u32) -> Vec<u8> {
    aad(
        "note/editor-passes",
        &[note_id.as_bytes(), &version.to_be_bytes()],
    )
}

/// Binds the old key, sealed under the new one, to the note and to both
/// versions, so a member who joins later can still read older history.
fn prev_aad(note_id: &str, new_v: u32, old_v: u32) -> Vec<u8> {
    aad(
        "note/keychain",
        &[
            note_id.as_bytes(),
            &new_v.to_be_bytes(),
            &old_v.to_be_bytes(),
        ],
    )
}

impl KeyEpoch {
    /// The bytes that go to the server: the epoch without its note id, in
    /// itself and in each envelope. Nothing else changes, and every
    /// signature still covers the id, which the reader puts back.
    pub fn to_wire(&self) -> Result<Vec<u8>, CryptoError> {
        let mut bare = self.clone();
        bare.note_id.clear();
        for e in &mut bare.envelopes {
            e.note_id.clear();
        }
        serde_json::to_vec(&bare).map_err(|_| CryptoError::Format("key epoch does not serialize"))
    }

    /// Reads an epoch of `note_id` as [`KeyEpoch::to_wire`] wrote it, or as
    /// an app before entrega 8b2 did, with the id in clear. The id comes
    /// from the log the epoch was read from; an epoch or envelope that
    /// names another note is refused. An epoch moved to another note's log
    /// gets that note's id here and fails its signatures in
    /// [`KeyEpoch::verify`].
    pub fn from_wire(data: &[u8], note_id: &str) -> Result<Self, CryptoError> {
        let mut epoch: Self =
            serde_json::from_slice(data).map_err(|_| CryptoError::Format("not a key epoch"))?;
        let ids = std::iter::once(&mut epoch.note_id)
            .chain(epoch.envelopes.iter_mut().map(|e| &mut e.note_id));
        for id in ids {
            if id.is_empty() {
                note_id.clone_into(id);
            } else if id != note_id {
                return Err(CryptoError::Format("the key epoch names another note"));
            }
        }
        Ok(epoch)
    }

    /// Builds the epoch for `new` (the version after `old`), with one
    /// envelope per recipient. Include the owner among the recipients so the
    /// owner's other devices learn the key from the log too.
    ///
    /// This is the epoch from before signed edits, which leaves the note
    /// open to unsigned updates; new key changes use
    /// [`KeyEpoch::create_signed`].
    pub fn create(
        owner: &Identity,
        note_id: &str,
        old: &NoteKey,
        new: &NoteKey,
        recipients: &[Recipient],
    ) -> Result<Self, CryptoError> {
        Self::build(owner, note_id, old, new, recipients, None, false)
    }

    /// The same, for a note that takes only signed edits, each with both of
    /// its author's signatures, from `new` on, with a hybrid pass for each
    /// of `editors` (the owner needs none).
    pub fn create_signed(
        owner: &Identity,
        note_id: &str,
        old: &NoteKey,
        new: &NoteKey,
        recipients: &[Recipient],
        editors: &[PassFor],
    ) -> Result<Self, CryptoError> {
        Self::build(owner, note_id, old, new, recipients, Some(editors), true)
    }

    /// The same as [`KeyEpoch::create_signed`], marked `edits_pq` only when
    /// `edits_pq` says so; unmarked, it carries classic passes, as a signed
    /// epoch from before ML-DSA part c3. For an epoch that announces again,
    /// on a new server, a key the note already uses: marking it would make
    /// the history already written under that key, signed only with
    /// Ed25519, need ML-DSA signatures it never had.
    pub fn create_signed_marked(
        owner: &Identity,
        note_id: &str,
        old: &NoteKey,
        new: &NoteKey,
        recipients: &[Recipient],
        editors: &[PassFor],
        edits_pq: bool,
    ) -> Result<Self, CryptoError> {
        Self::build(
            owner,
            note_id,
            old,
            new,
            recipients,
            Some(editors),
            edits_pq,
        )
    }

    /// Shared body of the public constructors: checks the new version
    /// comes right after the old one, seals the new key to every recipient,
    /// keeps the old key under the new one, seals the editors' passes when
    /// there are any (hybrid when `pq` marks a signed epoch `edits_pq`,
    /// classic otherwise) and signs the whole epoch.
    fn build(
        owner: &Identity,
        note_id: &str,
        old: &NoteKey,
        new: &NoteKey,
        recipients: &[Recipient],
        editors: Option<&[PassFor]>,
        pq: bool,
    ) -> Result<Self, CryptoError> {
        if old.version.checked_add(1) != Some(new.version) {
            return Err(CryptoError::Format(
                "a key epoch must follow the previous version",
            ));
        }
        let envelopes = recipients
            .iter()
            .map(|r| seal_share(owner, r, note_id, new, EPOCH_CONTEXT))
            .collect::<Result<Vec<_>, _>>()?;
        let prev = seal(
            &new.key,
            &prev_aad(note_id, new.version, old.version),
            old.key.expose(),
        )?;
        let mut epoch = Self {
            note_id: note_id.to_owned(),
            version: new.version,
            owner: owner.public(),
            envelopes,
            prev,
            signature: Vec::new(),
            signed: editors.is_some(),
            passes: Vec::new(),
            pq_signature: Vec::new(),
            edits_pq: editors.is_some() && pq,
        };
        if let Some(editors) = editors.filter(|e| !e.is_empty()) {
            // Each entry: the editor, then, marked `edits_pq`, the pass's
            // length (two bytes) and the hybrid pass, whose length depends
            // on whether it names the editor's ML-DSA key; unmarked, the
            // classic pass of fixed length, as before ML-DSA part c3.
            let mut plain = zeroize::Zeroizing::new(Vec::new());
            for (e, dsa) in editors {
                plain.extend_from_slice(&e.x25519);
                plain.extend_from_slice(&e.ed25519);
                if epoch.edits_pq {
                    let pass =
                        EditorPass::issue_hybrid(owner, note_id, new.version, e, dsa.as_ref())?;
                    let pass = pass.to_bytes();
                    let len = u16::try_from(pass.len()).expect("a pass fits in two bytes");
                    plain.extend_from_slice(&len.to_be_bytes());
                    plain.extend_from_slice(&pass);
                } else {
                    plain.extend_from_slice(
                        &EditorPass::issue(owner, note_id, new.version, e).to_bytes(),
                    );
                }
            }
            epoch.passes = seal(&new.key, &passes_aad(note_id, new.version), &plain)?;
        }
        let msg = epoch.signed_bytes();
        epoch.signature = owner.sign(&msg).to_vec();
        epoch.pq_signature = owner.sign_pq(&msg)?;
        Ok(epoch)
    }

    /// The exact bytes the owner signs: note, owner, previous key, version,
    /// each envelope's recipient and signature (not the whole envelope) and,
    /// for signed-edit epochs, the passes. The rest of an envelope, its
    /// sealed key included, is covered by the envelope's own signature,
    /// which is checked when it is opened in [`KeyEpoch::key_for`].
    fn signed_bytes(&self) -> Vec<u8> {
        let mut fields: Vec<&[u8]> = vec![
            self.note_id.as_bytes(),
            &self.owner.x25519,
            &self.owner.ed25519,
            &self.prev,
        ];
        let version = self.version.to_be_bytes();
        fields.push(&version);
        for e in &self.envelopes {
            fields.push(&e.recipient_x25519);
            fields.push(&e.signature);
        }
        // Epochs from before signed edits keep the bytes they were signed
        // over; a signed one adds a marker and its passes.
        if self.signed {
            fields.push(b"signed-edits");
            fields.push(&self.passes);
        }
        // And one since ML-DSA part c3 adds a second marker: a server that
        // took it off would turn the epoch's signatures false.
        if self.edits_pq {
            fields.push(b"pq-edits");
        }
        aad("key-epoch", &fields)
    }

    /// Checks the epoch was signed by `owner` and that every envelope in it
    /// names this note, version, owner and the epoch context and carries a
    /// valid signature of its own. The epoch's signature covers each
    /// envelope's signature, and each envelope's signature covers the rest
    /// of that envelope, so any change anywhere is refused here, not only
    /// by the one member the changed envelope was meant for.
    ///
    /// `owner` is the owner's identity alone, or with their ML-DSA key from
    /// their checked card ([`Signatory::hybrid`]); with the key, the epoch's
    /// ML-DSA signature is required too (see [`crate::dsa`]).
    pub fn verify<'a>(&self, owner: impl Into<Signatory<'a>>) -> Result<(), CryptoError> {
        let owner = owner.into();
        let owner_id = owner.identity;
        if &self.owner != owner_id {
            return Err(CryptoError::Signature);
        }
        owner.verify(&self.signed_bytes(), &self.signature, &self.pq_signature)?;
        for e in &self.envelopes {
            if e.note_id != self.note_id
                || e.version != self.version
                || &e.sender != owner_id
                || e.context != EPOCH_CONTEXT
            {
                return Err(CryptoError::Signature);
            }
            e.check_signature(owner_id.into())?;
        }
        Ok(())
    }

    /// The new key, if this epoch has an envelope for `me`. `None` means
    /// `me` was removed from the note. Call [`KeyEpoch::verify`] first.
    pub fn key_for(&self, me: &Identity) -> Result<Option<NoteKey>, CryptoError> {
        let mine = me.public().x25519;
        match self.envelopes.iter().find(|e| e.recipient_x25519 == mine) {
            Some(e) => open_share(me, e, &self.owner).map(Some),
            None => Ok(None),
        }
    }

    /// The editors' passes this epoch carries, opened with its key. Each is
    /// checked: signed by this epoch's owner for this note and version (with
    /// Ed25519; the ML-DSA half of a hybrid pass is checked by whoever keeps
    /// it, with the owner's key from their card). An epoch from before
    /// signed edits carries none; one since ML-DSA part c3 carries only
    /// hybrid passes. Call [`KeyEpoch::verify`] first.
    pub fn editor_passes(
        &self,
        new: &NoteKey,
    ) -> Result<Vec<(PublicIdentity, EditorPass)>, CryptoError> {
        const WRONG: CryptoError = CryptoError::Format("editor passes have the wrong length");
        if new.version != self.version {
            return Err(CryptoError::Format("wrong key for this epoch"));
        }
        if self.passes.is_empty() {
            return Ok(Vec::new());
        }
        let plain = zeroize::Zeroizing::new(open(
            &new.key,
            &passes_aad(&self.note_id, self.version),
            &self.passes,
        )?);
        // Split into (editor, pass bytes): fixed-length classic passes
        // before ML-DSA part c3, length-prefixed hybrid ones since.
        let mut entries: Vec<(&[u8], &[u8])> = Vec::new();
        if self.edits_pq {
            let mut rest: &[u8] = &plain;
            while !rest.is_empty() {
                if rest.len() < 66 {
                    return Err(WRONG);
                }
                let len = u16::from_be_bytes([rest[64], rest[65]]) as usize;
                if rest.len() < 66 + len {
                    return Err(WRONG);
                }
                entries.push((&rest[..64], &rest[66..66 + len]));
                rest = &rest[66 + len..];
            }
        } else {
            if plain.len() % (64 + PASS_LEN) != 0 {
                return Err(WRONG);
            }
            let (chunks, rest) = plain.as_chunks::<{ 64 + PASS_LEN }>();
            debug_assert!(rest.is_empty(), "length checked above");
            entries.extend(chunks.iter().map(|c| (&c[..64], &c[64..])));
        }
        entries
            .into_iter()
            .map(|(who, raw)| {
                let editor = PublicIdentity {
                    x25519: who[..32].try_into().expect("32 bytes"),
                    ed25519: who[32..64].try_into().expect("32 bytes"),
                };
                let pass = EditorPass::from_bytes(raw)?;
                if pass.owner != self.owner || pass.is_hybrid() != self.edits_pq {
                    return Err(CryptoError::Signature);
                }
                pass.verify(&self.note_id, self.version, &editor)?;
                Ok((editor, pass))
            })
            .collect()
    }

    /// The key before this epoch's, recovered with this epoch's key.
    pub fn previous(&self, new: &NoteKey) -> Result<NoteKey, CryptoError> {
        if new.version != self.version || self.version < 2 {
            return Err(CryptoError::Format("wrong key for this epoch"));
        }
        let old_v = self.version - 1;
        let raw = zeroize::Zeroizing::new(open(
            &new.key,
            &prev_aad(&self.note_id, self.version, old_v),
            &self.prev,
        )?);
        NoteKey::from_raw(&raw, old_v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MasterKey;

    fn person() -> Identity {
        Identity::from_master(&MasterKey::generate().unwrap())
    }

    /// An owner and an editor, Bia, with a note key and its rotation, both
    /// of them receiving the new one.
    fn owner_and_bia() -> (Identity, Identity, NoteKey, NoteKey, [Recipient; 2]) {
        let (owner, bia) = (person(), person());
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let to = [owner.public(), bia.public()].map(Recipient::from);
        (owner, bia, old, new, to)
    }

    #[test]
    fn only_remaining_members_get_the_new_key() {
        let owner = person();
        let stays = person();
        let leaves = person();
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let to = [owner.public(), stays.public()].map(Recipient::from);
        let epoch = KeyEpoch::create(&owner, "n1", &old, &new, &to).unwrap();
        epoch.verify(&owner.public()).unwrap();
        assert_eq!(epoch.key_for(&stays).unwrap(), Some(new.clone()));
        assert_eq!(epoch.key_for(&owner).unwrap(), Some(new.clone()));
        assert_eq!(epoch.key_for(&leaves).unwrap(), None);
        assert_eq!(epoch.previous(&new).unwrap(), old);
    }

    #[test]
    fn a_signed_epoch_carries_passes_only_for_its_editors() {
        let (owner, bia, dan) = (person(), person(), person());
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let to = [owner.public(), bia.public(), dan.public()].map(Recipient::from);
        let editors = [(bia.public(), Some(bia.dsa_key()))];
        let epoch = KeyEpoch::create_signed(&owner, "n1", &old, &new, &to, &editors).unwrap();
        epoch.verify(&owner.public()).unwrap();
        assert!(epoch.signed && epoch.edits_pq);
        let passes = epoch.editor_passes(&new).unwrap();
        assert_eq!(passes.len(), 1);
        assert_eq!(passes[0].0, bia.public());
        // Hybrid since ML-DSA part c3, vouching for Bia's ML-DSA key.
        let pass = &passes[0].1;
        pass.verify_pq("n1", new.version, &bia.public(), &owner.dsa_key())
            .unwrap();
        assert_eq!(pass.editor_dsa(), Some(&bia.dsa_key()));
        // Through JSON, as it travels.
        let back: KeyEpoch = serde_json::from_slice(&serde_json::to_vec(&epoch).unwrap()).unwrap();
        back.verify(&owner.public()).unwrap();
        assert_eq!(back.editor_passes(&new).unwrap(), passes);
        // The old key does not open them.
        assert!(epoch.editor_passes(&old).is_err());

        // Taking the mark off, or the passes, or swapping them for others,
        // breaks the owner's signature.
        let mut unmarked = epoch.clone();
        unmarked.signed = false;
        assert!(unmarked.verify(&owner.public()).is_err());
        let mut classic = epoch.clone();
        classic.edits_pq = false;
        assert!(classic.verify(&owner.public()).is_err());
        let mut emptied = epoch.clone();
        emptied.passes.clear();
        assert!(emptied.verify(&owner.public()).is_err());
        let other = KeyEpoch::create_signed(&owner, "n1", &old, &new, &to, &[(dan.public(), None)])
            .unwrap();
        let mut swapped = epoch;
        swapped.passes = other.passes;
        assert!(swapped.verify(&owner.public()).is_err());

        // No editors: still marked, with no passes.
        let alone = KeyEpoch::create_signed(&owner, "n1", &old, &new, &to, &[]).unwrap();
        alone.verify(&owner.public()).unwrap();
        assert!(alone.signed && alone.edits_pq && alone.editor_passes(&new).unwrap().is_empty());
        // An epoch from before signed edits: unmarked, no passes, and its
        // JSON has neither field, as older apps wrote it.
        let legacy = KeyEpoch::create(&owner, "n1", &old, &new, &to).unwrap();
        assert!(!legacy.signed && legacy.editor_passes(&new).unwrap().is_empty());
        let json = String::from_utf8(serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert!(!json.contains("signed") && !json.contains("passes") && !json.contains("edits_pq"));
    }

    /// An epoch announcing again a key the note already uses, made before
    /// its owner moved it to edits with both signatures: signed, not marked
    /// `edits_pq`, with classic passes that read; the mark still covered by
    /// the signature.
    #[test]
    fn an_epoch_can_be_signed_without_the_pq_mark() {
        let (owner, bia, old, new, to) = owner_and_bia();
        let editors = [(bia.public(), Some(bia.dsa_key()))];
        let epoch =
            KeyEpoch::create_signed_marked(&owner, "n1", &old, &new, &to, &editors, false).unwrap();
        epoch.verify(&owner.public()).unwrap();
        assert!(epoch.signed && !epoch.edits_pq);
        let passes = epoch.editor_passes(&new).unwrap();
        assert_eq!(passes.len(), 1);
        assert!(!passes[0].1.is_hybrid());
        passes[0]
            .1
            .verify("n1", new.version, &bia.public())
            .unwrap();
        let mut marked = epoch;
        marked.edits_pq = true;
        assert!(marked.verify(&owner.public()).is_err());
        let pq =
            KeyEpoch::create_signed_marked(&owner, "n1", &old, &new, &to, &editors, true).unwrap();
        assert!(pq.edits_pq && pq.editor_passes(&new).unwrap()[0].1.is_hybrid());
    }

    /// A signed epoch with a classic pass, written by v0.9.54 (commit
    /// 4a86cb0) before ML-DSA part c3 and kept as it was: its passes still
    /// read, classic, and a hybrid pass slipped into it is refused (the
    /// epoch says which kind it carries).
    #[test]
    fn an_epoch_from_before_hybrid_passes_still_reads() {
        #[derive(Deserialize)]
        struct Fixture {
            epoch: KeyEpoch,
            key: String,
            version: u32,
            editor: PublicIdentity,
        }
        let f: Fixture =
            serde_json::from_str(include_str!("fixtures/epoch-with-pass-v0.9.54.json")).unwrap();
        let raw: Vec<u8> = (0..f.key.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&f.key[i..i + 2], 16).unwrap())
            .collect();
        let key = NoteKey::from_raw(&raw, f.version).unwrap();
        f.epoch.verify(&f.epoch.owner).unwrap();
        assert!(f.epoch.signed && !f.epoch.edits_pq);
        let passes = f.epoch.editor_passes(&key).unwrap();
        assert_eq!(passes.len(), 1);
        assert_eq!(passes[0].0, f.editor);
        assert!(!passes[0].1.is_hybrid());
        passes[0].1.verify("n1", f.version, &f.editor).unwrap();
        // Marked hybrid after the fact: the owner's signature breaks, and
        // the classic passes do not read as hybrid ones.
        let mut marked = f.epoch.clone();
        marked.edits_pq = true;
        assert!(marked.verify(&f.epoch.owner).is_err());
        assert!(marked.editor_passes(&key).is_err());
    }

    #[test]
    fn hybrid_passes_cut_short_or_padded_are_refused() {
        let (owner, bia, old, new, to) = owner_and_bia();
        let editors = [(bia.public(), None)];
        let mut epoch = KeyEpoch::create_signed(&owner, "n1", &old, &new, &to, &editors).unwrap();
        let plain = open(&new.key, &passes_aad("n1", new.version), &epoch.passes).unwrap();
        for bad in [
            &plain[..plain.len() - 1],
            &plain[..65],
            &[&plain[..], &[0]].concat(),
        ] {
            epoch.passes = seal(&new.key, &passes_aad("n1", new.version), bad).unwrap();
            assert!(epoch.editor_passes(&new).is_err(), "{} bytes", bad.len());
        }
    }

    #[test]
    fn a_forged_or_tampered_epoch_is_refused() {
        let owner = person();
        let mallory = person();
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        // Signed by someone else than the owner.
        let forged =
            KeyEpoch::create(&mallory, "n1", &old, &new, &[owner.public().into()]).unwrap();
        assert!(forged.verify(&owner.public()).is_err());
        // An envelope dropped after signing.
        let mut cut = KeyEpoch::create(
            &owner,
            "n1",
            &old,
            &new,
            &[owner.public().into(), mallory.public().into()],
        )
        .unwrap();
        cut.envelopes.pop();
        assert!(cut.verify(&owner.public()).is_err());
        // A change inside one envelope (its sealed key, its ephemeral key or
        // its context) is refused by verify, for every reader, and not only
        // when its own recipient tries to open it. Found by the property
        // tests: the epoch signs each envelope's signature, not its bytes.
        let good = KeyEpoch::create(
            &owner,
            "n1",
            &old,
            &new,
            &[owner.public().into(), mallory.public().into()],
        )
        .unwrap();
        let mut sealed = good.clone();
        sealed.envelopes[1].sealed[0] ^= 1;
        let mut ephemeral = good.clone();
        ephemeral.envelopes[1].ephemeral[0] ^= 1;
        let mut context = good.clone();
        context.envelopes[1].context.push(0);
        for bad in [sealed, ephemeral, context] {
            assert_eq!(bad.verify(&owner.public()), Err(CryptoError::Signature));
        }
        good.verify(&owner.public()).unwrap();
        // Skipping a version is refused at creation.
        let far = new.rotate().unwrap();
        assert!(KeyEpoch::create(&owner, "n1", &old, &far, &[]).is_err());
        // So is wrapping around after the last version.
        let last = NoteKey {
            key: old.key,
            version: u32::MAX,
        };
        let zero = NoteKey {
            key: new.key,
            version: 0,
        };
        assert!(KeyEpoch::create(&owner, "n1", &last, &zero, &[]).is_err());
    }

    /// An epoch can mix classic and hybrid envelopes: a member whose card is
    /// known gets the hybrid one, and changing its ML-KEM ciphertext breaks
    /// the epoch for everyone, not only for that member.
    #[test]
    fn an_epoch_carries_hybrid_envelopes() {
        let (owner, member) = (person(), person());
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let card = member.kem_card().unwrap().verify(&member.public()).unwrap();
        let epoch = KeyEpoch::create_signed(
            &owner,
            "n1",
            &old,
            &new,
            &[owner.public().into(), card],
            &[],
        )
        .unwrap();
        epoch.verify(&owner.public()).unwrap();
        assert_eq!(epoch.envelopes[0].suite, crate::SUITE_CLASSIC);
        assert_eq!(epoch.envelopes[1].suite, crate::SUITE_HYBRID);
        assert_eq!(epoch.key_for(&member).unwrap(), Some(new.clone()));
        assert_eq!(epoch.key_for(&owner).unwrap(), Some(new));
        let mut changed = epoch;
        changed.envelopes[1].kem_ct[0] ^= 1;
        assert!(changed.verify(&owner.public()).is_err());
    }

    /// Entrega 8b2: the wire form names no note, a member who knows the
    /// log reads it whole, and the same bytes read as another note's fail
    /// their signatures (the server cannot move an epoch between notes).
    #[test]
    fn the_wire_form_leaves_the_note_id_out() {
        let (owner, member) = (person(), person());
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let id = "0193b2c4-7d5e-7a10-8f00-aaaaaaaaaaaa";
        let to = [owner.public(), member.public()].map(Recipient::from);
        let epoch =
            KeyEpoch::create_signed(&owner, id, &old, &new, &to, &[(member.public(), None)])
                .unwrap();
        let wire = epoch.to_wire().unwrap();
        assert!(!wire.windows(id.len()).any(|w| w == id.as_bytes()));
        assert!(!wire.windows(9).any(|w| w == b"\"note_id\""));
        let back = KeyEpoch::from_wire(&wire, id).unwrap();
        assert_eq!(back, epoch);
        back.verify(&owner.public()).unwrap();
        assert_eq!(back.key_for(&member).unwrap(), Some(new.clone()));
        assert_eq!(back.previous(&new).unwrap(), old);
        let moved = KeyEpoch::from_wire(&wire, "another-note").unwrap();
        assert!(moved.verify(&owner.public()).is_err());
        assert!(moved.key_for(&member).is_err());
    }

    /// A signed epoch of note "n1" written by v0.9.49 (commit c121e7f),
    /// before entrega 8b2, with its note id in clear: recorded then and
    /// kept as it was, so a change to the format here cannot move it.
    const V0_9_49_EPOCH: &str = r#"{"note_id":"n1","version":2,"owner":{"x25519":"SsU5eOFGkkvsSvkUebAglCDnri+/s41RMOkGWFDFog0=","ed25519":"EQghHMBOQ0eDqSyiBGUmqpguO7v7Dwh0B0VLCAXJpU4="},"envelopes":[{"note_id":"n1","version":2,"sender":{"x25519":"SsU5eOFGkkvsSvkUebAglCDnri+/s41RMOkGWFDFog0=","ed25519":"EQghHMBOQ0eDqSyiBGUmqpguO7v7Dwh0B0VLCAXJpU4="},"recipient_x25519":"SsU5eOFGkkvsSvkUebAglCDnri+/s41RMOkGWFDFog0=","ephemeral":"xwgj6nwZ0QbGRetApB1v8Xls3/7MY6djoOF2J8t5PiQ=","sealed":"3UzcClM6pSxAcAYu1QPiaK5kLvbko4Hoz+ucah3v0NXrQqtVX3V4ndY8d1DQLGwDro1C3Fv6fz2KXtVN1i9xPiDSEQtpKvCX","context":"a2V5LWVwb2No","signature":"IQhV4BBF5wTXy48Wk0s2xkzzQ3KEPY64AfsipDgn8ZgKklFWCq1mkERP/NNZb0dScVbDgomOo3CpF6w682WrCQ=="}],"prev":"CrhzgcIdmEoBQi0fB1pmo1aVSXlhnSDBUcztIGrCG8RO25dvBC3h6e1D6/7+3BtIHFWjAnQJ98EClzaAQ6ZrWOMcn53Tz2JY","signature":"hljCFjqtpNmHShq2wGomj/41dlLIRbaWGtRufMTiE4m7q5crwOSNaETaZ7dubFkNERdMMPO60H5tZ5SgzSQVDA==","signed":true}"#;

    /// The epoch's ML-DSA signature: required once the owner's ML-DSA key
    /// is known, ignored before (as an app from before ML-DSA ignores it).
    /// Stripping it, swapping it or checking with someone else's ML-DSA
    /// key is refused; the frozen epoch from before ML-DSA still checks
    /// with the owner's identity alone, and is refused once the ML-DSA key
    /// is required, as anything without that signature is.
    #[test]
    fn an_epoch_carries_a_required_ml_dsa_signature() {
        let (owner, bia, mallory) = (person(), person(), person());
        let old = NoteKey::generate().unwrap();
        let new = old.rotate().unwrap();
        let to = [owner.public(), bia.public()].map(Recipient::from);
        let epoch = KeyEpoch::create(&owner, "n1", &old, &new, &to).unwrap();
        assert_eq!(epoch.pq_signature.len(), crate::DSA_SIG_LEN);
        let (id, dsa) = (owner.public(), owner.dsa_key());
        epoch.verify(Signatory::hybrid(&id, &dsa)).unwrap();
        epoch.verify(&id).unwrap();
        let wrong = mallory.dsa_key();
        assert!(epoch.verify(Signatory::hybrid(&id, &wrong)).is_err());
        let mut stripped = epoch.clone();
        stripped.pq_signature.clear();
        assert!(stripped.verify(Signatory::hybrid(&id, &dsa)).is_err());
        stripped.verify(&id).unwrap();
        // Another epoch's ML-DSA signature, over different bytes.
        let other = KeyEpoch::create(&owner, "n2", &old, &new, &to).unwrap();
        let mut swapped = epoch.clone();
        swapped.pq_signature = other.pq_signature;
        assert!(swapped.verify(Signatory::hybrid(&id, &dsa)).is_err());
        // The ML-DSA signature survives the wire form.
        let back = KeyEpoch::from_wire(&epoch.to_wire().unwrap(), "n1").unwrap();
        back.verify(Signatory::hybrid(&id, &dsa)).unwrap();
        let frozen = KeyEpoch::from_wire(V0_9_49_EPOCH.as_bytes(), "n1").unwrap();
        frozen.verify(&frozen.owner).unwrap();
        assert!(
            frozen
                .verify(Signatory::hybrid(&frozen.owner, &dsa))
                .is_err()
        );
    }

    /// An epoch written before entrega 8b2 still reads and verifies; read as
    /// another note's it is refused outright; and it leaves in the new wire
    /// form unchanged but for the id.
    #[test]
    fn an_older_epoch_with_its_note_id_still_reads() {
        let epoch = KeyEpoch::from_wire(V0_9_49_EPOCH.as_bytes(), "n1").unwrap();
        epoch.verify(&epoch.owner).unwrap();
        assert!(KeyEpoch::from_wire(V0_9_49_EPOCH.as_bytes(), "n2").is_err());
        let wire = epoch.to_wire().unwrap();
        assert!(!wire.windows(9).any(|w| w == b"\"note_id\""));
        assert_eq!(KeyEpoch::from_wire(&wire, "n1").unwrap(), epoch);
        let mut mixed = epoch;
        mixed.note_id.clear();
        mixed.envelopes[0].note_id = "n2".into();
        let mixed = serde_json::to_vec(&mixed).unwrap();
        assert!(KeyEpoch::from_wire(&mixed, "n1").is_err());
    }
}
