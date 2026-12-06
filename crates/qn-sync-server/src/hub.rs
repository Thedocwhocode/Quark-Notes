//! Live fan-out inside one server process.
//!
//! Each document gets a lock and a broadcast channel. Analogy: a meeting
//! room with one microphone. Whoever holds the lock appends their update
//! and announces it while still holding it, so everybody hears updates in
//! sequence order; a forwarder that registered before reading the backlog
//! can never miss one in between.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use qn_sync_proto::{AccountId, DocId, ItemKind};
use tokio::sync::broadcast;

use crate::repo::{DeviceId, StoredEnvelope};

const DOC_CHANNEL: usize = 512;
const INBOX_CHANNEL: usize = 64;

#[derive(Clone, Debug)]
pub(crate) enum Live {
    Update {
        seq: u64,
        device: DeviceId,
        data: Arc<Vec<u8>>,
        kind: ItemKind,
    },
    Revoked(AccountId),
    /// The owner deleted the document (protocol 5): members hear it as a
    /// removal, the owner's devices as [`qn_sync_proto::ServerMsg::Deleted`],
    /// with the owner's receipt when one came with the deletion. `from` is
    /// the connection that asked: it already answers its own device, so
    /// its follower of the document stops without a second notice.
    Deleted {
        receipt: Option<Arc<Vec<u8>>>,
        from: u64,
    },
    /// The server emptied this provisional document, untouched for a long
    /// time (protocol 13): every item up to `head` is gone. Its followers
    /// hear [`qn_sync_proto::ServerMsg::Reaped`].
    Reaped {
        head: u64,
    },
    /// A member's role changed.
    Access {
        member: AccountId,
        writable: bool,
    },
}

pub(crate) struct DocHub {
    pub lock: tokio::sync::Mutex<()>,
    pub tx: broadcast::Sender<Live>,
    /// The document's newest key version, once read from the log; changed
    /// only while holding `lock`, next to the append that changes it.
    pub key_version: Mutex<Option<u32>>,
}

/// Runs `act` on the channel kept for `account` in `map` (made, with room
/// for `capacity` messages, if there is none yet), with the map locked the
/// whole time.
fn on_channel<T: Clone, R>(
    map: &Mutex<HashMap<AccountId, broadcast::Sender<T>>>,
    account: AccountId,
    capacity: usize,
    act: impl FnOnce(&broadcast::Sender<T>) -> R,
) -> R {
    let mut map = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    act(map
        .entry(account)
        .or_insert_with(|| broadcast::channel(capacity).0))
}

/// Whether a document's live state is still held (a connection between
/// lookup and use) or listened to (a subscription).
fn in_use(h: &Arc<DocHub>) -> bool {
    Arc::strong_count(h) > 1 || h.tx.receiver_count() > 0
}

#[derive(Default)]
pub(crate) struct Hub {
    docs: Mutex<HashMap<DocId, Arc<DocHub>>>,
    inboxes: Mutex<HashMap<AccountId, broadcast::Sender<StoredEnvelope>>>,
    /// Per account: devices just revoked, so their live sessions end.
    accounts: Mutex<HashMap<AccountId, broadcast::Sender<DeviceId>>>,
}

impl Hub {
    /// The live state of one document (its turn lock, its update channel and its key
    /// version), made the first time it is asked for.
    pub fn doc(&self, doc: DocId) -> Arc<DocHub> {
        let mut docs = self
            .docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        docs.entry(doc)
            .or_insert_with(|| {
                Arc::new(DocHub {
                    lock: tokio::sync::Mutex::new(()),
                    tx: broadcast::channel(DOC_CHANNEL).0,
                    key_version: Mutex::new(None),
                })
            })
            .clone()
    }

    /// A receiver for one account's inbox. Taken while the map is locked,
    /// so [`Hub::sweep`] cannot drop the channel between lookup and
    /// subscription (which would leave the receiver on a dead channel).
    pub fn subscribe_inbox(&self, account: AccountId) -> broadcast::Receiver<StoredEnvelope> {
        on_channel(
            &self.inboxes,
            account,
            INBOX_CHANNEL,
            broadcast::Sender::subscribe,
        )
    }

    /// A receiver for one account's device revocations; see
    /// [`Hub::subscribe_inbox`] for why it is taken under the lock.
    pub fn subscribe_account(&self, account: AccountId) -> broadcast::Receiver<DeviceId> {
        on_channel(&self.accounts, account, 16, broadcast::Sender::subscribe)
    }

    /// The channel that hands new envelopes to the account's live connections.
    pub fn inbox(&self, account: AccountId) -> broadcast::Sender<StoredEnvelope> {
        on_channel(
            &self.inboxes,
            account,
            INBOX_CHANNEL,
            broadcast::Sender::clone,
        )
    }

    /// The channel that tells the account's live connections which device was revoked.
    pub fn account(&self, account: AccountId) -> broadcast::Sender<DeviceId> {
        on_channel(&self.accounts, account, 16, broadcast::Sender::clone)
    }

    /// Forgets one document's live state when nobody holds or listens to
    /// it (a document just deleted, which never comes back).
    pub fn forget_if_idle(&self, doc: DocId) {
        let mut docs = self
            .docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if docs.get(&doc).is_some_and(|h| !in_use(h)) {
            docs.remove(&doc);
        }
    }

    /// Forgets channels nobody listens to, so memory follows live use.
    pub fn sweep(&self) {
        let mut docs = self
            .docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        docs.retain(|_, h| in_use(h));
        drop(docs);
        let mut map = self
            .inboxes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.retain(|_, tx| tx.receiver_count() > 0);
        drop(map);
        let mut map = self
            .accounts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.retain(|_, tx| tx.receiver_count() > 0);
    }

    #[cfg(test)]
    pub fn sizes(&self) -> (usize, usize) {
        (
            self.docs.lock().unwrap().len(),
            self.inboxes.lock().unwrap().len(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qn_sync_proto::Fixed;

    #[test]
    fn sweep_drops_idle_channels_only() {
        let hub = Hub::default();
        let busy = hub.doc(Fixed([1; 16]));
        let _rx = busy.tx.subscribe();
        drop(busy);
        hub.doc(Fixed([2; 16]));
        let _inbox = hub.inbox(Fixed([3; 16])).subscribe();
        hub.inbox(Fixed([4; 16]));
        hub.sweep();
        assert_eq!(hub.sizes(), (1, 1));
    }

    #[test]
    fn forgetting_one_doc_spares_it_while_in_use() {
        let hub = Hub::default();
        let held = hub.doc(Fixed([1; 16]));
        let heard = hub.doc(Fixed([2; 16]));
        let _rx = heard.tx.subscribe();
        drop(heard);
        hub.doc(Fixed([3; 16]));
        for d in 1..=4 {
            hub.forget_if_idle(Fixed([d; 16]));
        }
        assert_eq!(hub.sizes(), (2, 0));
        drop(held);
        hub.forget_if_idle(Fixed([1; 16]));
        assert_eq!(hub.sizes(), (1, 0));
    }

    #[test]
    fn receiver_hears_what_is_sent_after_a_sweep() {
        let hub = Hub::default();
        let mut rx = hub.subscribe_account(Fixed([5; 16]));
        hub.sweep();
        hub.account(Fixed([5; 16])).send(Fixed([9; 32])).unwrap();
        assert_eq!(rx.try_recv().unwrap(), Fixed([9; 32]));
    }
}
