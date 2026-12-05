//! Signed edits (finding 1 of the threat model).
//!
//! Analogy: everyone in a shared flat has the same front-door key, so the
//! key alone cannot tell the tenant who may repaint from the guest who may
//! only look. So every change on the wall now carries its author's
//! signature, and a tenant's change also carries a pass the owner signed:
//! "this person may repaint while this lock is on the door". A guest, or
//! the building manager on their behalf, can still put paint on the wall,
//! but nobody who checks the signature and the pass will take it for a
//! real change.
//!
//! Each edit checks on its own, so it does not matter in which order edits
//! arrive or whether older history was folded away. Everything here sits
//! inside the note's ciphertext: the server sees neither who wrote an edit
//! nor who may edit.
//!
//! - A pass ([`EditorPass`]) is the owner's identity and the owner's
//!   signature over the note, one key version and the editor's identity.
//!   Taking write access away moves the note to a new key, and passes are
//!   only cut for the editors who still have it.
//! - An edit is `MAGIC ‖ 1 ‖ author ‖ signature ‖ pass length ‖ pass ‖
//!   data`. The author's signature covers the note, the key version, the
//!   update id, the author's whole identity, the pass and the data. The
//!   owner's own edits carry no pass.
//!
//! Since ML-DSA part c3 (v0.9.55) both carry the second, post-quantum
//! signature (see [`crate::dsa`]):
//!
//! - A hybrid pass is signed by the owner with Ed25519 and ML-DSA-87 over
//!   the same bytes, which also hold the editor's ML-DSA key when the owner
//!   knows it. The owner vouches for that key, so a member who never saw
//!   the editor's card can still check the editor's second signature.
//! - A hybrid edit is `MAGIC ‖ 2 ‖ author ‖ signature ‖ pass length (two
//!   bytes) ‖ pass ‖ ML-DSA signature ‖ data`, both signatures over the
//!   same bytes. Which ML-DSA key it must hold under is the caller's to
//!   say (the owner's from their card, the editor's from the pass), so
//!   [`open_signed`] hands that check back as a [`PqProof`].
//!
//! An update from before this format (a bare CRDT update, which starts with
//! Loro's own header) opens as [`Signed::Legacy`]; the caller decides
//! whether that note still takes one.

use qn_sync_proto::UpdateId;

use crate::{CryptoError, DSA_KEY_LEN, DSA_SIG_LEN, DsaKey, Identity, PublicIdentity, aad};

/// What every signed plaintext starts with. Loro's exports start with
/// `loro`, so a legacy update never matches it.
pub const SIGNED_MAGIC: [u8; 4] = *b"qns\x01";

const EDIT: u8 = 1;
/// An edit with the author's ML-DSA-87 signature too (ML-DSA part c3).
const EDIT_PQ: u8 = 2;
const IDENTITY_LEN: usize = 64;
const SIG_LEN: usize = 64;
/// The bytes of a classic pass: the owner's identity and their signature.
pub const PASS_LEN: usize = IDENTITY_LEN + SIG_LEN;
/// The bytes of the longest pass: a hybrid one that names the editor's
/// ML-DSA key (owner, Ed25519 signature, flag, key, ML-DSA signature).
pub const MAX_PASS_LEN: usize = PASS_LEN + 1 + DSA_KEY_LEN + DSA_SIG_LEN;
const EDIT_HEADER: usize = SIGNED_MAGIC.len() + 1 + IDENTITY_LEN + SIG_LEN + 1;
/// A hybrid edit's header: as [`EDIT_HEADER`], with a two-byte pass length.
const EDIT_PQ_HEADER: usize = EDIT_HEADER + 1;

/// Appends a public identity as its X25519 then Ed25519 bytes.
fn push_identity(out: &mut Vec<u8>, p: &PublicIdentity) {
    out.extend_from_slice(&p.x25519);
    out.extend_from_slice(&p.ed25519);
}

/// Reads a public identity written by `push_identity`; the caller checks
/// the slice holds at least 64 bytes.
fn read_identity(b: &[u8]) -> PublicIdentity {
    PublicIdentity {
        x25519: b[..32].try_into().expect("32 bytes"),
        ed25519: b[32..64].try_into().expect("32 bytes"),
    }
}

