//! The member list of our notes, the same on every device of the account
//! (finding 15 of the threat model).
//!
//! Each device keeps its own list in the vault's database, which is what
//! a key change seals the new key for. Each decision the owner makes about
//! a person, on any device, also goes into the manifest, signed with the
//! owner's identity: a share that the server granted (with the key version
//! it handed over), a removal (with the first key version they are left
//! out of) and a role change. Every device reads those decisions back into
//! its own list, so a person shared on the laptop is on the desk's list
//! before the desk changes the key, and a person removed on the desk leaves
//! the laptop's list as soon as the laptop reads the manifest.
//!
//! The decisions only grow, so two devices deciding at the same time never
//! erase each other's. What they add up to: a person is in while their
//! newest share handed over a key at least as new as their newest removal.
//! A removal at version `v` leaves out every share made before it (all of
//! them handed over keys older than `v`); a share made after it, on a
//! device that read the key change, hands over `v` or newer and brings
//! them back.

use std::collections::HashMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use qn_crypto::MemberEvent;
use qn_sync_proto::{Fixed, Role};

use super::{PENDING_SHARES, account_of, parse_share_code, role_name, role_of};
use crate::{Result, Workspace};

/// What the owner's devices decided about one person on one of our notes,
/// counting only decisions whose signature holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Decided {
    /// Their share code; empty when only a removal names them.
    pub code: String,
    pub role: Role,
    /// The key version their newest share handed over.
    pub added: Option<u32>,
    /// The first key version their newest removal leaves them out of.
    pub removed: Option<u32>,
}

impl Decided {
    /// In: a share at least as new as the newest removal.
    pub fn active(&self) -> bool {
        match (self.added, self.removed) {
            (Some(a), Some(r)) => a >= r,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }
}

fn hex(account: &[u8; 16]) -> String {
    Fixed(*account).to_hex()
}

impl Workspace {
    /// Records in the manifest that `code` was given the key of `version`
    /// on `note_id` with `role`.
    pub(crate) fn record_member_added(
        &mut self,
        note_id: &str,
        code: &str,
        version: u32,
        role: Role,
    ) -> Result<()> {
        let account = account_of(&parse_share_code(code)?).0;
        let role = role_name(role);
        let code = code.trim();
        let added = MemberEvent::Added {
            version,
            role,
            code,
        };
        let sig = STANDARD.encode(self.identity.sign_member(note_id, &account, &added));
        let role_sig = STANDARD.encode(self.identity.sign_member(
            note_id,
            &account,
            &MemberEvent::Role { role },
        ));
        let who = hex(&account);
        self.write_manifest(|_, m| {
            m.put_member_added(note_id, &who, code, version, role, &sig)?;
            m.put_member_role(note_id, &who, role, &role_sig)
        })
    }

    /// Records in the manifest that `account` is left out of the key of
    /// `version` on `note_id`, and of every later one.
    pub(crate) fn record_member_removed(
        &mut self,
        note_id: &str,
        account: &[u8; 16],
        version: u32,
    ) -> Result<()> {
        let sig = STANDARD.encode(self.identity.sign_member(
            note_id,
            account,
            &MemberEvent::Removed { version },
        ));
        let who = hex(account);
        self.write_manifest(|_, m| m.put_member_removed(note_id, &who, version, &sig))
    }

    /// Records in the manifest what `account` may do on `note_id` now.
    pub(crate) fn record_member_role(
        &mut self,
        note_id: &str,
        account: &[u8; 16],
        role: Role,
    ) -> Result<()> {
        let role = role_name(role);
        let sig = STANDARD.encode(self.identity.sign_member(
            note_id,
            account,
            &MemberEvent::Role { role },
        ));
        let who = hex(account);
        self.write_manifest(|_, m| m.put_member_role(note_id, &who, role, &sig))
    }

