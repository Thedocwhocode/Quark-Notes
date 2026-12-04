//! The member list of our notes, the same on every device of the account
//! (finding 15 of the threat model).
//!
//! Each device keeps its own list in the vault's database, which is what
//! a key change seals the new key for. Each decision the owner makes about
//! a person, on any device, also goes into the manifest, signed with the
//! owner's identity: a share that the server granted (with the key version
//! it handed over), a removal (with the first key version they are left
//! out of) and a role change the server applied. Every device reads those
//! decisions back into its own list, so a person shared on the laptop is
//! on the desk's list before the desk changes the key, and a person
//! removed on the desk leaves the laptop's list as soon as the laptop
//! reads the manifest.
//!
//! The decisions only grow, each under a key of its own, so two devices
//! deciding at the same time never erase each other's. What they add up
//! to: a person is in while their newest share handed over a key at least
//! as new as their newest removal. A removal at version `v` leaves out
//! every share made before it (all of them handed over keys older than
//! `v`); a share made after it, on a device that read the key change,
//! hands over `v` or newer and brings them back. Their role is the one of
//! the newest decision that names a role (a share or a role change), by
//! `seq`: each decision carries one more than the highest `seq` the
//! deciding device had read about them, so a share made after a role
//! change carries its own role, and a role change made after a share
//! replaces the share's. Two decisions with the same `seq` were made
//! without either device seeing the other's; the narrower role wins. A
//! role change also carries the key version it was decided under: once a
//! share brings someone back after a removal, only decisions under that
//! removal's key or a newer one count, so a role decided before the
//! removal never outranks the share that came after it.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use qn_crypto::MemberEvent;
use qn_sync_proto::{ClientMsg, Fixed, Role};
use serde::{Deserialize, Serialize};

use super::{PENDING_SHARES, account_of, parse_share_code, role_name, role_of, share_nonce};
use crate::manifest::ManifestMember;
use crate::{Result, Workspace};

/// People left out of a key epoch made on another device of ours while
/// the manifest still counted them in: `members_left_out:{note}` holds
/// `{account hex: the key version they were left out of}`. The epoch's
/// maker may have removed them (its removal still on its way here) or not
/// known them; either way this device does not count them in again until a
/// share hands them that key or a newer one.
const LEFT_OUT: &str = "members_left_out:";
/// Who each key epoch made on another device of ours handed its key to:
/// `epoch_kept:{note}` holds `{version: [recipient X25519 key, base64]}`.
/// Someone whose share this device reads only later, under an older key
/// than such an epoch and missing from it, is left out of that key just as
/// if their share had been here first (see [`left_out_by_epochs`]).
const EPOCH_KEPT: &str = "epoch_kept:";
/// The key versions of each of our notes whose epoch this device made and
/// the server stored (`epoch_made:{note}`, a list).
pub(super) const EPOCH_MADE: &str = "epoch_made:";
/// People one of our own key epochs left out without our deciding it (a
/// share made on another device that this one had not read yet): they get
/// the note's newest key again, see [`Workspace::reshares_owed`].
const RESHARES_OWED: &str = "reshares_owed";
/// Role changes the server has not confirmed yet, sent again on every
/// connection until it does.
pub(super) const PENDING_ROLES: &str = "pending_roles";
/// Removals decided here whose key change is already queued, still to be
/// written into the manifest (a list of `(note, account, version)`): the
/// key change and this list are saved together, and the list empties once
/// the manifest holds them (see [`Workspace::record_removals`]).
pub(super) const REMOVALS_TO_RECORD: &str = "removals_to_record";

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
    /// The highest `seq` of the decisions about them.
    pub seq: u64,
}

impl Decided {
    /// In: a share at least as new as the newest removal.
    pub fn active(&self) -> bool {
        active(self.added, self.removed)
    }
}

/// Whether a member is in: added, and not removed by a later decision
/// (an add and a removal at the same `seq` count as added).
fn active(added: Option<u32>, removed: Option<u32>) -> bool {
    match (added, removed) {
        (Some(a), Some(r)) => a >= r,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// A key to compare decisions that name a role by: the newest `seq` wins,
/// and between two with the same `seq`, the narrower role.
fn role_rank(seq: u64, role: Role) -> (u64, u8) {
    (seq, u8::from(role == Role::Reader))
}

/// An account id as hex, the way the manifest names it.
fn hex(account: &[u8; 16]) -> String {
    Fixed(*account).to_hex()
}

/// A random id that keeps each decision's manifest entry apart.
fn entry_id() -> Result<String> {
    Ok(Fixed::<8>(qn_crypto::random_bytes()?).to_hex())
}

/// One of our notes as [`Workspace::project_members`] reads it: this
/// device's list (account to the key version they are listed from and
/// their role), who is left out here (see [`LEFT_OUT`]) and the newest key
/// version of an epoch this device made.
type NoteState = (
    HashMap<[u8; 16], (u32, Role)>,
    HashMap<[u8; 16], u32>,
    u32,
    Vec<(u32, HashSet<[u8; 32]>)>,
);

/// The newest key version, among epochs made on our other devices
/// (`kept`, see [`EPOCH_KEPT`]), whose recipients leave out the person
/// whose share code is `code`.
pub(super) fn left_out_by_epochs(kept: &[(u32, HashSet<[u8; 32]>)], code: &str) -> Option<u32> {
    let p = parse_share_code(code).ok()?;
    kept.iter()
        .filter(|(_, keys)| !keys.contains(&p.x25519))
        .map(|(v, _)| *v)
        .max()
}

/// A role change on its way to the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct PendingRole {
    pub doc: [u8; 16],
    pub member: [u8; 16],
    pub note_id: String,
    pub role: Role,
    pub nonce: u64,
    /// Set once the server applied it: the manifest entry (`seq`, `id`)
    /// it is recorded under. Fixed before the entry is written, so a
    /// confirmation handled twice rewrites the same entry, never a second
    /// decision with a higher `seq`.
    #[serde(default)]
    pub entry: Option<(u64, String)>,
    /// The key version the change was decided under (see
    /// [`Workspace::role_version`]), fixed when it is queued: a removal
    /// made before the server confirms it changes the key, and the change
    /// still belongs to the era before that removal.
    #[serde(default)]
    pub version: u32,
}

/// Someone one of our own key epochs left out without our deciding it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Reshare {
    note_id: String,
    member: [u8; 16],
}

impl Workspace {
    /// The key versions of `note_id` whose epoch this device made and the
    /// server stored.
    pub(super) fn epochs_made(&self, note_id: &str) -> Result<Vec<u32>> {
        Ok(self
            .store
            .meta(&format!("{EPOCH_MADE}{note_id}"))?
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default())
    }

    /// The newest of [`Workspace::epochs_made`] (0 for none).
    fn epoch_made(&self, note_id: &str) -> Result<u32> {
        Ok(self.epochs_made(note_id)?.into_iter().max().unwrap_or(0))
    }

    /// Notes that the server stored our epoch of `version` for `note_id`.
    pub(super) fn raise_epoch_made(&self, note_id: &str, version: u32) -> Result<()> {
        let mut made = self.epochs_made(note_id)?;
        if !made.contains(&version) {
            made.push(version);
            made.sort_unstable();
            self.store.set_meta(
                &format!("{EPOCH_MADE}{note_id}"),
                &serde_json::to_vec(&made)?,
            )?;
        }
        Ok(())
    }