/// The owner's word that one person may edit a note while one key version
/// is in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorPass {
    /// Who signed it. The caller checks that this is the note's owner.
    pub owner: PublicIdentity,
    signature: [u8; SIG_LEN],
    /// The ML-DSA half, on passes cut since ML-DSA part c3.
    pq: Option<PassPq>,
}

/// The post-quantum half of a hybrid pass.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PassPq {
    /// The editor's ML-DSA-87 key, as the owner knew it from the editor's
    /// card; `None` when the owner had no card with one for them yet.
    editor_dsa: Option<DsaKey>,
    /// The owner's ML-DSA-87 signature over the same bytes as `signature`.
    signature: Vec<u8>,
}

/// What the owner signs to let one editor edit one note at one key version
/// (a classic pass).
fn pass_bytes(note_id: &str, version: u32, editor: &PublicIdentity) -> Vec<u8> {
    aad(
        "note/editor-pass",
        &[
            note_id.as_bytes(),
            &version.to_be_bytes(),
            &editor.x25519,
            &editor.ed25519,
        ],
    )
}

/// What the owner signs, with both keys, for a hybrid pass: the same as a
/// classic pass plus the editor's ML-DSA key (empty when unknown), under a
/// tag of its own so a classic signature never stands for a hybrid pass.
fn pass_bytes_pq(
    note_id: &str,
    version: u32,
    editor: &PublicIdentity,
    editor_dsa: Option<&DsaKey>,
) -> Vec<u8> {
    let key = editor_dsa.map(DsaKey::to_bytes).unwrap_or_default();
    aad(
        "note/editor-pass/2",
        &[
            note_id.as_bytes(),
            &version.to_be_bytes(),
            &editor.x25519,
            &editor.ed25519,
            &key,
        ],
    )
}

impl EditorPass {
    /// A classic pass, as apps before ML-DSA part c3 cut them: kept to read
    /// and test the history they wrote. The app cuts hybrid passes now
    /// ([`EditorPass::issue_hybrid`]).
    #[doc(hidden)]
    pub fn issue(owner: &Identity, note_id: &str, version: u32, editor: &PublicIdentity) -> Self {
        Self {
            owner: owner.public(),
            signature: owner.sign(&pass_bytes(note_id, version, editor)),
            pq: None,
        }
    }

    /// A hybrid pass cut by the owner for `editor`, for `note_id` under key
    /// `version`, signed with both of the owner's keys. `editor_dsa` is the
    /// editor's ML-DSA key from their checked card, when the owner has one:
    /// with it, the editor's edits under this pass must carry their ML-DSA
    /// signature too.
    pub fn issue_hybrid(
        owner: &Identity,
        note_id: &str,
        version: u32,
        editor: &PublicIdentity,
        editor_dsa: Option<&DsaKey>,
    ) -> Result<Self, CryptoError> {
        let msg = pass_bytes_pq(note_id, version, editor, editor_dsa);
        Ok(Self {
            owner: owner.public(),
            signature: owner.sign(&msg),
            pq: Some(PassPq {
                editor_dsa: editor_dsa.cloned(),
                signature: owner.sign_pq(&msg)?,
            }),
        })
    }

    /// Checks that `self.owner` signed it with Ed25519 for exactly this
    /// note, version and editor. The ML-DSA half needs the owner's ML-DSA
    /// key, which only the caller knows ([`EditorPass::verify_pq`]).
    pub fn verify(
        &self,
        note_id: &str,
        version: u32,
        editor: &PublicIdentity,
    ) -> Result<(), CryptoError> {
        let msg = match &self.pq {
            None => pass_bytes(note_id, version, editor),
            Some(pq) => pass_bytes_pq(note_id, version, editor, pq.editor_dsa.as_ref()),
        };
        self.owner.verify(&msg, &self.signature)
    }

    /// Checks both of the owner's signatures, with `owner_dsa` the owner's
    /// ML-DSA key from their checked card. A classic pass is refused here:
    /// it has no ML-DSA signature to hold.
    pub fn verify_pq(
        &self,
        note_id: &str,
        version: u32,
        editor: &PublicIdentity,
        owner_dsa: &DsaKey,
    ) -> Result<(), CryptoError> {
        let pq = self.pq.as_ref().ok_or(CryptoError::Signature)?;
        self.verify(note_id, version, editor)?;
        owner_dsa.verify(
            &pass_bytes_pq(note_id, version, editor, pq.editor_dsa.as_ref()),
            &pq.signature,
        )
    }

