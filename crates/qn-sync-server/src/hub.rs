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

#[derive(Default)]
pub(crate) struct Hub {
    docs: Mutex<HashMap<DocId, Arc<DocHub>>>,
    inboxes: Mutex<HashMap<AccountId, broadcast::Sender<StoredEnvelope>>>,
    /// Per account: devices just revoked, so their live sessions end.
    accounts: Mutex<HashMap<AccountId, broadcast::Sender<DeviceId>>>,
}

impl Hub {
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
        let mut map = self
            .inboxes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.entry(account)
            .or_insert_with(|| broadcast::channel(INBOX_CHANNEL).0)
            .subscribe()
    }

    /// A receiver for one account's device revocations; see
    /// [`Hub::subscribe_inbox`] for why it is taken under the lock.
    pub fn subscribe_account(&self, account: AccountId) -> broadcast::Receiver<DeviceId> {
        let mut map = self
            .accounts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.entry(account)
            .or_insert_with(|| broadcast::channel(16).0)
            .subscribe()
    }

    pub fn inbox(&self, account: AccountId) -> broadcast::Sender<StoredEnvelope> {
        let mut map = self
            .inboxes
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.entry(account)
            .or_insert_with(|| broadcast::channel(INBOX_CHANNEL).0)
            .clone()
    }

    pub fn account(&self, account: AccountId) -> broadcast::Sender<DeviceId> {
        let mut map = self
            .accounts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        map.entry(account)
            .or_insert_with(|| broadcast::channel(16).0)
            .clone()
    }

    /// Forgets channels nobody listens to, so memory follows live use.
    pub fn sweep(&self) {
        let mut docs = self
            .docs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        docs.retain(|_, h| Arc::strong_count(h) > 1 || h.tx.receiver_count() > 0);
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
    fn receiver_hears_what_is_sent_after_a_sweep() {
        let hub = Hub::default();
        let mut rx = hub.subscribe_account(Fixed([5; 16]));
        hub.sweep();
        hub.account(Fixed([5; 16])).send(Fixed([9; 32])).unwrap();
        assert_eq!(rx.try_recv().unwrap(), Fixed([9; 32]));
    }
}