    /// The next `seq` for a decision about `account` on `note_id`.
    fn next_seq(&self, note_id: &str, account: &[u8; 16]) -> Result<u64> {
        let who = hex(account);
        let read = self
            .manifest
            .members()
            .iter()
            .filter(|m| m.note == note_id && m.account == who)
            .filter_map(|m| self.decide(m))
            .map(|(_, d)| d.seq)
            .max()
            .unwrap_or(0);
        // A role change the server applied whose entry is fixed but not yet
        // written counts too, so nothing is numbered on its `seq`.
        let fixed = self
            .pending_roles()?
            .iter()
            .filter(|p| p.note_id == note_id && p.member == *account)
            .filter_map(|p| p.entry.as_ref().map(|(seq, _)| *seq))
            .max()
            .unwrap_or(0);
        Ok(read.max(fixed).saturating_add(1))
    }

    /// The key version a role change about `account` on `note_id` is
    /// decided under: the newest key of the note this device holds, or a
    /// newer one a share it read handed them. A removal at a newer version
    /// ends what the decision says (see [`Workspace::decide`]).
    fn role_version(&self, note_id: &str, account: &[u8; 16]) -> Result<u32> {
        let who = hex(account);
        let shared = self
            .manifest
            .members()
            .iter()
            .filter(|m| m.note == note_id && m.account == who)
            .filter_map(|m| self.decide(m))
            .filter_map(|(_, d)| d.added)
            .max()
            .unwrap_or(0);
        Ok(self.newest_key_version(note_id)?.max(shared))
    }

    /// Records in the manifest that `code` was given the key of `version`
    /// on `note_id` with `role`.
    #[cfg(test)]
    pub(crate) fn record_member_added(
        &mut self,
        note_id: &str,
        code: &str,
        version: u32,
        role: Role,
    ) -> Result<()> {
        self.record_member_added_seq(note_id, code, version, None, role)
            .map(|_| ())
    }

    /// [`Workspace::record_member_added`] under a given `seq` (`None`: the
    /// next one). A later record of the same share under a newer key keeps
    /// the share's `seq`, so it moves the listed key forward without
    /// outranking a role change made since; a vault's own list from before
    /// the shared one goes in at `seq` 0, below every signed decision.
    /// Returns the `seq` used.
    pub(crate) fn record_member_added_seq(
        &mut self,
        note_id: &str,
        code: &str,
        version: u32,
        seq: Option<u64>,
        role: Role,
    ) -> Result<u64> {
        let account = account_of(&parse_share_code(code)?).0;
        let role = role_name(role);
        let code = code.trim();
        let seq = match seq {
            Some(seq) => seq,
            None => self.next_seq(note_id, &account)?,
        };
        let added = MemberEvent::Added {
            version,
            seq,
            role,
            code,
        };
        let sig = STANDARD.encode(self.identity.sign_member(note_id, &account, &added));
        let who = hex(&account);
        let id = entry_id()?;
        self.write_manifest(|_, m| {
            m.put_member_added(note_id, &who, code, version, seq, &id, role, &sig)
        })?;
        Ok(seq)
    }