    /// Whether this pass carries the owner's ML-DSA signature (one cut
    /// since ML-DSA part c3).
    pub fn is_hybrid(&self) -> bool {
        self.pq.is_some()
    }

    /// The editor's ML-DSA key the owner vouched for in this pass, if any.
    /// Trust it only after [`EditorPass::verify_pq`] held.
    pub fn editor_dsa(&self) -> Option<&DsaKey> {
        self.pq.as_ref().and_then(|p| p.editor_dsa.as_ref())
    }

    /// The pass as bytes: owner identity then signature, and for a hybrid
    /// pass a flag (1 when the editor's key follows), that key, and the
    /// owner's ML-DSA signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(MAX_PASS_LEN);
        push_identity(&mut out, &self.owner);
        out.extend_from_slice(&self.signature);
        if let Some(pq) = &self.pq {
            match &pq.editor_dsa {
                Some(key) => {
                    out.push(1);
                    out.extend_from_slice(&key.to_bytes());
                }
                None => out.push(0),
            }
            out.extend_from_slice(&pq.signature);
        }
        out
    }

    /// Reads a pass written by `to_bytes`, refusing any other length or
    /// flag.
    pub fn from_bytes(b: &[u8]) -> Result<Self, CryptoError> {
        const BAD: CryptoError = CryptoError::Format("an editor pass has the wrong length");
        if b.len() < PASS_LEN {
            return Err(BAD);
        }
        let owner = read_identity(&b[..IDENTITY_LEN]);
        let signature = b[IDENTITY_LEN..PASS_LEN].try_into().expect("64 bytes");
        let rest = &b[PASS_LEN..];
        let pq = match rest.split_first() {
            None => None,
            Some((0, sig)) if sig.len() == DSA_SIG_LEN => Some(PassPq {
                editor_dsa: None,
                signature: sig.to_vec(),
            }),
            Some((1, more)) if more.len() == DSA_KEY_LEN + DSA_SIG_LEN => {
                let (key, sig) = more.split_at(DSA_KEY_LEN);
                Some(PassPq {
                    editor_dsa: Some(DsaKey::from_bytes(key)?),
                    signature: sig.to_vec(),
                })
            }
            Some(_) => return Err(BAD),
        };
        Ok(Self {
            owner,
            signature,
            pq,
        })
    }
}

/// An opened plaintext. The author's signature, and the pass when there is
/// one, are already checked for this note, version and author; whether the
/// author is the note's owner, or the pass is the owner's, is the caller's
/// to decide (only the caller knows who owns the note).
// The edit variant is the common one and lives only while one incoming edit
// is checked, so the space the rare `Legacy` wastes beside it costs nothing;
// boxing the pass would add an allocation to every edit instead.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, PartialEq, Eq)]
pub enum Signed<'a> {
    /// An update from before signed edits: the CRDT bytes, unsigned.
    Legacy(&'a [u8]),
    /// An edit signed by `author`, with the pass that let them write.
    /// `pq` is the author's ML-DSA signature on a hybrid edit, still to be
    /// checked with the key the caller knows for the author; `None` on an
    /// edit from before ML-DSA part c3.
    Edit {
        author: PublicIdentity,
        pass: Option<EditorPass>,
        data: &'a [u8],
        pq: Option<PqProof<'a>>,
    },
}

/// The author's ML-DSA signature on a hybrid edit and the bytes it covers.
/// The Ed25519 signature over the same bytes already held when this was
/// handed out.
#[derive(Debug, PartialEq, Eq)]
pub struct PqProof<'a> {
    message: Vec<u8>,
    signature: &'a [u8],
}

impl PqProof<'_> {
    /// Checks the signature with `key`, the author's ML-DSA-87 key.
    pub fn verify(&self, key: &DsaKey) -> Result<(), CryptoError> {
        key.verify(&self.message, self.signature)
    }
}

/// What an edit's signature covers, under `tag` (one per kind of edit, so a
/// signature of one kind never stands for the other). The author's whole
/// identity is in it, so neither half of the name can be swapped under the
/// same signature, and so is the pass, so it cannot be swapped for another.
fn edit_bytes(
    tag: &str,
    note_id: &str,
    version: u32,
    id: &UpdateId,
    author: &PublicIdentity,
    pass: &[u8],
    data: &[u8],
) -> Vec<u8> {
    aad(
        tag,
        &[
            note_id.as_bytes(),
            &version.to_be_bytes(),
            &id.0,
            &author.x25519,
            &author.ed25519,
            pass,
            data,
        ],
    )
}