    /// What the manifest says about each person on our notes, keyed by
    /// `(note, account)`. A decision whose signature is not the owner's
    /// (ours: the manifest is our own) does not count, nor an entry whose
    /// share code names another account than the one it is filed under.
    pub(crate) fn decided_members(&self) -> HashMap<(String, [u8; 16]), Decided> {
        let me = self.identity.public();
        let mut out = HashMap::new();
        for m in self.manifest.members() {
            let Some(account) = Fixed::<16>::from_hex(&m.account).map(|f| f.0) else {
                continue;
            };
            // A removal needs no share code: a device can take off someone
            // whose share no device recorded (listed before the shared
            // list, and removed before this device handed its list over).
            // A code that names another account spoils the whole entry.
            let code = m.code.as_deref();
            if code.is_some_and(|c| !parse_share_code(c).is_ok_and(|p| account_of(&p).0 == account))
            {
                continue;
            }
            let signed = |event: &MemberEvent<'_>, sig: &str| {
                STANDARD
                    .decode(sig)
                    .is_ok_and(|sig| me.verify_member(&m.note, &account, event, &sig).is_ok())
            };
            let added = code.and_then(|code| {
                m.added
                    .iter()
                    .filter(|(version, role, sig)| {
                        signed(
                            &MemberEvent::Added {
                                version: *version,
                                role,
                                code,
                            },
                            sig,
                        )
                    })
                    .max_by_key(|(version, _, _)| *version)
            });
            let removed = m
                .removed
                .iter()
                .filter(|(version, sig)| signed(&MemberEvent::Removed { version: *version }, sig))
                .map(|(version, _)| *version)
                .max();
            let role = m
                .role
                .as_ref()
                .filter(|(role, sig)| signed(&MemberEvent::Role { role }, sig))
                .map(|(role, _)| role.as_str())
                .or(added.map(|(_, role, _)| role.as_str()))
                .map_or(Role::Editor, role_of);
            out.insert(
                (m.note.clone(), account),
                Decided {
                    code: code.unwrap_or_default().to_owned(),
                    role,
                    added: added.map(|(version, _, _)| *version),
                    removed,
                },
            );
        }
        out
    }

    /// Makes this device's member lists agree with the decisions in the
    /// manifest. Someone in by the manifest and missing here is added,
    /// counting from the key their newest share handed over; someone a
    /// removal leaves out, listed here from before it, is taken off, with
    /// any share to them still on its way under an older key. Someone with
    /// a share of this device still waiting for the server keeps the role
    /// that share gives. Returns whether a list changed.
    pub(crate) fn project_members(&mut self) -> Result<bool> {
        let decided = self.decided_members();
        if decided.is_empty() {
            return Ok(false);
        }
        let mut shares = self.pending_shares()?;
        let before = shares.len();
        let mut adds = Vec::new();
        let mut roles = Vec::new();
        let mut removes = Vec::new();
        for ((note_id, account), d) in &decided {
            // Only our own notes that are here.
            if self.store.note(note_id).is_err() || self.store.note_owner(note_id)?.is_some() {
                continue;
            }
            let local = self
                .store
                .members_since(note_id)?
                .into_iter()
                .find(|(a, _, _)| a == account);
            let waiting = shares
                .iter()
                .any(|p| p.note_id == *note_id && p.member == *account && !p.granted);
            if d.active() {
                let added = d.added.expect("an active member has a share");
                match local {
                    None => adds.push((note_id.clone(), *account, d.code.clone(), d.role, added)),
                    Some(_) if !waiting => {
                        let role = self
                            .store
                            .members_with_roles(note_id)?
                            .into_iter()
                            .find(|(a, _, _)| a == account)
                            .map(|(_, _, r)| role_of(&r));
                        if role != Some(d.role) {
                            roles.push((note_id.clone(), *account, d.code.clone(), d.role));
                        }
                    }
                    Some(_) => {}
                }
            } else if let (Some(removed), Some((_, _, since))) = (d.removed, local)
                && since < removed
            {
                removes.push((note_id.clone(), *account));
                shares.retain(|p| {
                    !(p.note_id == *note_id && p.member == *account && p.key_version < removed)
                });
            }
        }
        if adds.is_empty() && roles.is_empty() && removes.is_empty() {
            return Ok(false);
        }
        let shares_changed = shares.len() != before;
        let shares = (!shares.is_empty())
            .then(|| serde_json::to_vec(&shares))
            .transpose()?;
        self.store.transaction(|st| {
            for (note_id, account, code, role, since) in &adds {
                st.add_member_since(note_id, account, code, role_name(*role), *since)?;
            }
            for (note_id, account, code, role) in &roles {
                st.add_member_with_role(note_id, account, code, role_name(*role))?;
            }
            for (note_id, account) in &removes {
                st.remove_member(note_id, account)?;
            }
            if shares_changed {
                match &shares {
                    Some(bytes) => st.set_meta(PENDING_SHARES, bytes)?,
                    None => st.delete_meta(PENDING_SHARES)?,
                }
            }
            Ok(())
        })?;
        Ok(true)
    }