    /// The removals still to write into the manifest (see [`REMOVALS_TO_RECORD`]).
    pub(super) fn removals_to_record(&self) -> Result<Vec<(String, [u8; 16], u32)>> {
        match self.store.meta(REMOVALS_TO_RECORD)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Writes into the manifest the removals whose key change is queued
    /// (see [`REMOVALS_TO_RECORD`]). Called right after the key change is
    /// saved, and again before the manifest is applied here and on every
    /// poll, so a write that failed is made later and the list here never
    /// brings back someone it took off.
    pub(crate) fn record_removals(&mut self) -> Result<()> {
        let owed = self.removals_to_record()?;
        if owed.is_empty() {
            return Ok(());
        }
        for (note_id, account, version) in &owed {
            self.record_member_removed(note_id, account, *version)?;
        }
        self.store.delete_meta(REMOVALS_TO_RECORD)?;
        Ok(())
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

    /// Records in the manifest what `account` may do on `note_id` now, as
    /// the server applied it. Tests only: the app records a role through
    /// `role_applied`, under an entry fixed before it is written.
    #[cfg(test)]
    pub(crate) fn record_member_role(
        &mut self,
        note_id: &str,
        account: &[u8; 16],
        role: Role,
    ) -> Result<()> {
        let seq = self.next_seq(note_id, account)?;
        let version = self.role_version(note_id, account)?;
        let id = entry_id()?;
        self.write_member_role(note_id, account, version, seq, &id, role)
    }

    /// Writes one role decision under the entry `version`.`seq`.`id`.
    /// Writing the same entry again changes nothing.
    fn write_member_role(
        &mut self,
        note_id: &str,
        account: &[u8; 16],
        version: u32,
        seq: u64,
        id: &str,
        role: Role,
    ) -> Result<()> {
        let role = role_name(role);
        let sig = STANDARD.encode(self.identity.sign_member(
            note_id,
            account,
            &MemberEvent::Role { version, seq, role },
        ));
        let who = hex(account);
        self.write_manifest(|_, m| m.put_member_role(note_id, &who, version, seq, id, role, &sig))
    }

    /// What one manifest entry decides, counting only what the owner
    /// signed (ours: the manifest is our own). `None` for an entry filed
    /// under no account, or whose share code names another account.
    fn decide(&self, m: &ManifestMember) -> Option<([u8; 16], Decided)> {
        let me = self.identity.public();
        let account = Fixed::<16>::from_hex(&m.account).map(|f| f.0)?;
        // A removal needs no share code: a device can take off someone
        // whose share no device recorded (listed before the shared list,
        // and removed before this device handed its list over). A code
        // that does not parse or names another account spoils only the
        // shares, which hand it over: removals and role changes are
        // signed for the account the entry is filed under and still count.
        let code = m
            .code
            .as_deref()
            .filter(|c| parse_share_code(c).is_ok_and(|p| account_of(&p).0 == account));
        let signed = |event: &MemberEvent<'_>, sig: &str| {
            STANDARD
                .decode(sig)
                .is_ok_and(|sig| me.verify_member(&m.note, &account, event, &sig).is_ok())
        };
        let shares: Vec<(u32, u64, Role)> = code
            .map(|code| {
                m.added
                    .iter()
                    .filter(|(version, seq, role, sig)| {
                        signed(
                            &MemberEvent::Added {
                                version: *version,
                                seq: *seq,
                                role,
                                code,
                            },
                            sig,
                        )
                    })
                    .map(|(version, seq, role, _)| (*version, *seq, role_of(role)))
                    .collect()
            })
            .unwrap_or_default();
        let roles: Vec<(u32, u64, Role)> = m
            .roles
            .iter()
            .filter(|(version, seq, role, sig)| {
                signed(
                    &MemberEvent::Role {
                        version: *version,
                        seq: *seq,
                        role,
                    },
                    sig,
                )
            })
            .map(|(version, seq, role, _)| (*version, *seq, role_of(role)))
            .collect();
        let removed = m
            .removed
            .iter()
            .filter(|(version, sig)| signed(&MemberEvent::Removed { version: *version }, sig))
            .map(|(version, _)| *version)
            .max();
        // An entry with no decision whose signature holds decides nothing.
        if shares.is_empty() && roles.is_empty() && removed.is_none() {
            return None;
        }
        // Membership follows the newest key a share handed over. The role
        // is that of the newest decision that names one, among the shares
        // and role changes: by `seq`, and between two with the same `seq`
        // (made without either device seeing the other), the narrower.
        // Once a share brought them back after a removal, only decisions
        // made under that removal's key or a newer one count: what was
        // decided before the removal ended with it, even when the device
        // that shared them again had not read those decisions (its `seq`
        // may then be lower).
        let added = shares.iter().map(|(v, _, _)| *v).max();
        let era = match removed {
            Some(r) if active(added, removed) => r,
            _ => 0,
        };
        let role = shares
            .iter()
            .filter(|(v, _, _)| *v >= era)
            .map(|(_, seq, role)| (*seq, *role))
            .chain(
                roles
                    .iter()
                    .filter(|(v, _, _)| *v >= era)
                    .map(|(_, seq, role)| (*seq, *role)),
            )
            .max_by_key(|(seq, role)| role_rank(*seq, *role))
            .map_or(Role::Editor, |(_, role)| role);
        let seq = shares
            .iter()
            .map(|(_, seq, _)| *seq)
            .chain(roles.iter().map(|(_, seq, _)| *seq))
            .max()
            .unwrap_or(0);
        Some((
            account,
            Decided {
                code: code.unwrap_or_default().to_owned(),
                role,
                added,
                removed,
                seq,
            },
        ))
    }

    /// What the manifest says about each person on our notes, keyed by
    /// `(note, account)` (see [`Workspace::decide`]).
    pub(crate) fn decided_members(&self) -> HashMap<(String, [u8; 16]), Decided> {
        self.manifest
            .members()
            .iter()
            .filter_map(|m| self.decide(m).map(|(a, d)| ((m.note.clone(), a), d)))
            .collect()
    }

    /// People left out of key epochs made on our other devices, for one of
    /// our notes (see [`LEFT_OUT`]).
    pub(super) fn left_out(&self, note_id: &str) -> Result<HashMap<[u8; 16], u32>> {
        let Some(bytes) = self.store.meta(&format!("{LEFT_OUT}{note_id}"))? else {
            return Ok(HashMap::new());
        };
        let map: HashMap<String, u32> = serde_json::from_slice(&bytes)?;
        Ok(map
            .into_iter()
            .filter_map(|(k, v)| Fixed::<16>::from_hex(&k).map(|f| (f.0, v)))
            .collect())
    }

    /// Who each epoch made on another device of ours handed `note_id`'s
    /// key to (see [`EPOCH_KEPT`]).
    pub(super) fn epochs_kept(&self, note_id: &str) -> Result<Vec<(u32, HashSet<[u8; 32]>)>> {
        let Some(bytes) = self.store.meta(&format!("{EPOCH_KEPT}{note_id}"))? else {
            return Ok(Vec::new());
        };
        let map: HashMap<u32, Vec<String>> = serde_json::from_slice(&bytes)?;
        Ok(map
            .into_iter()
            .map(|(v, keys)| {
                let keys = keys
                    .iter()
                    .filter_map(|k| STANDARD.decode(k).ok()?.try_into().ok())
                    .collect();
                (v, keys)
            })
            .collect())
    }

    /// The `epoch_kept` entry of `note_id` with the recipients of the
    /// epoch for `version` added, to write in the caller's transaction.
    pub(super) fn epochs_kept_with(
        &self,
        note_id: &str,
        version: u32,
        kept: &HashSet<[u8; 32]>,
    ) -> Result<(String, Vec<u8>)> {
        let mut map: HashMap<u32, Vec<String>> = self
            .epochs_kept(note_id)?
            .into_iter()
            .map(|(v, keys)| (v, keys.iter().map(|k| STANDARD.encode(k)).collect()))
            .collect();
        map.insert(version, kept.iter().map(|k| STANDARD.encode(k)).collect());
        Ok((format!("{EPOCH_KEPT}{note_id}"), serde_json::to_vec(&map)?))
    }

    /// The `members_left_out` entry of `note_id` with each `(account,
    /// version)` left out of that key version (never lowering an entry),
    /// to write in the caller's transaction.
    pub(super) fn left_out_with(
        &self,
        note_id: &str,
        people: &[([u8; 16], u32)],
    ) -> Result<(String, Vec<u8>)> {
        let mut map: HashMap<String, u32> = self
            .left_out(note_id)?
            .into_iter()
            .map(|(a, v)| (hex(&a), v))
            .collect();
        for (account, version) in people {
            let v = map.entry(hex(account)).or_insert(*version);
            *v = (*v).max(*version);
        }
        Ok((format!("{LEFT_OUT}{note_id}"), serde_json::to_vec(&map)?))
    }

    /// This device's list of one of our notes: account to (key version
    /// they are listed from, role).
    fn roster(&self, note_id: &str) -> Result<HashMap<[u8; 16], (u32, Role)>> {
        let roles: HashMap<[u8; 16], Role> = self
            .store
            .members_with_roles(note_id)?
            .into_iter()
            .map(|(a, _, r)| (a, role_of(&r)))
            .collect();
        Ok(self
            .store
            .members_since(note_id)?
            .into_iter()
            .map(|(a, _, since)| (a, (since, roles.get(&a).copied().unwrap_or(Role::Editor))))
            .collect())
    }

    /// Makes this device's member lists agree with the decisions in the
    /// manifest. Someone in by the manifest and missing here is added,
    /// counting from the key their newest share handed over; someone listed
    /// here gets the role decided for them, and is listed from that key if
    /// it is newer; someone a removal leaves out, listed here from before
    /// it, is taken off, with any share to them still on its way under an
    /// older key. A share or role change of this device still waiting for
    /// the server keeps the role it gives. Someone added here whom one of
    /// our own key epochs left out (shared on another device before this
    /// one read it) is owed that note's newest key. Returns whether a list
    /// changed.
    pub(crate) fn project_members(&mut self) -> Result<bool> {
        // A removal made here, not yet in the manifest, must not be undone
        // by the share the manifest still counts.
        self.record_removals()?;
        let decided = self.decided_members();
        if decided.is_empty() {
            return Ok(false);
        }
        let mut shares = self.pending_shares()?;
        let pending_roles = self.pending_roles()?;
        let before = shares.len();
        let mut adds = Vec::new();
        let mut roles = Vec::new();
        let mut raises = Vec::new();
        let mut removes = Vec::new();
        let mut owed = Vec::new();
        // Each note's list, read once: `None` for a note not ours or not here.
        let mut notes: HashMap<String, Option<NoteState>> = HashMap::new();
        for ((note_id, account), d) in &decided {
            let note = match notes.entry(note_id.clone()) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    let ours = self.store.note(note_id).is_ok()
                        && self.store.note_owner(note_id)?.is_none();
                    let state = if ours {
                        Some((
                            self.roster(note_id)?,
                            self.left_out(note_id)?,
                            self.epoch_made(note_id)?,
                            self.epochs_kept(note_id)?,
                        ))
                    } else {
                        None
                    };
                    e.insert(state)
                }
            };
            let Some((roster, left_out, made, kept)) = note else {
                continue;
            };
            let removed = d
                .removed
                .max(left_out.get(account).copied())
                .max(left_out_by_epochs(kept, &d.code));
            let local = roster.get(account).copied();
            let waiting = shares
                .iter()
                .any(|p| p.note_id == *note_id && p.member == *account && !p.granted)
                || pending_roles
                    .iter()
                    .any(|p| p.note_id == *note_id && p.member == *account);
            if active(d.added, removed) {
                let added = d.added.expect("an active member has a share");
                match local {
                    None => {
                        adds.push((note_id.clone(), *account, d.code.clone(), d.role, added));
                        if added < *made {
                            owed.push(Reshare {
                                note_id: note_id.clone(),
                                member: *account,
                            });
                        }
                    }
                    Some((since, role)) => {
                        if !waiting && role != d.role {
                            roles.push((note_id.clone(), *account, d.code.clone(), d.role));
                        }
                        if added > since {
                            raises.push((note_id.clone(), *account, added));
                        }
                    }
                }
            } else if let (Some(removed), Some((since, _))) = (removed, local)
                && since < removed
            {
                removes.push((note_id.clone(), *account));
                shares.retain(|p| {
                    !(p.note_id == *note_id && p.member == *account && p.key_version < removed)
                });
            }
        }
        if adds.is_empty() && roles.is_empty() && raises.is_empty() && removes.is_empty() {
            return Ok(false);
        }
        let shares_changed = shares.len() != before;
        let shares = (!shares.is_empty())
            .then(|| serde_json::to_vec(&shares))
            .transpose()?;
        let owed = if owed.is_empty() {
            None
        } else {
            let mut all = self.reshares()?;
            for r in owed {
                if !all.contains(&r) {
                    all.push(r);
                }
            }
            Some(serde_json::to_vec(&all)?)
        };
        self.store.transaction(|st| {
            for (note_id, account, code, role, since) in &adds {
                st.add_member_since(note_id, account, code, role_name(*role), *since)?;
            }
            for (note_id, account, code, role) in &roles {
                st.add_member_with_role(note_id, account, code, role_name(*role))?;
            }
            for (note_id, account, since) in &raises {
                st.raise_member_since(note_id, account, *since)?;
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
            if let Some(bytes) = &owed {
                st.set_meta(RESHARES_OWED, bytes)?;
            }
            Ok(())
        })?;
        Ok(true)
    }