/// Tag of a classic edit's signature.
const EDIT_TAG: &str = "sync/signed-edit";
/// Tag of a hybrid edit's two signatures.
const EDIT_PQ_TAG: &str = "sync/signed-edit/2";

/// Signs one CRDT update (or a snapshot) as `author` with Ed25519 alone,
/// as apps before ML-DSA part c3 did: kept to read and test the history
/// they wrote. The app signs with [`sign_edit_hybrid`] now. A hybrid pass
/// does not fit this format and is refused.
#[doc(hidden)]
pub fn sign_edit(
    author: &Identity,
    note_id: &str,
    version: u32,
    id: &UpdateId,
    pass: Option<&EditorPass>,
    data: &[u8],
) -> Vec<u8> {
    let me = author.public();
    let pass = pass.map(EditorPass::to_bytes);
    let pass: &[u8] = pass.as_ref().map_or(&[], |p| p.as_slice());
    assert!(
        pass.len() <= PASS_LEN,
        "a hybrid pass goes on a hybrid edit"
    );
    let sig = author.sign(&edit_bytes(EDIT_TAG, note_id, version, id, &me, pass, data));
    let mut out = Vec::with_capacity(EDIT_HEADER + pass.len() + data.len());
    out.extend_from_slice(&SIGNED_MAGIC);
    out.push(EDIT);
    push_identity(&mut out, &me);
    out.extend_from_slice(&sig);
    out.push(pass.len() as u8);
    out.extend_from_slice(pass);
    out.extend_from_slice(data);
    out
}

/// Signs one CRDT update (or a snapshot) as `author` with both of their
/// keys, ready to be sealed with [`crate::NoteKey::seal_update`] under the
/// same version and id. An editor passes the owner's pass for that
/// version; the owner passes none.
pub fn sign_edit_hybrid(
    author: &Identity,
    note_id: &str,
    version: u32,
    id: &UpdateId,
    pass: Option<&EditorPass>,
    data: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let me = author.public();
    let pass = pass.map(EditorPass::to_bytes).unwrap_or_default();
    let msg = edit_bytes(EDIT_PQ_TAG, note_id, version, id, &me, &pass, data);
    let sig = author.sign(&msg);
    let pq = author.sign_pq(&msg)?;
    let len = u16::try_from(pass.len()).expect("a pass fits in two bytes");
    let mut out = Vec::with_capacity(hybrid_edit_overhead(pass.len()) + data.len());
    out.extend_from_slice(&SIGNED_MAGIC);
    out.push(EDIT_PQ);
    push_identity(&mut out, &me);
    out.extend_from_slice(&sig);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&pass);
    out.extend_from_slice(&pq);
    out.extend_from_slice(data);
    Ok(out)
}

/// How many bytes a hybrid edit adds before its data, with a pass of
/// `pass_len` bytes (0 for the owner's own edits): the same for every
/// edit by one author under one pass, whatever the edit says. Tests use
/// it to read back the sizes the server sees.
pub const fn hybrid_edit_overhead(pass_len: usize) -> usize {
    EDIT_PQ_HEADER + pass_len + DSA_SIG_LEN
}

