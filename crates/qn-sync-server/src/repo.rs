//! Where the server keeps its (encrypted) data.
//!
//! The trait is the contract; [`MemRepo`] keeps everything in memory (tests,
//! a quick local server) and [`crate::PgRepo`] keeps it in Postgres or
//! pgrust. The server process serialises writes per document itself, so a
//! repo never has to resolve races between two appends to the same doc.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::sync::Mutex;

use qn_sync_proto::{AccountId, DocId, Fixed, UpdateId};

#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    #[error("database error: {0}")]
    Db(String),
    #[error("{0}")]
    Conflict(&'static str),
}

pub type RepoResult<T> = Result<T, RepoError>;

pub type DeviceId = Fixed<32>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    NoDoc,
    Denied,
    Owner,
    Member,
}

impl Access {
    pub fn can_write(self) -> bool {
        matches!(self, Self::Owner | Self::Member)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredEnvelope {
    pub id: u64,
    pub from: AccountId,
    pub payload: Vec<u8>,
}

/// Outcome of an append: the update's sequence number, and whether the
/// server already had it (a device resending after a lost Ack).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appended {
    pub seq: u64,
    pub duplicate: bool,
}

pub trait Repo: Send + Sync + 'static {
    /// Records an account (its public identity keys) and one of its devices.
    /// Returns false if the device was revoked.
    fn register_device(
        &self,
        account: AccountId,
        identity: [u8; 64],
        device: DeviceId,
        cert: [u8; 64],
    ) -> impl Future<Output = RepoResult<bool>> + Send;

    fn account_exists(&self, account: AccountId) -> impl Future<Output = RepoResult<bool>> + Send;