    /// The server stored our key epoch for `note_id`: anyone listed here
    /// from an older key whom it does not carry (shared on another device
    /// and listed here after the epoch was built, before this answer) is
    /// owed its key. Someone listed after this answer is caught by
    /// [`Workspace::project_members`] instead.
    pub(super) fn owe_missed_by_epoch(
        &self,
        note_id: &str,
        epoch: &qn_crypto::KeyEpoch,
    ) -> Result<()> {
        let kept: std::collections::HashSet<[u8; 32]> =
            epoch.envelopes.iter().map(|e| e.recipient_x25519).collect();
        // Someone this epoch removes is left out on purpose; a removal on
        // another note says nothing about this one.
        let doc = self.note_doc(note_id)?.0.0;
        let leaving: Vec<[u8; 16]> = self
            .pending_revokes()?
            .into_iter()
            .filter(|p| p.doc == doc)
            .map(|p| p.member)
            .collect();
        let mut owed = self.reshares()?;
        let before = owed.len();
        for (account, code, since) in self.store.members_since(note_id)? {
            if leaving.contains(&account) {
                continue;
            }
            let missed = parse_share_code(&code).is_ok_and(|p| !kept.contains(&p.x25519));
            let r = Reshare {
                note_id: note_id.to_owned(),
                member: account,
            };
            if since < epoch.version && missed && !owed.contains(&r) {
                owed.push(r);
            }
        }
        if owed.len() != before {
            self.store
                .set_meta(RESHARES_OWED, &serde_json::to_vec(&owed)?)?;
        }
        Ok(())
    }