/// Opens the plaintext of an update sealed under key `version` with id
/// `id`. A signed one whose Ed25519 signature or pass does not hold for
/// this note, version, id and author, or that is cut short, is an error.
/// A hybrid edit's ML-DSA signature, and a hybrid pass's, are left to the
/// caller, who knows which keys they must hold under.
pub fn open_signed<'a>(
    note_id: &str,
    version: u32,
    id: &UpdateId,
    plain: &'a [u8],
) -> Result<Signed<'a>, CryptoError> {
    if !plain.starts_with(&SIGNED_MAGIC) {
        return Ok(Signed::Legacy(plain));
    }
    let kind = plain.get(SIGNED_MAGIC.len()).copied();
    let header = match kind {
        Some(EDIT) => EDIT_HEADER,
        Some(EDIT_PQ) => EDIT_PQ_HEADER,
        _ => return Err(CryptoError::Signature),
    };
    if plain.len() < header {
        return Err(CryptoError::Signature);
    }
    let rest = &plain[SIGNED_MAGIC.len() + 1..];
    let author = read_identity(&rest[..IDENTITY_LEN]);
    let sig = &rest[IDENTITY_LEN..IDENTITY_LEN + SIG_LEN];
    let at = IDENTITY_LEN + SIG_LEN;
    let (pass_len, rest) = if kind == Some(EDIT) {
        (rest[at] as usize, &rest[at + 1..])
    } else {
        let len = u16::from_be_bytes([rest[at], rest[at + 1]]) as usize;
        (len, &rest[at + 2..])
    };
    let pq_len = if kind == Some(EDIT_PQ) {
        DSA_SIG_LEN
    } else {
        0
    };
    let pass_ok = match kind {
        Some(EDIT) => pass_len == 0 || pass_len == PASS_LEN,
        _ => pass_len == 0 || (PASS_LEN..=MAX_PASS_LEN).contains(&pass_len),
    };
    if !pass_ok || rest.len() < pass_len + pq_len {
        return Err(CryptoError::Signature);
    }
    let (pass_raw, rest) = rest.split_at(pass_len);
    let (pq_sig, data) = rest.split_at(pq_len);
    let tag = if kind == Some(EDIT) {
        EDIT_TAG
    } else {
        EDIT_PQ_TAG
    };
    let message = edit_bytes(tag, note_id, version, id, &author, pass_raw, data);
    author.verify(&message, sig)?;
    let pass = if pass_raw.is_empty() {
        None
    } else {
        let pass = EditorPass::from_bytes(pass_raw)?;
        // A hybrid pass belongs on a hybrid edit only (the classic format
        // has no room for it anyway).
        if pass.is_hybrid() && kind == Some(EDIT) {
            return Err(CryptoError::Signature);
        }
        pass.verify(note_id, version, &author)?;
        Some(pass)
    };
    let pq = (kind == Some(EDIT_PQ)).then_some(PqProof {
        message,
        signature: pq_sig,
    });
    Ok(Signed::Edit {
        author,
        pass,
        data,
        pq,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MasterKey;
    use qn_sync_proto::Fixed;

    fn who() -> Identity {
        Identity::from_master(&MasterKey::generate().unwrap())
    }

    #[test]
    fn an_edit_opens_only_as_it_was_signed() {
        let ana = who();
        let id = Fixed([7; 16]);
        let signed = sign_edit(&ana, "n1", 3, &id, None, b"loro-update");
        assert_eq!(
            open_signed("n1", 3, &id, &signed).unwrap(),
            Signed::Edit {
                author: ana.public(),
                pass: None,
                data: b"loro-update",
                pq: None,
            }
        );
        assert!(open_signed("n2", 3, &id, &signed).is_err());
        assert!(open_signed("n1", 4, &id, &signed).is_err());
        assert!(open_signed("n1", 3, &Fixed([8; 16]), &signed).is_err());
        // Someone else's name on it, whole or only the half the signature
        // does not check with.
        let other = who().public();
        let mut stolen = signed.clone();
        stolen[5..37].copy_from_slice(&other.x25519);
        stolen[37..69].copy_from_slice(&other.ed25519);
        assert!(open_signed("n1", 3, &id, &stolen).is_err());
        let mut half = signed.clone();
        half[5..37].copy_from_slice(&other.x25519);
        assert!(open_signed("n1", 3, &id, &half).is_err());
        // Cut anywhere after the magic, or lengthened, it no longer holds.
        for cut in SIGNED_MAGIC.len()..signed.len() {
            assert!(
                open_signed("n1", 3, &id, &signed[..cut]).is_err(),
                "cut at {cut}"
            );
        }
        let mut longer = signed;
        longer.push(0);
        assert!(open_signed("n1", 3, &id, &longer).is_err());
    }

    #[test]
    fn a_pass_holds_only_for_its_note_version_and_editor() {
        let (owner, bia) = (who(), who());
        let pass = EditorPass::issue(&owner, "n1", 2, &bia.public());
        assert!(pass.verify("n1", 2, &bia.public()).is_ok());
        assert!(pass.verify("n1", 3, &bia.public()).is_err());
        assert!(pass.verify("n9", 2, &bia.public()).is_err());
        assert!(pass.verify("n1", 2, &who().public()).is_err());
        assert_eq!(EditorPass::from_bytes(&pass.to_bytes()).unwrap(), pass);
        assert!(EditorPass::from_bytes(&pass.to_bytes()[1..]).is_err());

        let id = Fixed([1; 16]);
        let edit = sign_edit(&bia, "n1", 2, &id, Some(&pass), b"loro-x");
        assert_eq!(
            open_signed("n1", 2, &id, &edit).unwrap(),
            Signed::Edit {
                author: bia.public(),
                pass: Some(pass.clone()),
                data: b"loro-x",
                pq: None,
            }
        );
        // Bia's pass on Carla's edit: Carla's signature holds, the pass
        // does not.
        let carla = who();
        let borrowed = sign_edit(&carla, "n1", 2, &id, Some(&pass), b"loro-x");
        assert!(open_signed("n1", 2, &id, &borrowed).is_err());
        // A pass for the previous key on an edit under the next one.
        let stale = sign_edit(&bia, "n1", 3, &id, Some(&pass), b"loro-x");
        assert!(open_signed("n1", 3, &id, &stale).is_err());
        // The pass taken off a signed edit breaks the signature.
        let mut stripped = edit[..EDIT_HEADER].to_vec();
        stripped[EDIT_HEADER - 1] = 0;
        stripped.extend_from_slice(b"loro-x");
        assert!(open_signed("n1", 2, &id, &stripped).is_err());
        // A pass Mallory cut opens, under Mallory's name, which the caller
        // compares with the note's owner.
        let mallory = who();
        let fake = EditorPass::issue(&mallory, "n1", 2, &carla.public());
        let edit = sign_edit(&carla, "n1", 2, &id, Some(&fake), b"loro-x");
        match open_signed("n1", 2, &id, &edit).unwrap() {
            Signed::Edit { pass: Some(p), .. } => assert_eq!(p.owner, mallory.public()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_legacy_update_and_unknown_kinds() {
        let id = Fixed([1; 16]);
        assert_eq!(
            open_signed("n1", 1, &id, b"loro\x00\x01").unwrap(),
            Signed::Legacy(b"loro\x00\x01")
        );
        let mut odd = SIGNED_MAGIC.to_vec();
        odd.push(9);
        odd.extend_from_slice(&[0; IDENTITY_LEN + SIG_LEN + 1]);
        assert!(open_signed("n1", 1, &id, &odd).is_err());
        assert!(open_signed("n1", 1, &id, &SIGNED_MAGIC).is_err());
        // A pass length that is neither none nor a pass.
        let mut bad = sign_edit(&who(), "n1", 1, &id, None, b"loro-y");
        bad[EDIT_HEADER - 1] = 5;
        assert!(open_signed("n1", 1, &id, &bad).is_err());
    }

    #[test]
    fn a_hybrid_edit_carries_both_signatures_over_the_same_bytes() {
        let ana = who();
        let id = Fixed([3; 16]);
        let edit = sign_edit_hybrid(&ana, "n1", 4, &id, None, b"loro-pq").unwrap();
        let Signed::Edit {
            author,
            pass: None,
            data,
            pq: Some(proof),
        } = open_signed("n1", 4, &id, &edit).unwrap()
        else {
            panic!("a hybrid edit opens with its proof");
        };
        assert_eq!((author, data), (ana.public(), &b"loro-pq"[..]));
        proof.verify(&ana.dsa_key()).unwrap();
        // Someone else's ML-DSA key does not take it.
        assert!(proof.verify(&who().dsa_key()).is_err());
        // Bound to the note, version and id like a classic edit.
        assert!(open_signed("n2", 4, &id, &edit).is_err());
        assert!(open_signed("n1", 5, &id, &edit).is_err());
        assert!(open_signed("n1", 4, &Fixed([4; 16]), &edit).is_err());
        // One flipped bit in the ML-DSA signature: Ed25519 still holds (it
        // does not cover the other signature), the ML-DSA one does not.
        let mut flipped = edit.clone();
        flipped[EDIT_PQ_HEADER + 10] ^= 1;
        match open_signed("n1", 4, &id, &flipped).unwrap() {
            Signed::Edit { pq: Some(p), .. } => assert!(p.verify(&ana.dsa_key()).is_err()),
            other => panic!("{other:?}"),
        }
        // Turned into a classic edit by dropping the second signature: the
        // kind is under a tag of its own, so the Ed25519 signature fails.
        let mut demoted = edit[..EDIT_HEADER].to_vec();
        demoted[SIGNED_MAGIC.len()] = EDIT;
        demoted[EDIT_HEADER - 1] = 0;
        demoted.extend_from_slice(b"loro-pq");
        assert!(open_signed("n1", 4, &id, &demoted).is_err());
        // Cut anywhere after the magic, or lengthened by a byte that moves
        // into the data, it no longer holds.
        for cut in (SIGNED_MAGIC.len()..edit.len()).step_by(97) {
            assert!(
                open_signed("n1", 4, &id, &edit[..cut]).is_err(),
                "cut at {cut}"
            );
        }
        let mut longer = edit;
        longer.push(0);
        assert!(open_signed("n1", 4, &id, &longer).is_err());
    }

    #[test]
    fn a_hybrid_pass_vouches_for_the_editors_key() {
        let (owner, bia) = (who(), who());
        let bia_dsa = bia.dsa_key();
        let pass =
            EditorPass::issue_hybrid(&owner, "n1", 2, &bia.public(), Some(&bia_dsa)).unwrap();
        assert!(pass.is_hybrid());
        assert_eq!(pass.editor_dsa(), Some(&bia_dsa));
        pass.verify_pq("n1", 2, &bia.public(), &owner.dsa_key())
            .unwrap();
        assert!(
            pass.verify_pq("n1", 3, &bia.public(), &owner.dsa_key())
                .is_err()
        );
        assert!(
            pass.verify_pq("n1", 2, &who().public(), &owner.dsa_key())
                .is_err()
        );
        assert!(
            pass.verify_pq("n1", 2, &bia.public(), &who().dsa_key())
                .is_err()
        );
        assert_eq!(pass.to_bytes().len(), MAX_PASS_LEN);
        assert_eq!(EditorPass::from_bytes(&pass.to_bytes()).unwrap(), pass);
        // The editor's key swapped for Mallory's: both of the owner's
        // signatures cover it.
        let mut swapped = pass.to_bytes();
        swapped[PASS_LEN + 1..PASS_LEN + 1 + DSA_KEY_LEN]
            .copy_from_slice(&who().dsa_key().to_bytes());
        let swapped = EditorPass::from_bytes(&swapped).unwrap();
        assert!(swapped.verify("n1", 2, &bia.public()).is_err());
        // Without the editor's key it is shorter and still hybrid.
        let bare = EditorPass::issue_hybrid(&owner, "n1", 2, &bia.public(), None).unwrap();
        assert_eq!(bare.to_bytes().len(), PASS_LEN + 1 + DSA_SIG_LEN);
        assert_eq!(bare.editor_dsa(), None);
        bare.verify_pq("n1", 2, &bia.public(), &owner.dsa_key())
            .unwrap();
        // A classic pass has no ML-DSA signature to hold.
        let classic = EditorPass::issue(&owner, "n1", 2, &bia.public());
        assert!(
            classic
                .verify_pq("n1", 2, &bia.public(), &owner.dsa_key())
                .is_err()
        );
        // Its Ed25519 signature alone does not make a hybrid pass: dressed
        // up with a made-up ML-DSA half, it no longer checks.
        let mut dressed = classic.to_bytes();
        dressed.push(0);
        dressed.extend_from_slice(&[0; DSA_SIG_LEN]);
        let dressed = EditorPass::from_bytes(&dressed).unwrap();
        assert!(dressed.verify("n1", 2, &bia.public()).is_err());
        // Odd flags and lengths are refused.
        let mut odd = bare.to_bytes();
        odd[PASS_LEN] = 2;
        assert!(EditorPass::from_bytes(&odd).is_err());
        assert!(EditorPass::from_bytes(&pass.to_bytes()[..MAX_PASS_LEN - 1]).is_err());

        // On a hybrid edit, opened with the pass checked for Ed25519.
        let id = Fixed([1; 16]);
        let edit = sign_edit_hybrid(&bia, "n1", 2, &id, Some(&pass), b"loro-x").unwrap();
        match open_signed("n1", 2, &id, &edit).unwrap() {
            Signed::Edit {
                author,
                pass: Some(p),
                pq: Some(proof),
                ..
            } => {
                assert_eq!(author, bia.public());
                assert_eq!(p, pass);
                proof.verify(p.editor_dsa().unwrap()).unwrap();
            }
            other => panic!("{other:?}"),
        }
        // Carla borrowing Bia's hybrid pass: the pass is for Bia.
        let carla = who();
        let borrowed = sign_edit_hybrid(&carla, "n1", 2, &id, Some(&pass), b"x").unwrap();
        assert!(open_signed("n1", 2, &id, &borrowed).is_err());
    }
}