    /// Once per vault: the people this device lists on our notes go into
    /// the manifest, so a vault from before the shared list hands its
    /// members to the other devices. A share still waiting for the server
    /// is left for its grant to record.
    pub(crate) fn backfill_members(&mut self) -> Result<()> {
        const DONE: &str = "members_backfilled";
        if self.store.meta(DONE)?.is_some() {
            return Ok(());
        }
        let shares = self.pending_shares()?;
        for note_id in self.store.all_note_ids()? {
            if self.store.note_owner(&note_id)?.is_some() {
                continue;
            }
            let since: HashMap<[u8; 16], u32> = self
                .store
                .members_since(&note_id)?
                .into_iter()
                .map(|(a, _, v)| (a, v))
                .collect();
            for (account, code, role) in self.store.members_with_roles(&note_id)? {
                if shares.iter().any(|p| {
                    p.note_id == note_id && p.member == account && !p.granted && !p.was_member
                }) {
                    continue;
                }
                let version = since.get(&account).copied().unwrap_or(0).max(1);
                self.record_member_added(&note_id, &code, version, role_of(&role))?;
            }
        }
        self.store.set_meta(DONE, b"1")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KdfParams, NoteKind};
    use qn_crypto::PublicIdentity;

    const PASSWORD: &str = "senha-de-teste-longa";

    fn workspace(d: &tempfile::TempDir) -> Workspace {
        Workspace::create(d.path(), PASSWORD, KdfParams::insecure_fast())
            .unwrap()
            .0
    }

    fn person() -> (tempfile::TempDir, PublicIdentity) {
        let d = tempfile::tempdir().unwrap();
        let id = workspace(&d).identity.public();
        (d, id)
    }

    fn listed(w: &Workspace, note: &str) -> Vec<([u8; 16], u32)> {
        w.store
            .members_since(note)
            .unwrap()
            .into_iter()
            .map(|(a, _, v)| (a, v))
            .collect()
    }

    fn role_here(w: &Workspace, note: &str, account: &[u8; 16]) -> Option<Role> {
        w.store
            .members_with_roles(note)
            .unwrap()
            .into_iter()
            .find(|(a, _, _)| a == account)
            .map(|(_, _, r)| role_of(&r))
    }