    /// The re-shares still owed (see [`RESHARES_OWED`]).
    pub(super) fn reshares(&self) -> Result<Vec<Reshare>> {
        match self.store.meta(RESHARES_OWED)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Hands the note's newest key to the people one of our own key epochs
    /// left out without our deciding it (see [`Workspace::project_members`]),
    /// as a share with the role decided for them. One that cannot go yet
    /// (a removal or key change of the note still on its way, the newest
    /// key's epoch not read here) waits for a later poll; one no longer
    /// listed here, or no longer counted in, is dropped.
    pub(super) fn reshares_owed(&mut self, s: &super::SyncSession) -> Result<Vec<ClientMsg>> {
        let owed = self.reshares()?;
        if owed.is_empty() {
            return Ok(vec![]);
        }
        let decided = self.decided_members();
        let roles = self.pending_roles()?;
        let mut left = Vec::new();
        let mut out = Vec::new();
        for r in owed {
            let Some(d) = decided.get(&(r.note_id.clone(), r.member)) else {
                continue;
            };
            let listed = self
                .store
                .members(&r.note_id)?
                .into_iter()
                .any(|(a, _)| a == r.member);
            let removed = d
                .removed
                .max(self.left_out(&r.note_id)?.get(&r.member).copied())
                .max(left_out_by_epochs(&self.epochs_kept(&r.note_id)?, &d.code));
            if !listed || !active(d.added, removed) || d.code.is_empty() {
                continue;
            }
            // A role change to them that the server has not confirmed (or
            // whose confirmation is not finished) is not in the manifest
            // yet: a share now would carry the role it replaces and take
            // the change off the queue. The share waits for it, and then
            // carries the confirmed role.
            if roles
                .iter()
                .any(|p| p.note_id == r.note_id && p.member == r.member)
            {
                left.push(r);
                continue;
            }
            match self.share_note(s, &r.note_id, &d.code, d.role) {
                Ok(msgs) => out.extend(msgs),
                // Not yet: a removal or key change of the note on its way.
                Err(crate::CoreError::Invalid(_)) => left.push(r),
                // The note is gone.
                Err(crate::CoreError::NotFound(_)) => {}
                Err(e) => return Err(e),
            }
        }
        if left.is_empty() {
            self.store.delete_meta(RESHARES_OWED)?;
        } else {
            self.store
                .set_meta(RESHARES_OWED, &serde_json::to_vec(&left)?)?;
        }
        Ok(out)
    }

    /// The role changes the server has not confirmed yet (see [`PENDING_ROLES`]).
    pub(super) fn pending_roles(&self) -> Result<Vec<PendingRole>> {
        match self.store.meta(PENDING_ROLES)? {
            Some(bytes) => Ok(serde_json::from_slice(&bytes)?),
            None => Ok(Vec::new()),
        }
    }

    /// Saves the role changes still to confirm, removing the entry when none are left.
    fn put_pending_roles(&self, pending: &[PendingRole]) -> Result<()> {
        if pending.is_empty() {
            self.store.delete_meta(PENDING_ROLES)
        } else {
            self.store
                .set_meta(PENDING_ROLES, &serde_json::to_vec(pending)?)
        }
        .map_err(Into::into)
    }

    /// Queues a role change for the server, replacing any earlier one to
    /// the same person on the same note, and returns its grant. Tests only:
    /// the app queues it with the list change, see
    /// [`Workspace::queue_role_with`].
    #[cfg(test)]
    pub(super) fn queue_role(
        &mut self,
        doc: [u8; 16],
        note_id: &str,
        member: [u8; 16],
        role: Role,
    ) -> Result<ClientMsg> {
        self.queue_role_with(doc, note_id, member, role, |_| Ok(()))
    }

    /// [`Workspace::queue_role`], with `roster` (the change shown in the
    /// local list) saved in the same transaction as the queued grant: the
    /// list never shows a role that nothing will send to the server.
    pub(super) fn queue_role_with(
        &mut self,
        doc: [u8; 16],
        note_id: &str,
        member: [u8; 16],
        role: Role,
        roster: impl FnOnce(&qn_store::Store) -> qn_store::Result<()>,
    ) -> Result<ClientMsg> {
        let mut pending = self.pending_roles()?;
        // A newer change replaces one still waiting for the server. One the
        // server already applied keeps its own fixed entry and is finished
        // as it is (its older `seq` ranks below this one); the new change
        // gets an entry of its own once the server applies it.
        pending.retain(|p| !(p.doc == doc && p.member == member && p.entry.is_none()));
        let p = PendingRole {
            doc,
            member,
            note_id: note_id.to_owned(),
            role,
            nonce: share_nonce()?,
            entry: None,
            version: self.role_version(note_id, &member)?,
        };
        let msg = role_msg(&p);
        pending.push(p);
        let bytes = serde_json::to_vec(&pending)?;
        self.store.transaction(|st| {
            roster(st)?;
            st.set_meta(PENDING_ROLES, &bytes)
        })?;
        Ok(msg)
    }

    /// Whether a share of ours to `member` on `doc` still waits for the
    /// server's answer to its grant.
    pub(super) fn share_on_its_way(&self, doc: [u8; 16], member: [u8; 16]) -> Result<bool> {
        Ok(self
            .pending_shares()?
            .iter()
            .any(|p| p.doc == doc && p.member == member && !p.granted))
    }

    /// The role changes the server has not confirmed, to send again. One
    /// to someone no longer listed here is dropped. One made after a share
    /// to the same person still on its way is kept, and held back until
    /// the server answers that share's grant (see
    /// [`Workspace::roles_released`]); a share made after it already took
    /// it off the queue. One the server already applied, whose
    /// confirmation was not finished, is finished here (its fixed manifest
    /// entry written again) and not sent.
    pub(super) fn roles_owed(&mut self, s: &mut super::SyncSession) -> Result<Vec<ClientMsg>> {
        let pending = self.pending_roles()?;
        if pending.is_empty() {
            return Ok(vec![]);
        }
        let mut kept = Vec::new();
        for p in pending {
            if let Some((seq, id)) = &p.entry {
                self.write_member_role(&p.note_id, &p.member, p.version, *seq, id, p.role)?;
                continue;
            }
            let listed = self
                .store
                .members(&p.note_id)?
                .into_iter()
                .any(|(a, _)| a == p.member);
            if listed && !self.role_outlived(&p)? {
                kept.push(p);
            }
        }
        self.put_pending_roles(&kept)?;
        let mut out = Vec::new();
        for p in &kept {
            if self.share_on_its_way(p.doc, p.member)? {
                s.roles_held.insert(p.nonce);
            } else {
                out.push(role_msg(p));
            }
        }
        Ok(out)
    }

    /// Whether a role change still waiting for the server was decided
    /// before a removal of the same person made since (one at a newer key
    /// version, recorded in the manifest or still to be recorded there).
    /// What was decided before a removal ended with it (see
    /// [`Workspace::decide`]), so it must never reach the server after the
    /// removal: sent once the person was shared again, an Editor change
    /// from before would give them back a role the new share did not.
    fn role_outlived(&self, p: &PendingRole) -> Result<bool> {
        let recorded = self
            .decided_members()
            .get(&(p.note_id.clone(), p.member))
            .and_then(|d| d.removed);
        let owed = self
            .removals_to_record()?
            .into_iter()
            .filter(|(n, a, _)| *n == p.note_id && *a == p.member)
            .map(|(_, _, v)| v)
            .max();
        Ok(recorded.max(owed).is_some_and(|r| r > p.version))
    }

    /// The role changes this session held back behind a share to the same
    /// person that can go now: the server answered that share's grant (or
    /// it was dropped). A grant held behind a key change of ours goes
    /// after the key change, and the server would apply its role on top of
    /// a role change sent before it; holding the change keeps the server's
    /// order the order the owner decided in.
    pub(super) fn roles_released(&self, s: &mut super::SyncSession) -> Result<Vec<ClientMsg>> {
        if s.roles_held.is_empty() {
            return Ok(vec![]);
        }
        let mut out = Vec::new();
        let mut held = std::collections::HashSet::new();
        for p in self
            .pending_roles()?
            .iter()
            .filter(|p| p.entry.is_none() && s.roles_held.contains(&p.nonce))
        {
            // Decided before a removal that has happened since: it ended
            // with the removal and is never sent (the next connection takes
            // it off the queue).
            if self.role_outlived(p)? {
                continue;
            }
            if self.share_on_its_way(p.doc, p.member)? {
                held.insert(p.nonce);
            } else {
                out.push(role_msg(p));
            }
        }
        s.roles_held = held;
        Ok(out)
    }

    /// The server applied the role change `nonce`: the account's other
    /// devices learn of it through the manifest, and it stops being sent.
    /// Three steps, each safe to repeat: the manifest entry is fixed and
    /// saved with the change, then written, then the change is taken off.
    /// A failure after the first leaves the change marked as applied, and
    /// its next confirmation, or the next connection, rewrites that same
    /// entry. Returns whether `nonce` was one.
    pub(super) fn role_applied(&mut self, nonce: u64) -> Result<bool> {
        let mut pending = self.pending_roles()?;
        let Some(i) = pending.iter().position(|p| p.nonce == nonce) else {
            return Ok(false);
        };
        // An older change to the same person, applied but not finished
        // (cut short before its entry was written), is finished first: the
        // entry fixed below is then numbered after it, never on the same
        // `seq`.
        let (note_id, member) = (pending[i].note_id.clone(), pending[i].member);
        let earlier: Vec<PendingRole> = pending
            .iter()
            .filter(|p| {
                p.nonce != nonce && p.entry.is_some() && p.note_id == note_id && p.member == member
            })
            .cloned()
            .collect();
        if !earlier.is_empty() {
            for p in &earlier {
                let (seq, id) = p.entry.as_ref().expect("filtered");
                self.write_member_role(&p.note_id, &p.member, p.version, *seq, id, p.role)?;
            }
            pending.retain(|p| !earlier.iter().any(|e| e.nonce == p.nonce));
            self.put_pending_roles(&pending)?;
        }
        let i = pending
            .iter()
            .position(|p| p.nonce == nonce)
            .expect("kept above");
        if pending[i].entry.is_none() {
            let seq = self.next_seq(&pending[i].note_id, &pending[i].member)?;
            pending[i].entry = Some((seq, entry_id()?));
            self.put_pending_roles(&pending)?;
        }
        let p = pending[i].clone();
        let (seq, id) = p.entry.as_ref().expect("fixed above");
        self.write_member_role(&p.note_id, &p.member, p.version, *seq, id, p.role)?;
        pending.remove(i);
        self.put_pending_roles(&pending)?;
        Ok(true)
    }

    /// A share to `member` replaces any role change to them still waiting
    /// for the server: the share carries its own, newer role. Returns the
    /// pending list to store, or `None` if nothing changes. A change the
    /// server already applied is kept so its record is finished.
    pub(super) fn roles_after_share(
        &self,
        doc: [u8; 16],
        member: [u8; 16],
    ) -> Result<Option<Vec<PendingRole>>> {
        let mut pending = self.pending_roles()?;
        let before = pending.len();
        pending.retain(|p| !(p.doc == doc && p.member == member && p.entry.is_none()));
        Ok((pending.len() != before).then_some(pending))
    }

    /// Once per vault: the people this device lists on our notes go into
    /// the manifest, so a vault from before the shared list hands its
    /// members to the other devices. Someone whose share or removal the
    /// manifest already holds is left as the manifest has them. For anyone
    /// else the share goes in at `seq` 0, below every signed decision, so a
    /// role change recorded there (newer than this device's list) keeps its
    /// role. A share still waiting for the
    /// server is left for its grant to record; for someone who was a member
    /// before it, what the server last confirmed (their earlier role) goes
    /// in, not what the share asks for.
    pub(crate) fn backfill_members(&mut self) -> Result<()> {
        const DONE: &str = "members_backfilled";
        if self.store.meta(DONE)?.is_some() {
            return Ok(());
        }
        let shares = self.pending_shares()?;
        let decided = self.decided_members();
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
                // A share or removal already signed decides their
                // membership. A role change alone does not: their share
                // goes in, below it.
                if decided
                    .get(&(note_id.clone(), account))
                    .is_some_and(|d| d.added.is_some() || d.removed.is_some())
                {
                    continue;
                }
                let waiting = shares
                    .iter()
                    .find(|p| p.note_id == note_id && p.member == account && !p.granted);
                let role = match waiting {
                    None => role_of(&role),
                    Some(p) => match (p.was_member, p.prev_role) {
                        (true, Some(prev)) => prev,
                        _ => continue,
                    },
                };
                let version = since.get(&account).copied().unwrap_or(0).max(1);
                self.record_member_added_seq(&note_id, &code, version, Some(0), role)?;
            }
        }
        self.store.set_meta(DONE, b"1")?;
        Ok(())
    }
}

