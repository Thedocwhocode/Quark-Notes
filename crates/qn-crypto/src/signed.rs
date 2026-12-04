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
//! An update from before this format (a bare CRDT update, which starts with
//! Loro's own header) opens as [`Signed::Legacy`]; the caller decides
//! whether that note still takes one.

use qn_sync_proto::UpdateId;

use crate::{CryptoError, Identity, PublicIdentity, aad};

/// What every signed plaintext starts with. Loro's exports start with
/// `loro`, so a legacy update never matches it.
pub const SIGNED_MAGIC: [u8; 4] = *b"qns\x01";

const EDIT: u8 = 1;
const IDENTITY_LEN: usize = 64;
const SIG_LEN: usize = 64;
/// The bytes of a pass: the owner's identity and their signature.
pub const PASS_LEN: usize = IDENTITY_LEN + SIG_LEN;
const EDIT_HEADER: usize = SIGNED_MAGIC.len() + 1 + IDENTITY_LEN + SIG_LEN + 1;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorPass {
    /// Who signed it. The caller checks that this is the note's owner.
    pub owner: PublicIdentity,
    signature: [u8; SIG_LEN],
}

/// What the owner signs to let one editor edit one note at one key version.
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

impl EditorPass {
    /// Cut by the owner for `editor`, for `note_id` under key `version`.
    pub fn issue(owner: &Identity, note_id: &str, version: u32, editor: &PublicIdentity) -> Self {
        Self {
            owner: owner.public(),
            signature: owner.sign(&pass_bytes(note_id, version, editor)),
        }
    }

    /// Checks that `self.owner` signed it for exactly this note, version
    /// and editor.
    pub fn verify(
        &self,
        note_id: &str,
        version: u32,
        editor: &PublicIdentity,
    ) -> Result<(), CryptoError> {
        self.owner
            .verify(&pass_bytes(note_id, version, editor), &self.signature)
    }

    /// The pass as fixed-length bytes: owner identity then signature.
    pub fn to_bytes(&self) -> [u8; PASS_LEN] {
        let mut out = [0u8; PASS_LEN];
        out[..32].copy_from_slice(&self.owner.x25519);
        out[32..64].copy_from_slice(&self.owner.ed25519);
        out[64..].copy_from_slice(&self.signature);
        out
    }

    /// Reads a pass written by `to_bytes`, refusing any other length.
    pub fn from_bytes(b: &[u8]) -> Result<Self, CryptoError> {
        if b.len() != PASS_LEN {
            return Err(CryptoError::Format("an editor pass has the wrong length"));
        }
        Ok(Self {
            owner: read_identity(&b[..IDENTITY_LEN]),
            signature: b[IDENTITY_LEN..].try_into().expect("64 bytes"),
        })
    }
}

/// An opened plaintext. The author's signature, and the pass when there is
/// one, are already checked for this note, version and author; whether the
/// author is the note's owner, or the pass is the owner's, is the caller's
/// to decide (only the caller knows who owns the note).
#[derive(Debug, PartialEq, Eq)]
pub enum Signed<'a> {
    /// An update from before signed edits: the CRDT bytes, unsigned.
    Legacy(&'a [u8]),
    /// An edit signed by `author`, with the pass that let them write.
    Edit {
        author: PublicIdentity,
        pass: Option<EditorPass>,
        data: &'a [u8],
    },
}

/// What an edit's signature covers. The author's whole identity is in it,
/// so neither half of the name can be swapped under the same signature,
/// and so is the pass, so it cannot be swapped for another.
fn edit_bytes(
    note_id: &str,
    version: u32,
    id: &UpdateId,
    author: &PublicIdentity,
    pass: &[u8],
    data: &[u8],
) -> Vec<u8> {
    aad(
        "sync/signed-edit",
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

/// Signs one CRDT update (or a snapshot) as `author`, ready to be sealed
/// with [`crate::NoteKey::seal_update`] under the same version and id. An
/// editor passes the owner's pass for that version; the owner passes none.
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
    let sig = author.sign(&edit_bytes(note_id, version, id, &me, pass, data));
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

/// Opens the plaintext of an update sealed under key `version` with id
/// `id`. A signed one whose signature or pass does not hold for this note,
/// version, id and author, or that is cut short, is an error.
pub fn open_signed<'a>(
    note_id: &str,
    version: u32,
    id: &UpdateId,
    plain: &'a [u8],
) -> Result<Signed<'a>, CryptoError> {
    if !plain.starts_with(&SIGNED_MAGIC) {
        return Ok(Signed::Legacy(plain));
    }
    if plain.len() < EDIT_HEADER || plain[SIGNED_MAGIC.len()] != EDIT {
        return Err(CryptoError::Signature);
    }
    let rest = &plain[SIGNED_MAGIC.len() + 1..];
    let author = read_identity(&rest[..IDENTITY_LEN]);
    let sig = &rest[IDENTITY_LEN..IDENTITY_LEN + SIG_LEN];
    let pass_len = rest[IDENTITY_LEN + SIG_LEN] as usize;
    let rest = &rest[IDENTITY_LEN + SIG_LEN + 1..];
    if (pass_len != 0 && pass_len != PASS_LEN) || rest.len() < pass_len {
        return Err(CryptoError::Signature);
    }
    let (pass_raw, data) = rest.split_at(pass_len);
    author.verify(
        &edit_bytes(note_id, version, id, &author, pass_raw, data),
        sig,
    )?;
    let pass = if pass_raw.is_empty() {
        None
    } else {
        let pass = EditorPass::from_bytes(pass_raw)?;
        pass.verify(note_id, version, &author)?;
        Some(pass)
    };
    Ok(Signed::Edit { author, pass, data })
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
                pass: Some(pass),
                data: b"loro-x",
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
}
