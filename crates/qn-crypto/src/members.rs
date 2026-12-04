//! The owner's word on who has a note. Each share, removal and role change
//! the owner makes is signed with their Ed25519 identity and travels in the
//! account's manifest, so every device of the owner ends up with the same
//! list (finding 15 of the threat model), and a later step can show the
//! same signed list to the members themselves (finding 1).
//!
//! The manifest is already sealed under a key only the owner's devices
//! hold; the signature says, on top of that, which identity made each
//! decision, so an entry that did not come from the owner is dropped.

use crate::{CryptoError, Identity, PublicIdentity, aad};

/// One decision about one person on one note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberEvent<'a> {
    /// They were given the note's key of `version`, with `role`. `code` is
    /// their share code, which names their public identity. `seq` orders
    /// it against the other decisions about them (see `Role`).
    Added {
        version: u32,
        seq: u64,
        role: &'a str,
        code: &'a str,
    },
    /// They were left out of the key of `version` and every later one,
    /// until a share hands them a key of that version or newer.
    Removed { version: u32 },
    /// What they may do now, with no new key. `seq` is one more than the
    /// highest `seq` of the decisions about them the deciding device had
    /// read, so the role of the newest decision wins: a share made after a
    /// role change carries its own role, and a role change made after a
    /// share replaces the share's. `version` is the newest key of the note
    /// the deciding device knew (its own or one a share it read handed
    /// over): a removal at a newer version ends what this decision says.
    Role {
        version: u32,
        seq: u64,
        role: &'a str,
    },
}

/// The bytes the owner signs for one change to a note's member list,
/// with a separate domain for each kind of change.
fn message(note_id: &str, account: &[u8; 16], event: &MemberEvent<'_>) -> Vec<u8> {
    match event {
        MemberEvent::Added {
            version,
            seq,
            role,
            code,
        } => aad(
            "member/added",
            &[
                note_id.as_bytes(),
                account,
                &version.to_be_bytes(),
                &seq.to_be_bytes(),
                role.as_bytes(),
                code.as_bytes(),
            ],
        ),
        MemberEvent::Removed { version } => aad(
            "member/removed",
            &[note_id.as_bytes(), account, &version.to_be_bytes()],
        ),
        MemberEvent::Role { version, seq, role } => aad(
            "member/role",
            &[
                note_id.as_bytes(),
                account,
                &version.to_be_bytes(),
                &seq.to_be_bytes(),
                role.as_bytes(),
            ],
        ),
    }
}

impl Identity {
    /// Signs a decision about `account` on `note_id`.
    pub fn sign_member(
        &self,
        note_id: &str,
        account: &[u8; 16],
        event: &MemberEvent<'_>,
    ) -> [u8; 64] {
        self.sign(&message(note_id, account, event))
    }
}

impl PublicIdentity {
    /// Checks that this identity made the decision.
    pub fn verify_member(
        &self,
        note_id: &str,
        account: &[u8; 16],
        event: &MemberEvent<'_>,
        sig: &[u8],
    ) -> Result<(), CryptoError> {
        self.verify(&message(note_id, account, event), sig)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MasterKey;

    fn identity() -> Identity {
        Identity::from_master(&MasterKey::generate().unwrap())
    }

    #[test]
    fn a_decision_verifies_only_as_it_was_signed() {
        let owner = identity();
        let note = "note-1";
        let bia = [7u8; 16];
        let added = MemberEvent::Added {
            version: 3,
            seq: 5,
            role: "editor",
            code: "qn1:abc",
        };
        let sig = owner.sign_member(note, &bia, &added);
        let public = owner.public();
        public.verify_member(note, &bia, &added, &sig).unwrap();
        // Anything changed, the signature no longer holds.
        let changed = [
            (
                note,
                bia,
                MemberEvent::Added {
                    version: 4,
                    seq: 5,
                    role: "editor",
                    code: "qn1:abc",
                },
            ),
            (
                note,
                bia,
                MemberEvent::Added {
                    version: 3,
                    seq: 5,
                    role: "reader",
                    code: "qn1:abc",
                },
            ),
            (
                note,
                bia,
                MemberEvent::Added {
                    version: 3,
                    seq: 5,
                    role: "editor",
                    code: "qn1:xyz",
                },
            ),
            (
                note,
                bia,
                MemberEvent::Added {
                    version: 3,
                    seq: 6,
                    role: "editor",
                    code: "qn1:abc",
                },
            ),
            ("note-2", bia, added),
            (note, [8u8; 16], added),
            (note, bia, MemberEvent::Removed { version: 3 }),
            (
                note,
                bia,
                MemberEvent::Role {
                    version: 3,
                    seq: 5,
                    role: "editor",
                },
            ),
        ];
        for (n, a, e) in changed {
            assert!(public.verify_member(n, &a, &e, &sig).is_err(), "{e:?}");
        }
        // A role change is bound to the key version it was decided under.
        let role = MemberEvent::Role {
            version: 2,
            seq: 5,
            role: "reader",
        };
        let role_sig = owner.sign_member(note, &bia, &role);
        assert!(public.verify_member(note, &bia, &role, &role_sig).is_ok());
        let later = MemberEvent::Role {
            version: 3,
            seq: 5,
            role: "reader",
        };
        assert!(public.verify_member(note, &bia, &later, &role_sig).is_err());
        // Nor does anyone else's signature pass for the owner's.
        let other = identity().sign_member(note, &bia, &added);
        assert!(public.verify_member(note, &bia, &added, &other).is_err());
        assert!(
            public
                .verify_member(note, &bia, &added, &sig[..63])
                .is_err()
        );
    }
}