/// The message that asks the server to apply one pending role change.
fn role_msg(p: &PendingRole) -> ClientMsg {
    ClientMsg::Grant {
        doc: Fixed(p.doc),
        member: Fixed(p.member),
        role: p.role,
        key_version: None,
        nonce: p.nonce,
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
            seq: 1,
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
                seq: 1,
                role: "editor",
                code: &bia_code,
            },
        ));
        // Ours and valid for Bia, but filed under Carol's account.
        let misfiled = STANDARD.encode(w.identity.sign_member(&note, &carol_acc, &added));
        let (bia_hex, carol_hex) = (hex(&bia_acc), hex(&carol_acc));
        w.write_manifest(|_, m| {
            m.put_member_added(&note, &bia_hex, &bia_code, 1, 1, "f", "editor", &forged)?;
            m.put_member_added(
                &note,
                &bia_hex,
                &bia_code,
                3,
                1,
                "o",
                "editor",
                &other_version,
            )?;
            m.put_member_added(&note, &carol_hex, &bia_code, 1, 1, "m", "editor", &misfiled)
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

    /// A removal whose key change was saved, but not yet written into the
    /// manifest (the write failed), is written before the manifest is
    /// applied here: the share it still counts does not bring the person
    /// back.
    #[test]
    fn a_removal_not_yet_in_the_manifest_is_written_before_it_is_applied() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        // The key change took her off here and listed the removal to record.
        let owed = vec![(note.clone(), account, 2u32)];
        w.store
            .set_meta(REMOVALS_TO_RECORD, &serde_json::to_vec(&owed).unwrap())
            .unwrap();
        assert!(w.decided_members()[&(note.clone(), account)].active());
        w.project_members().unwrap();
        assert!(listed(&w, &note).is_empty(), "she stays off");
        let got = w.decided_members()[&(note.clone(), account)].clone();
        assert_eq!(got.removed, Some(2));
        assert!(w.removals_to_record().unwrap().is_empty());
    }

    /// A share code that does not parse spoils the shares of its entry,
    /// not the removal signed for the same person: she still comes off.
    #[test]
    fn a_spoiled_share_code_does_not_hide_a_removal() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let bia_code = super::super::share_code(&bia);
        let bia_acc = account_of(&bia).0;
        let bia_hex = hex(&bia_acc);
        w.store
            .add_member_since(&note, &bia_acc, &bia_code, "editor", 1)
            .unwrap();
        let share = STANDARD.encode(w.identity.sign_member(
            &note,
            &bia_acc,
            &MemberEvent::Added {
                version: 1,
                seq: 1,
                role: "editor",
                code: "qn1:spoiled",
            },
        ));
        let removal = STANDARD.encode(w.identity.sign_member(
            &note,
            &bia_acc,
            &MemberEvent::Removed { version: 2 },
        ));
        w.write_manifest(|_, m| {
            m.put_member_added(&note, &bia_hex, "qn1:spoiled", 1, 1, "s", "editor", &share)?;
            m.put_member_removed(&note, &bia_hex, 2, &removal)
        })
        .unwrap();
        let got = w.decided_members()[&(note.clone(), bia_acc)].clone();
        assert_eq!((got.added, got.removed), (None, Some(2)));
        assert!(w.project_members().unwrap());
        assert!(listed(&w, &note).is_empty());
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

    /// One device's decision, signed by the owner, as another device of
    /// the account would write it at the same time (same `seq`).
    fn put_role(w: &mut Workspace, note: &str, account: &[u8; 16], seq: u64, role: &str, id: &str) {
        let version = w.role_version(note, account).unwrap();
        put_role_at(w, note, account, version, seq, role, id);
    }

    /// [`put_role`] decided under the key of `version`.
    fn put_role_at(
        w: &mut Workspace,
        note: &str,
        account: &[u8; 16],
        version: u32,
        seq: u64,
        role: &str,
        id: &str,
    ) {
        let sig = STANDARD.encode(w.identity.sign_member(
            note,
            account,
            &MemberEvent::Role { version, seq, role },
        ));
        let who = hex(account);
        w.write_manifest(|_, m| m.put_member_role(note, &who, version, seq, id, role, &sig))
            .unwrap();
    }

    /// Two devices of the owner. The desk had read Bia's share (`seq` 1)
    /// when the laptop changed her role twice (`seq` 2 and 3, ending as
    /// an editor) and then removed her, changing the key to 2. The desk
    /// reads the new key, not yet those decisions, and shares her again as
    /// a reader: its share carries `seq` 2, below the laptop's editor at
    /// 3. Once the laptop's decisions arrive, she is still a reader, as on
    /// the server: what was decided before the removal ended with it.
    #[test]
    fn decisions_from_before_a_removal_do_not_outrank_a_later_share() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.record_member_added_seq(&note, &code, 1, Some(1), Role::Editor)
            .unwrap();
        // The desk's share again, under the key the laptop's removal made.
        w.record_member_added_seq(&note, &code, 2, Some(2), Role::Reader)
            .unwrap();
        // The laptop's decisions, read afterwards.
        put_role_at(&mut w, &note, &account, 1, 2, "reader", "laptop-1");
        put_role_at(&mut w, &note, &account, 1, 3, "editor", "laptop-2");
        w.record_member_removed(&note, &account, 2).unwrap();
        let got = w.decided_members()[&(note.clone(), account)].clone();
        assert!(got.active());
        assert_eq!((got.added, got.role), (Some(2), Role::Reader));
        // A role change made after the share, under the new key, still
        // counts.
        put_role_at(&mut w, &note, &account, 2, 3, "editor", "desk");
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Editor
        );
        // And with no removal, a role change keeps ranking by `seq` alone.
        let (_c, carol) = person();
        let carol_code = super::super::share_code(&carol);
        let carol_acc = account_of(&carol).0;
        w.record_member_added_seq(&note, &carol_code, 2, Some(1), Role::Editor)
            .unwrap();
        put_role_at(&mut w, &note, &carol_acc, 1, 2, "reader", "laptop");
        assert_eq!(
            w.decided_members()[&(note.clone(), carol_acc)].role,
            Role::Reader
        );
    }

    /// Someone taken off after a role change and shared again as a reader
    /// is a reader: the newest decision's role wins, not the older role
    /// change's.
    #[test]
    fn a_later_share_replaces_an_earlier_role_change() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.record_member_added(&note, &code, 1, Role::Reader)
            .unwrap();
        w.record_member_role(&note, &account, Role::Editor).unwrap();
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Editor
        );
        w.record_member_removed(&note, &account, 2).unwrap();
        w.record_member_added(&note, &code, 2, Role::Reader)
            .unwrap();
        let got = &w.decided_members()[&(note.clone(), account)];
        assert!(got.active());
        assert_eq!(got.role, Role::Reader);
        assert!(w.project_members().unwrap());
        assert_eq!(role_here(&w, &note, &account), Some(Role::Reader));
        // A role change after that share replaces its role in turn.
        w.record_member_role(&note, &account, Role::Editor).unwrap();
        assert_eq!(w.decided_members()[&(note, account)].role, Role::Editor);
    }

    /// Two devices deciding at once both keep their decision in the
    /// manifest, and every device reads the same role out of them: the
    /// narrower one.
    #[test]
    fn decisions_made_at_once_are_all_kept() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        // Both devices read seq 1 and decide seq 2, one way each.
        put_role(&mut w, &note, &account, 2, "editor", "laptop");
        put_role(&mut w, &note, &account, 2, "reader", "desk");
        let entry = w
            .manifest
            .members()
            .into_iter()
            .find(|m| m.note == note && m.account == hex(&account))
            .unwrap();
        assert_eq!(entry.roles.len(), 2, "{entry:?}");
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Reader
        );
        // Two shares under the same key, with different roles, are both
        // kept too.
        let (_c, carol) = person();
        let carol_code = super::super::share_code(&carol);
        let carol_acc = account_of(&carol).0;
        w.record_member_added(&note, &carol_code, 1, Role::Editor)
            .unwrap();
        let sig = STANDARD.encode(w.identity.sign_member(
            &note,
            &carol_acc,
            &MemberEvent::Added {
                version: 1,
                seq: 1,
                role: "reader",
                code: &carol_code,
            },
        ));
        let who = hex(&carol_acc);
        w.write_manifest(|_, m| {
            m.put_member_added(&note, &who, &carol_code, 1, 1, "desk", "reader", &sig)
        })
        .unwrap();
        let entry = w
            .manifest
            .members()
            .into_iter()
            .find(|m| m.note == note && m.account == who)
            .unwrap();
        assert_eq!(entry.added.len(), 2, "{entry:?}");
        assert_eq!(w.decided_members()[&(note, carol_acc)].role, Role::Reader);
    }

    /// A share under a newer key to someone already listed moves the key
    /// they are listed from forward, so a later removal between the two
    /// keys does not take them off.
    #[test]
    fn a_newer_share_moves_the_listed_key_forward() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "editor", 1)
            .unwrap();
        w.record_member_added(&note, &code, 3, Role::Editor)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(listed(&w, &note), vec![(account, 3)]);
    }

    /// The role shown in the list here and the grant queued for the
    /// server are saved in one transaction: one never stays without the
    /// other.
    #[test]
    fn a_role_change_shown_here_and_its_grant_are_saved_together() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "editor", 1)
            .unwrap();
        let doc = w.note_doc(&note).unwrap().0.0;
        // The list is changed, then the save fails: neither stays.
        let failed = w.queue_role_with(doc, &note, account, Role::Reader, |st| {
            st.add_member_with_role(&note, &account, &code, "reader")?;
            Err(qn_store::StoreError::Invalid("stop".into()))
        });
        assert!(failed.is_err());
        assert_eq!(role_here(&w, &note, &account), Some(Role::Editor));
        assert!(w.pending_roles().unwrap().is_empty());
        // Saved: both.
        w.queue_role_with(doc, &note, account, Role::Reader, |st| {
            st.add_member_with_role(&note, &account, &code, "reader")
        })
        .unwrap();
        assert_eq!(role_here(&w, &note, &account), Some(Role::Reader));
        assert_eq!(w.pending_roles().unwrap().len(), 1);
    }

    /// A role change waits for the server before the manifest records it,
    /// goes again on every connection until then, and the list here keeps
    /// the role it asks for meanwhile.
    #[test]
    fn a_role_change_is_recorded_only_once_the_server_applies_it() {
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
        let doc = w.note_doc(&note).unwrap().0.0;
        w.store
            .add_member_with_role(&note, &account, &code, "reader")
            .unwrap();
        let ClientMsg::Grant { nonce, .. } =
            w.queue_role(doc, &note, account, Role::Reader).unwrap()
        else {
            panic!("a role change is a grant");
        };
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Editor
        );
        // Still waiting: reading the manifest leaves the role asked for.
        assert!(!w.project_members().unwrap());
        assert_eq!(role_here(&w, &note, &account), Some(Role::Reader));
        // A new connection sends it again.
        assert!(matches!(
            w.roles_owed(&mut super::super::SyncSession::new()).unwrap().as_slice(),
            [ClientMsg::Grant { nonce: n, key_version: None, .. }] if *n == nonce
        ));
        // Applied: recorded, and no longer sent.
        assert!(w.role_applied(nonce).unwrap());
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Reader
        );
        assert!(
            w.roles_owed(&mut super::super::SyncSession::new())
                .unwrap()
                .is_empty()
        );
        assert!(!w.role_applied(nonce).unwrap());
    }

    /// A role change still waiting for the server when the person was
    /// removed is never sent after the removal, even once another device
    /// shared them again and they are listed here: sent then, an Editor
    /// change from before the removal would give the server back a role
    /// the new Reader share did not give.
    #[test]
    fn a_role_change_from_before_a_removal_is_not_sent_after_it() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "reader", 1)
            .unwrap();
        w.record_member_added(&note, &code, 1, Role::Reader)
            .unwrap();
        let doc = w.note_doc(&note).unwrap().0.0;
        let ClientMsg::Grant { nonce, .. } =
            w.queue_role(doc, &note, account, Role::Editor).unwrap()
        else {
            panic!("a role change is a grant");
        };
        // Removed at key 2, then shared again as a Reader under key 2 (on
        // another device, read here through the manifest).
        w.record_member_removed(&note, &account, 2).unwrap();
        w.record_member_added(&note, &code, 2, Role::Reader)
            .unwrap();
        w.store
            .add_member_with_role(&note, &account, &code, "reader")
            .unwrap();
        let mut s = super::super::SyncSession::new();
        s.roles_held.insert(nonce);
        assert!(w.roles_released(&mut s).unwrap().is_empty(), "not released");
        assert!(w.roles_owed(&mut s).unwrap().is_empty(), "not resent");
        assert!(w.pending_roles().unwrap().is_empty(), "taken off the queue");
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Reader
        );
    }

    /// A confirmation that stops after writing the manifest, before taking
    /// the change off, is finished later under the same entry: one
    /// decision, never a second one with a higher `seq`.
    #[test]
    fn a_role_confirmation_cut_short_records_one_decision() {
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
        let doc = w.note_doc(&note).unwrap().0.0;
        let ClientMsg::Grant { nonce, .. } =
            w.queue_role(doc, &note, account, Role::Reader).unwrap()
        else {
            panic!("a role change is a grant");
        };
        // The first two steps of a confirmation, then a stop.
        let mut pending = w.pending_roles().unwrap();
        let seq = w.next_seq(&note, &account).unwrap();
        pending[0].entry = Some((seq, entry_id().unwrap()));
        w.put_pending_roles(&pending).unwrap();
        let (seq, id) = pending[0].entry.clone().unwrap();
        w.write_member_role(&note, &account, pending[0].version, seq, &id, Role::Reader)
            .unwrap();
        // The answer comes again: same entry.
        assert!(w.role_applied(nonce).unwrap());
        let roles = |w: &Workspace| {
            w.manifest
                .members()
                .into_iter()
                .find(|m| m.note == note && m.account == hex(&account))
                .unwrap()
                .roles
                .len()
        };
        assert_eq!(roles(&w), 1);
        // Or a new connection finishes it, without sending it again.
        w.put_pending_roles(&pending).unwrap();
        assert!(
            w.roles_owed(&mut super::super::SyncSession::new())
                .unwrap()
                .is_empty()
        );
        assert!(w.pending_roles().unwrap().is_empty());
        assert_eq!(roles(&w), 1);
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Reader
        );
    }

    /// A newer role change queued while an older one's confirmation was cut
    /// short: the older keeps its fixed entry and is finished with its own
    /// role before the newer is recorded; the newer gets an entry of its
    /// own, numbered after it, and its role holds. No entry is reused with
    /// another role, and no two share a `seq`.
    #[test]
    fn a_newer_role_change_gets_its_own_entry_after_one_cut_short() {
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
        let doc = w.note_doc(&note).unwrap().0.0;
        w.queue_role(doc, &note, account, Role::Reader).unwrap();
        // The server applied it; its entry was fixed, then a stop.
        let mut pending = w.pending_roles().unwrap();
        let seq = w.next_seq(&note, &account).unwrap();
        let old = (seq, entry_id().unwrap());
        pending[0].entry = Some(old);
        w.put_pending_roles(&pending).unwrap();
        // Back to editor.
        let ClientMsg::Grant { nonce, .. } =
            w.queue_role(doc, &note, account, Role::Editor).unwrap()
        else {
            panic!("a role change is a grant");
        };
        let pending = w.pending_roles().unwrap();
        assert_eq!(pending.len(), 2);
        let newer = pending.iter().find(|p| p.nonce == nonce).unwrap();
        assert_eq!(newer.entry, None);
        // Its answer finishes the older one first, then records itself
        // after it.
        assert!(w.role_applied(nonce).unwrap());
        assert!(w.pending_roles().unwrap().is_empty());
        let m = w
            .manifest
            .members()
            .into_iter()
            .find(|m| m.note == note && m.account == hex(&account))
            .unwrap();
        assert_eq!(m.roles.len(), 2);
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Editor
        );
    }

    /// A share granted while a role change the server already applied is
    /// still unfinished here (its entry fixed, not written) is numbered
    /// after that entry, so the share's role holds once both are written.
    #[test]
    fn a_share_is_numbered_after_a_role_change_cut_short() {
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
        let doc = w.note_doc(&note).unwrap().0.0;
        w.queue_role(doc, &note, account, Role::Reader).unwrap();
        let mut pending = w.pending_roles().unwrap();
        let fixed = w.next_seq(&note, &account).unwrap();
        pending[0].entry = Some((fixed, entry_id().unwrap()));
        w.put_pending_roles(&pending).unwrap();
        let seq = w
            .record_member_added_seq(&note, &code, 1, None, Role::Editor)
            .unwrap();
        assert!(seq > fixed, "{seq} after {fixed}");
        assert!(
            w.roles_owed(&mut super::super::SyncSession::new())
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            w.decided_members()[&(note.clone(), account)].role,
            Role::Editor
        );
    }

    /// Someone left out of another device's key epoch stays out here, even
    /// though the manifest still counts them in, until a share hands them
    /// that key or a newer one. The manifest itself records no removal.
    #[test]
    fn someone_left_out_of_an_epoch_stays_out_until_shared_again() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.record_member_added(&note, &code, 1, Role::Editor)
            .unwrap();
        let (k, v) = w.left_out_with(&note, &[(account, 2)]).unwrap();
        w.store.set_meta(&k, &v).unwrap();
        assert!(!w.project_members().unwrap());
        assert!(listed(&w, &note).is_empty());
        assert!(
            w.decided_members()[&(note.clone(), account)]
                .removed
                .is_none()
        );
        // Never lowered.
        let (k, v) = w.left_out_with(&note, &[(account, 1)]).unwrap();
        w.store.set_meta(&k, &v).unwrap();
        assert_eq!(w.left_out(&note).unwrap()[&account], 2);
        w.record_member_added(&note, &code, 2, Role::Editor)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(listed(&w, &note), vec![(account, 2)]);
    }

    /// Someone shared on another device under a key older than one this
    /// device's own epoch made, and read here only after it, is owed this
    /// device's newest key: that epoch could not include them.
    #[test]
    fn a_share_our_own_epoch_missed_is_owed_the_newest_key() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.raise_epoch_made(&note, 3).unwrap();
        w.raise_epoch_made(&note, 3).unwrap();
        assert_eq!(w.epochs_made(&note).unwrap(), vec![3]);
        w.record_member_added(&note, &code, 2, Role::Reader)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(listed(&w, &note), vec![(account, 2)]);
        assert_eq!(
            w.reshares().unwrap(),
            vec![Reshare {
                note_id: note.clone(),
                member: account
            }]
        );
        // One shared under that key, or newer, is not owed anything.
        let (_c, carol) = person();
        w.record_member_added(&note, &super::super::share_code(&carol), 3, Role::Editor)
            .unwrap();
        assert!(w.project_members().unwrap());
        assert_eq!(w.reshares().unwrap().len(), 1);
    }

    /// The first run on an older vault records each member's share below
    /// any signed role change (a role change made on another device is
    /// newer than this device's list), ignores entries whose signatures do
    /// not hold, and for a share still on its way to someone already a
    /// member records what the server last held, not what the share asks
    /// for.
    #[test]
    fn the_first_run_keeps_signed_decisions_and_skips_shares_on_their_way() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.store
            .add_member_since(&note, &account, &code, "editor", 1)
            .unwrap();
        put_role(&mut w, &note, &account, 1, "reader", "desk");
        // Carol: a member as editor, with a share as reader on its way.
        let (_c, carol) = person();
        let carol_code = super::super::share_code(&carol);
        let carol_acc = account_of(&carol).0;
        w.store
            .add_member_since(&note, &carol_acc, &carol_code, "reader", 1)
            .unwrap();
        let doc = w.note_doc(&note).unwrap().0.0;
        let share = super::super::PendingShare {
            doc,
            member: carol_acc,
            note_id: note.clone(),
            role: Role::Reader,
            key_version: 1,
            payload: vec![],
            was_member: true,
            granted: false,
            nonce: 7,
            prev_role: Some(Role::Editor),
            code: carol_code,
            reseal_for: None,
            superseded: vec![],
            recorded: None,
            recorded_seq: None,
        };
        w.put_pending_shares(&[share]).unwrap();
        // Dan: a member whose only manifest entry holds no signature that
        // verifies; it decides nothing, and their share goes in.
        let (_d, dan) = person();
        let dan_code = super::super::share_code(&dan);
        let dan_acc = account_of(&dan).0;
        w.store
            .add_member_since(&note, &dan_acc, &dan_code, "editor", 1)
            .unwrap();
        let dan_hex = hex(&dan_acc);
        w.write_manifest(|_, m| {
            m.put_member_role(&note, &dan_hex, 1, 4, "x", "reader", "bm90IGEgc2ln")
        })
        .unwrap();
        w.backfill_members().unwrap();
        let decided = w.decided_members();
        // Bia's share goes in below the signed role change, which keeps
        // its role.
        let b = &decided[&(note.clone(), account)];
        assert!(b.active(), "{b:?}");
        assert_eq!((b.added, b.role), (Some(1), Role::Reader));
        let c = &decided[&(note.clone(), carol_acc)];
        assert_eq!((c.added, c.role), (Some(1), Role::Editor));
        let dn = &decided[&(note.clone(), dan_acc)];
        assert_eq!((dn.added, dn.role), (Some(1), Role::Editor));
        // Read back into this device's own list, Bia is a reader there
        // too: the signed role change holds over the list it came from.
        w.project_members().unwrap();
        let local = w.store.members_with_roles(&note).unwrap();
        let bia_role = local
            .iter()
            .find(|(a, _, _)| *a == account)
            .map(|(_, _, role)| role.as_str());
        assert_eq!(bia_role, Some("reader"), "{local:?}");
    }

    /// Two shares made at the same time on two devices (the same `seq`)
    /// under different keys: membership follows the newer key, the role
    /// the narrower of the two, whatever key each handed over.
    #[test]
    fn concurrent_shares_take_the_newest_key_and_the_narrower_role() {
        let d = tempfile::tempdir().unwrap();
        let mut w = workspace(&d);
        let note = w.create_note(None, NoteKind::Doc).unwrap().id;
        let (_b, bia) = person();
        let code = super::super::share_code(&bia);
        let account = account_of(&bia).0;
        w.record_member_added_seq(&note, &code, 1, Some(3), Role::Reader)
            .unwrap();
        w.record_member_added_seq(&note, &code, 2, Some(3), Role::Editor)
            .unwrap();
        let got = &w.decided_members()[&(note.clone(), account)];
        assert_eq!((got.added, got.role), (Some(2), Role::Reader));
        // A later decision still wins over both.
        put_role(&mut w, &note, &account, 4, "editor", "desk");
        let got = &w.decided_members()[&(note, account)];
        assert_eq!(got.role, Role::Editor);
    }
}