    fn put_header(
        &self,
        account: AccountId,
        lookup: Fixed<32>,
        blob: Vec<u8>,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    fn header(&self, lookup: Fixed<32>)
    -> impl Future<Output = RepoResult<Option<Vec<u8>>>> + Send;

    /// Creates the doc for `owner`; no-op if it exists with that owner.
    fn create_doc(
        &self,
        doc: DocId,
        owner: AccountId,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    fn access(
        &self,
        doc: DocId,
        account: AccountId,
    ) -> impl Future<Output = RepoResult<Access>> + Send;

    fn head(&self, doc: DocId) -> impl Future<Output = RepoResult<u64>> + Send;

    fn append(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
    ) -> impl Future<Output = RepoResult<Appended>> + Send;

    /// Updates after `since`, oldest first, skipping those `exclude` wrote.
    fn updates_since(
        &self,
        doc: DocId,
        since: u64,
        exclude: DeviceId,
        limit: u32,
    ) -> impl Future<Output = RepoResult<Vec<(u64, Vec<u8>)>>> + Send;

    fn set_member(
        &self,
        doc: DocId,
        member: AccountId,
        present: bool,
    ) -> impl Future<Output = RepoResult<()>> + Send;

    fn push_envelope(
        &self,
        to: AccountId,
        from: AccountId,
        payload: Vec<u8>,
    ) -> impl Future<Output = RepoResult<u64>> + Send;

    fn envelopes(
        &self,
        to: AccountId,
    ) -> impl Future<Output = RepoResult<Vec<StoredEnvelope>>> + Send;

    fn drop_envelope(&self, to: AccountId, id: u64) -> impl Future<Output = RepoResult<()>> + Send;
}

// ------------------------------------------------------------------ memory

struct Doc {
    owner: AccountId,
    members: HashSet<AccountId>,
    updates: BTreeMap<u64, (DeviceId, UpdateId, Vec<u8>)>,
    seen: HashMap<(DeviceId, UpdateId), u64>,
}

#[derive(Default)]
struct Mem {
    accounts: HashMap<AccountId, [u8; 64]>,
    devices: HashMap<DeviceId, (AccountId, bool)>,
    headers: HashMap<Fixed<32>, (AccountId, Vec<u8>)>,
    docs: HashMap<DocId, Doc>,
    envelopes: BTreeMap<u64, (AccountId, AccountId, Vec<u8>)>,
    next_envelope: u64,
}

/// Everything in memory. Lost on restart; for tests and local trials.
#[derive(Default)]
pub struct MemRepo(Mutex<Mem>);

impl MemRepo {
    pub fn new() -> Self {
        Self::default()
    }

    fn with<T>(&self, f: impl FnOnce(&mut Mem) -> RepoResult<T>) -> RepoResult<T> {
        let mut g = self
            .0
            .lock()
            .map_err(|_| RepoError::Db("poisoned".into()))?;
        f(&mut g)
    }

    /// Revokes a device (tests; an admin API comes later).
    pub fn revoke_device(&self, device: DeviceId) {
        if let Ok(mut g) = self.0.lock()
            && let Some(d) = g.devices.get_mut(&device)
        {
            d.1 = true;
        }
    }
}

impl Repo for MemRepo {
    async fn register_device(
        &self,
        account: AccountId,
        identity: [u8; 64],
        device: DeviceId,
        _cert: [u8; 64],
    ) -> RepoResult<bool> {
        self.with(|m| {
            match m.accounts.get(&account) {
                Some(existing) if existing != &identity => {
                    return Err(RepoError::Conflict("account id clash"));
                }
                Some(_) => {}
                None => {
                    m.accounts.insert(account, identity);
                }
            }
            match m.devices.get(&device) {
                Some((owner, _)) if owner != &account => {
                    Err(RepoError::Conflict("device belongs to another account"))
                }
                Some((_, revoked)) => Ok(!revoked),
                None => {
                    m.devices.insert(device, (account, false));
                    Ok(true)
                }
            }
        })
    }

    async fn account_exists(&self, account: AccountId) -> RepoResult<bool> {
        self.with(|m| Ok(m.accounts.contains_key(&account)))
    }

    async fn put_header(
        &self,
        account: AccountId,
        lookup: Fixed<32>,
        blob: Vec<u8>,
    ) -> RepoResult<()> {
        self.with(|m| {
            if let Some((owner, _)) = m.headers.get(&lookup)
                && owner != &account
            {
                return Err(RepoError::Conflict("lookup taken"));
            }
            // One header per account: drop the old location on rotation.
            m.headers.retain(|_, (owner, _)| owner != &account);
            m.headers.insert(lookup, (account, blob));
            Ok(())
        })
    }

    async fn header(&self, lookup: Fixed<32>) -> RepoResult<Option<Vec<u8>>> {
        self.with(|m| Ok(m.headers.get(&lookup).map(|(_, b)| b.clone())))
    }

    async fn create_doc(&self, doc: DocId, owner: AccountId) -> RepoResult<()> {
        self.with(|m| match m.docs.get(&doc) {
            Some(d) if d.owner != owner => Err(RepoError::Conflict("doc has another owner")),
            Some(_) => Ok(()),
            None => {
                m.docs.insert(
                    doc,
                    Doc {
                        owner,
                        members: HashSet::new(),
                        updates: BTreeMap::new(),
                        seen: HashMap::new(),
                    },
                );
                Ok(())
            }
        })
    }

    async fn access(&self, doc: DocId, account: AccountId) -> RepoResult<Access> {
        self.with(|m| {
            Ok(match m.docs.get(&doc) {
                None => Access::NoDoc,
                Some(d) if d.owner == account => Access::Owner,
                Some(d) if d.members.contains(&account) => Access::Member,
                Some(_) => Access::Denied,
            })
        })
    }

    async fn head(&self, doc: DocId) -> RepoResult<u64> {
        self.with(|m| {
            Ok(m.docs
                .get(&doc)
                .and_then(|d| d.updates.keys().next_back().copied())
                .unwrap_or(0))
        })
    }

    async fn append(
        &self,
        doc: DocId,
        device: DeviceId,
        update: UpdateId,
        data: Vec<u8>,
    ) -> RepoResult<Appended> {
        self.with(|m| {
            let d = m
                .docs
                .get_mut(&doc)
                .ok_or(RepoError::Conflict("no such doc"))?;
            if let Some(seq) = d.seen.get(&(device, update)) {
                return Ok(Appended {
                    seq: *seq,
                    duplicate: true,
                });
            }
            let seq = d.updates.keys().next_back().copied().unwrap_or(0) + 1;
            d.updates.insert(seq, (device, update, data));
            d.seen.insert((device, update), seq);
            Ok(Appended {
                seq,
                duplicate: false,
            })
        })
    }

    async fn updates_since(
        &self,
        doc: DocId,
        since: u64,
        exclude: DeviceId,
        limit: u32,
    ) -> RepoResult<Vec<(u64, Vec<u8>)>> {
        self.with(|m| {
            let Some(d) = m.docs.get(&doc) else {
                return Ok(Vec::new());
            };
            Ok(d.updates
                .range(since + 1..)
                .filter(|(_, (dev, _, _))| dev != &exclude)
                .take(limit as usize)
                .map(|(s, (_, _, data))| (*s, data.clone()))
                .collect())
        })
    }

    async fn set_member(&self, doc: DocId, member: AccountId, present: bool) -> RepoResult<()> {
        self.with(|m| {
            let d = m
                .docs
                .get_mut(&doc)
                .ok_or(RepoError::Conflict("no such doc"))?;
            if present {
                d.members.insert(member);
            } else {
                d.members.remove(&member);
            }
            Ok(())
        })
    }

    async fn push_envelope(
        &self,
        to: AccountId,
        from: AccountId,
        payload: Vec<u8>,
    ) -> RepoResult<u64> {
        self.with(|m| {
            m.next_envelope += 1;
            let id = m.next_envelope;
            m.envelopes.insert(id, (to, from, payload));
            Ok(id)
        })
    }

    async fn envelopes(&self, to: AccountId) -> RepoResult<Vec<StoredEnvelope>> {
        self.with(|m| {
            Ok(m.envelopes
                .iter()
                .filter(|(_, (t, _, _))| t == &to)
                .map(|(id, (_, from, payload))| StoredEnvelope {
                    id: *id,
                    from: *from,
                    payload: payload.clone(),
                })
                .collect())
        })
    }

    async fn drop_envelope(&self, to: AccountId, id: u64) -> RepoResult<()> {
        self.with(|m| {
            if m.envelopes.get(&id).is_some_and(|(t, _, _)| t == &to) {
                m.envelopes.remove(&id);
            }
            Ok(())
        })
    }
}