    /// A share made on another device of the account reaches this one's
    /// list, counting from the key it handed over.
    #[test]
    fn a_share_decided_elsewhere_joins_the_list_here() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.record_member_added(&note, &code, 2, Role::Reader)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(listed(&w, &note), vec![(account, 2)]);
        assert_eq!(role_here(&w, &note, &account), Some(Role::Reader));
        // Read again, nothing changes.
        assert!(!w.project_members().unwrap());
    }

    /// A removal decided elsewhere takes them off here, and a share after
    /// it, under a key at least as new, brings them back.
    #[test]
    fn a_removal_decided_elsewhere_takes_them_off_until_shared_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "editor", 1)
            .unwrap();
        w.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        assert!(!w.project_members().unwrap(), "already listed");
        w.record_member_removed(&note, &account, 2).unwrap();
        assert!(w.project_members().unwrap());
        assert!(listed(&w, &note).is_empty());
        // An older share read late does not bring them back.
        w.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        assert!(!w.project_members().unwrap());
        assert!(listed(&w, &note).is_empty());
        // A share under the key they were left out of, or newer, does.
        w.record_member_added(&note, &code, 2, Role::Editor)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(listed(&w, &note), vec![(account, 2)]);
    }

    /// A removal no device recorded a share for (they were listed before
    /// the shared list and taken off before any device handed its list
    /// over) still takes them off here.
    #[test]
    fn a_removal_with_no_recorded_share_still_takes_them_off() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "editor", 1)
            .unwrap();
        w.record_member_removed(&note, &account, 2).unwrap();
        let decided = w.decided_members();
        let d = &decided[&(note.clone(), account)];
        assert!(!d.active() && d.removed == Some(2), "{d:?}");
        assert!(w.project_members().unwrap());
        assert!(listed(&w, &note).is_empty());
    }

    /// Someone listed here only from after the removal (shared on this
    /// device under the new key) stays.
    #[test]
    fn a_removal_leaves_alone_someone_listed_from_a_newer_key() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "editor", 3)
            .unwrap();
        w.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        w.record_member_removed(&note, &account, 2).unwrap();
        assert!(!w.project_members().unwrap());
        assert_eq!(listed(&w, &note), vec![(account, 3)]);
    }

    /// A role change decided elsewhere reaches this device.
    #[test]
    fn a_role_decided_elsewhere_reaches_the_list_here() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "editor", 1)
            .unwrap();
        w.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        w.record_member_role(&note, &account, Role::Reader).unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(role_here(&w, &note, &account), Some(Role::Reader));
    }

    /// Only the owner's own signature counts: an entry someone else signed,
    /// a signature that does not match, or a share code that names another
    /// account than the entry is filed under, changes nothing.
    #[test]
    fn a_decision_not_signed_by_the_owner_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let (_c, carol) = person();
        let bia_code = super::super::share_code(&bia);
        let bia_acc = account_of(&bia).0;
        let carol_acc = account_of(&carol).0;
        let mallory_dir = tempfile::tempdir().unwrap();
        let mallory = workspace(&mallory_dir);
        let added = MemberEvent::Added {
            version: 1,
            role: "editor",
            code: &bia_code,
        };
        // Signed by someone else.
        let forged = STANDARD.encode(mallory.identity.sign_member(&note, &bia_acc, &added));
        // Ours, but for another version than the entry says.
        let other_version = STANDARD.encode(w.identity.sign_member(
            &note,
            &bia_acc,
            &MemberEvent::Added {
                version: 2,
                role: "editor",
                code: &bia_code,
            },
        ));
        // Ours and valid for Bia, but filed under Carol's account.
        let misfiled = STANDARD.encode(w.identity.sign_member(&note, &carol_acc, &added));
        let (bia_hex, carol_hex) = (hex(&bia_acc), hex(&carol_acc));
        w.write_manifest(|_, m| {
            m.put_member_added(&note, &bia_hex, &bia_code, 1, "editor", &forged)?;
            m.put_member_added(&note, &bia_hex, &bia_code, 3, "editor", &other_version)?;
            m.put_member_added(&note, &carol_hex, &bia_code, 1, "editor", &misfiled)
        })
        .unwrap();
        let decided = w.decided_members();
        assert!(
            decided
                .get(&(note.clone(), bia_acc))
                .is_none_or(|d| !d.active()),
            "{decided:?}"
        );
        assert!(!decided.contains_key(&(note.clone(), carol_acc)));
        assert!(!w.project_members().unwrap());
        assert!(listed(&w, &note).is_empty());
        // A forged removal does not take anyone off either.
        w.store
            .add_member_since(&note, &bia_acc, &bia_code, "editor", 1)
            .unwrap();
        let forged_removal = STANDARD.encode(mallory.identity.sign_member(
            &note,
            &bia_acc,
            &MemberEvent::Removed { version: 9 },
        ));
        w.write_manifest(|_, m| m.put_member_removed(&note, &bia_hex, 9, &forged_removal))
            .unwrap();
        assert!(!w.project_members().unwrap());
        assert_eq!(listed(&w, &note), vec![(bia_acc, 1)]);
    }

    /// A vault from before the shared list hands its members to the
    /// manifest once.
    #[test]
    fn an_older_vault_puts_its_members_in_the_manifest_once() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "reader", 4)
            .unwrap();
        assert!(w.decided_members().is_empty());
        w.backfill_members().unwrap();
        let d1 = w.decided_members();
        let got = &d1[&(note.clone(), account)];
        assert!(got.active());
        assert_eq!((got.added, got.role), (Some(4), Role::Reader));
        // A second run records nothing new, even for someone added since.
        let (_c, carol) = person();
        let carol_acc = account_of(&carol).0;
        w.store
            .add_member_since(
                &note,
                &carol_acc,
                &super::super::share_code(&carol),
                "editor",
                5,
            )
            .unwrap();
        w.backfill_members().unwrap();
        assert!(!w.decided_members().contains_key(&(note, carol_acc)));
    }
}
