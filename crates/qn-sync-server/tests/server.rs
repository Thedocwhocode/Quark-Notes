//! End-to-end tests of the sync server over a real WebSocket.
//!
//! Every scenario runs against the in-memory repository. Set
//! `QN_TEST_DATABASE_URL` (Postgres or pgrust) to run them all against a
//! database as well; `QN_REQUIRE_DB=1` makes a missing URL a failure (CI).

use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use qn_crypto::{DeviceKey, Identity, MasterKey, Vault, VaultHeader};
use qn_sync_proto::{
    AccountId, Auth, ClientMsg, DSA_KEY_PINNED, DocId, ErrorCode, Fixed, Item, ItemKind,
    MANIFEST_SALT, MAX_DELETE_RECEIPT, PQ_SIGNATURE_REQUIRED, QuotaLimit, Role, ServerMsg, Sub,
    UpdateId, decode, doc_id, doc_salt, encode,
};
use qn_sync_server::{MemRepo, PgRepo, Repo};
use serde_bytes::ByteBuf;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const NAME: &str = "test-server";

/// Serves `repo` with the default options on a free local port.
async fn serve<R: Repo>(repo: R) -> SocketAddr {
    serve_repo_with(repo, qn_sync_server::Options::default()).await
}

struct User {
    id: Identity,
}

impl User {
    fn new() -> Self {
        Self {
            id: Identity::from_master(&MasterKey::generate().unwrap()),
        }
    }

    fn account(&self) -> AccountId {
        self.id.account_id()
    }

    /// A new device of this account, with both certificates: Ed25519 and
    /// ML-DSA-87 (protocol 9), as today's app logs in.
    fn device(&self) -> Device {
        let key = DeviceKey::generate().unwrap();
        let cert = self.id.certify_device(&key.public());
        let cert_pq = self.id.certify_device_pq(&key.public()).unwrap();
        Device { key, cert, cert_pq }
    }

    /// This account's key card, as the app publishes it (JSON).
    /// The person of the card recorded from v0.9.50 (before ML-DSA), and
    /// that card's bytes as that version wrote them. The vault header and
    /// password in the fixture give back the same identity today, so this
    /// person logs in like any other; the card was not made by today's
    /// writer, so a writer and reader changed together cannot hide a break.
    fn with_card_from_v0_9_50() -> (Self, Vec<u8>) {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/kem-card-v0.9.50.json")).unwrap();
        let header: VaultHeader = serde_json::from_value(fixture["header"].clone()).unwrap();
        let mk = Vault::unlock(&header, fixture["password"].as_str().unwrap(), 0).unwrap();
        let card = fixture["card"].as_str().unwrap().as_bytes().to_vec();
        (
            Self {
                id: Identity::from_master(&mk),
            },
            card,
        )
    }

    fn card(&self) -> Vec<u8> {
        serde_json::to_vec(&self.id.kem_card().unwrap()).unwrap()
    }

    /// The revocation of `device`, signed by this identity with both keys.
    fn revoke(&self, device: [u8; 32]) -> ClientMsg {
        ClientMsg::RevokeDevice {
            device: Fixed(device),
            signature: Fixed(self.id.sign_device_revoke(&device)),
            pq_signature: ByteBuf::from(self.id.sign_device_revoke_pq(&device).unwrap()),
        }
    }

    /// The close of this account, signed by this identity with both keys.
    fn close(&self) -> ClientMsg {
        ClientMsg::CloseAccount {
            signature: Fixed(self.id.sign_account_close()),
            pq_signature: ByteBuf::from(self.id.sign_account_close_pq().unwrap()),
        }
    }

    /// The deletion of this account (protocol 23), signed with both keys.
    fn delete(&self) -> ClientMsg {
        ClientMsg::DeleteAccount {
            signature: Fixed(self.id.sign_account_delete()),
            pq_signature: ByteBuf::from(self.id.sign_account_delete_pq().unwrap()),
        }
    }

    fn doc(&self, note: &str) -> (DocId, Sub) {
        let salt = doc_salt(note);
        let doc = doc_id(&self.account(), &salt);
        (
            doc,
            Sub {
                doc,
                salt: Some(salt),
                since: 0,
                intent: qn_sync_proto::SubIntent::Plain,
            },
        )
    }
}

struct Device {
    key: DeviceKey,
    cert: [u8; 64],
    /// The ML-DSA-87 certificate; empty for a device of an app before
    /// protocol 9.
    cert_pq: Vec<u8>,
}

/// What [`Client::next_or_end`] saw first.
enum Next {
    Msg(ServerMsg),
    Ended,
    Silent,
}

struct Client {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl Client {
    async fn connect(addr: SocketAddr) -> (Self, [u8; 32]) {
        let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/v1/sync"))
            .await
            .unwrap();
        let mut c = Self { ws };
        match c.recv().await {
            ServerMsg::Challenge {
                protocol,
                server_name,
                nonce,
            } => {
                assert_eq!(protocol, qn_sync_proto::PROTOCOL_VERSION);
                assert_eq!(server_name, NAME);
                (c, nonce.0)
            }
            other => panic!("expected a challenge, got {other:?}"),
        }
    }

    async fn login(addr: SocketAddr, user: &User, dev: &Device) -> Self {
        let (mut c, nonce) = Self::connect(addr).await;
        c.send_auth(user, dev, &nonce, None).await;
        match c.recv().await {
            ServerMsg::Welcome { account, .. } => assert_eq!(account, user.account()),
            other => panic!("expected welcome, got {other:?}"),
        }
        c
    }

    async fn send_auth(
        &mut self,
        user: &User,
        dev: &Device,
        nonce: &[u8; 32],
        forge: Option<[u8; 64]>,
    ) {
        let public = user.id.public();
        let client_nonce = [7u8; 32];
        let signature = forge.unwrap_or_else(|| {
            dev.key
                .sign_auth(NAME, nonce, &client_nonce, &user.account())
        });
        self.send(ClientMsg::Auth(Auth {
            identity_x25519: Fixed(public.x25519),
            identity_ed25519: Fixed(public.ed25519),
            device: Fixed(dev.key.public()),
            cert: Fixed(dev.cert),
            client_nonce: Fixed(client_nonce),
            signature: Fixed(signature),
            cert_pq: ByteBuf::from(dev.cert_pq.clone()),
        }))
        .await;
    }

    async fn send(&mut self, m: ClientMsg) {
        self.ws
            .send(Message::Binary(encode(&m).unwrap().into()))
            .await
            .unwrap();
    }

    async fn try_recv(&mut self, wait: Duration) -> Option<ServerMsg> {
        loop {
            let frame = tokio::time::timeout(wait, self.ws.next()).await.ok()??;
            match frame.ok()? {
                Message::Binary(b) => return Some(decode(&b).unwrap()),
                Message::Close(_) => return None,
                _ => {} // Not it yet: wait for the next one.
            }
        }
    }

    async fn recv(&mut self) -> ServerMsg {
        self.try_recv(Duration::from_secs(5))
            .await
            .expect("expected a message from the server")
    }

    async fn quiet(&mut self) {
        if let Some(m) = self.try_recv(Duration::from_millis(200)).await {
            panic!("expected silence, got {m:?}");
        }
    }

    /// Whether the server ended the connection within five seconds: a
    /// close frame, or the stream ending. A connection left open and idle
    /// for that long is not closed, so a refusal the server forgot to
    /// follow with the end of the session fails here.
    async fn closed(&mut self) -> bool {
        matches!(self.next_or_end().await, Next::Ended)
    }

    /// The next message, the end of the connection, or five seconds of
    /// silence, told apart (unlike [`Client::try_recv`]).
    async fn next_or_end(&mut self) -> Next {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            match tokio::time::timeout_at(deadline, self.ws.next()).await {
                Err(_) => return Next::Silent,
                Ok(None | Some(Err(_) | Ok(Message::Close(_)))) => return Next::Ended,
                Ok(Some(Ok(Message::Binary(b)))) => return Next::Msg(decode(&b).unwrap()),
                Ok(Some(Ok(_))) => {} // Not it yet: wait for the next one.
            }
        }
    }

    /// Like [`Client::closed`], but first skips more "account closed"
    /// errors: a session whose account another session closes can be told
    /// twice, once by its own request and once when the server ends the
    /// account's other sessions, and both may land before the close.
    async fn closed_after_account_closed(&mut self) -> bool {
        loop {
            match self.next_or_end().await {
                Next::Ended => return true,
                Next::Msg(ServerMsg::Error {
                    code: ErrorCode::AccountClosed,
                    ..
                }) => {}
                Next::Msg(_) | Next::Silent => return false,
            }
        }
    }

    async fn push(&mut self, doc: DocId, n: u8, data: &[u8]) -> ServerMsg {
        self.send(ClientMsg::Push {
            doc,
            update: Fixed([n; 16]),
            data: ByteBuf::from(data.to_vec()),
            kind: ItemKind::Data,
        })
        .await;
        self.recv().await
    }

    /// Shares `doc` with `member` as `role`, handing over key `key_version`
    /// and tagging the request with `nonce`. The answer is left to read.
    async fn grant(
        &mut self,
        doc: DocId,
        member: AccountId,
        role: Role,
        key_version: Option<u32>,
        nonce: u64,
    ) {
        self.send(ClientMsg::Grant {
            doc,
            member,
            role,
            key_version,
            nonce,
        })
        .await;
    }

    /// Takes `member` off `doc`, as of the key epoch stored at `before`
    /// when there is one. The answer is left to read.
    async fn revoke(&mut self, doc: DocId, member: AccountId, before: Option<u64>) {
        self.send(ClientMsg::Revoke {
            doc,
            member,
            before,
        })
        .await;
    }

    /// Subscribes and returns the catch-up items and the head.
    async fn subscribe(&mut self, sub: Sub) -> (Vec<(u64, Vec<u8>)>, u64) {
        let (items, head, _) = self
            .subscribe_with(sub, |i| (i.seq, i.data.into_vec()))
            .await;
        (items, head)
    }

    /// Subscribes and returns the catch-up items with their kinds, the head
    /// and whether the document is writable.
    async fn subscribe_full(&mut self, sub: Sub) -> (Vec<(u64, ItemKind)>, u64, bool) {
        self.subscribe_with(sub, |i| (i.seq, i.kind)).await
    }

    /// Subscribes and returns the catch-up items, each as `each` reads it,
    /// the head and whether the document is writable.
    async fn subscribe_with<T>(
        &mut self,
        sub: Sub,
        each: impl Fn(Item) -> T,
    ) -> (Vec<T>, u64, bool) {
        let doc = sub.doc;
        self.send(ClientMsg::Subscribe { docs: vec![sub] }).await;
        let mut items = Vec::new();
        loop {
            match self.recv().await {
                ServerMsg::Updates {
                    doc: d,
                    items: page,
                    live: false,
                } if d == doc => items.extend(page.into_iter().map(&each)),
                ServerMsg::Subscribed {
                    doc: d,
                    head,
                    writable,
                } if d == doc => return (items, head, writable),
                other => panic!("unexpected during subscribe: {other:?}"),
            }
        }
    }

    async fn push_kind(&mut self, doc: DocId, n: u8, kind: ItemKind) -> ServerMsg {
        self.send(ClientMsg::Push {
            doc,
            update: Fixed([n; 16]),
            data: ByteBuf::from(vec![n]),
            kind,
        })
        .await;
        self.recv().await
    }

    /// Pushes a key epoch announcing `version`, shaped like the signed JSON
    /// devices send (the server reads only the version).
    async fn push_epoch(&mut self, doc: DocId, n: u8, version: u32) -> ServerMsg {
        let epoch = format!(r#"{{"note_id":"n","version":{version},"envelopes":[]}}"#);
        self.send(ClientMsg::Push {
            doc,
            update: Fixed([n; 16]),
            data: ByteBuf::from(epoch.into_bytes()),
            kind: ItemKind::KeyEpoch,
        })
        .await;
        self.recv().await
    }

    async fn expect_error(&mut self, code: ErrorCode) {
        match self.recv().await {
            ServerMsg::Error { code: c, .. } => assert_eq!(c, code),
            other => panic!("expected {code:?}, got {other:?}"),
        }
    }

    /// An error with these exact words, which an app may act on.
    async fn expect_refusal(&mut self, code: ErrorCode, words: &str) {
        match self.recv().await {
            ServerMsg::Error {
                code: c, message, ..
            } => assert_eq!((c, message.as_str()), (code, words)),
            other => panic!("expected {code:?} {words:?}, got {other:?}"),
        }
    }
}

fn ack_seq(m: ServerMsg) -> (u64, bool) {
    match m {
        ServerMsg::Ack { seq, duplicate, .. } => (seq, duplicate),
        other => panic!("expected ack, got {other:?}"),
    }
}

// ---------------------------------------------------------------- scenarios

async fn login_and_bad_signature(addr: SocketAddr) {
    let alice = User::new();
    let dev = alice.device();
    let _ok = Client::login(addr, &alice, &dev).await;

    let (mut c, nonce) = Client::connect(addr).await;
    c.send_auth(&alice, &dev, &nonce, Some([1; 64])).await;
    c.expect_error(ErrorCode::AuthFailed).await;
    assert!(c.closed().await);

    // A certificate from someone else's identity is refused too.
    let mallory = User::new();
    let stolen = Device {
        key: DeviceKey::generate().unwrap(),
        cert: mallory.id.certify_device(&[0; 32]),
        cert_pq: Vec::new(),
    };
    let (mut c, nonce) = Client::connect(addr).await;
    c.send_auth(&alice, &stolen, &nonce, None).await;
    c.expect_error(ErrorCode::AuthFailed).await;

    // Nothing but ping and header lookups before login.
    let (mut c, _) = Client::connect(addr).await;
    c.send(ClientMsg::Ping).await;
    assert_eq!(c.recv().await, ServerMsg::Pong);
    c.send(ClientMsg::Subscribe { docs: vec![] }).await;
    c.expect_error(ErrorCode::Unauthenticated).await;
}

async fn push_ack_dedupe_and_catch_up(addr: SocketAddr) {
    let alice = User::new();
    let laptop = alice.device();
    let phone = alice.device();
    let (doc, sub) = alice.doc("note-1");

    let mut a = Client::login(addr, &alice, &laptop).await;
    assert_eq!(a.subscribe(sub.clone()).await, (vec![], 0));
    assert_eq!(ack_seq(a.push(doc, 1, b"one").await), (1, false));
    assert_eq!(ack_seq(a.push(doc, 2, b"two").await), (2, false));
    // A retry of the same update gets the same seq and is not stored twice.
    assert_eq!(ack_seq(a.push(doc, 1, b"one").await), (1, true));

    // The laptop does not get its own updates back on catch-up.
    let mut a2 = Client::login(addr, &alice, &laptop).await;
    assert_eq!(a2.subscribe(sub.clone()).await, (vec![], 2));

    // The phone catches up on both, in order.
    let mut p = Client::login(addr, &alice, &phone).await;
    let (items, head) = p.subscribe(sub.clone()).await;
    assert_eq!(head, 2);
    assert_eq!(items, vec![(1, b"one".to_vec()), (2, b"two".to_vec())]);

    // Resuming from a cursor only returns what is newer.
    let mut p2 = Client::login(addr, &alice, &phone).await;
    let (items, _) = p2
        .subscribe(Sub {
            since: 1,
            ..sub.clone()
        })
        .await;
    assert_eq!(items, vec![(2, b"two".to_vec())]);

    // Live: the laptop pushes, the phone sees it at once, the laptop does not.
    assert_eq!(ack_seq(a.push(doc, 3, b"three").await), (3, false));
    match p.recv().await {
        ServerMsg::Updates {
            items, live: true, ..
        } => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].seq, 3);
            assert_eq!(items[0].data.as_ref(), b"three");
        }
        other => panic!("expected a live update, got {other:?}"),
    }
    a.quiet().await;
    a2.quiet().await;
}

async fn squatting_and_access(addr: SocketAddr) {
    let alice = User::new();
    let mallory = User::new();
    let (doc, sub) = alice.doc("note-1");
    let mut m = Client::login(addr, &mallory, &mallory.device()).await;

    // Mallory cannot claim Alice's doc id: it does not match her account.
    m.send(ClientMsg::Subscribe {
        docs: vec![sub.clone()],
    })
    .await;
    m.expect_error(ErrorCode::Forbidden).await;

    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub.clone()).await;
    a.push(doc, 1, b"secret").await;

    // Without a grant, Mallory can neither read nor write it.
    m.send(ClientMsg::Subscribe {
        docs: vec![Sub {
            salt: None,
            ..sub.clone()
        }],
    })
    .await;
    m.expect_error(ErrorCode::Forbidden).await;
    m.send(ClientMsg::Push {
        doc,
        update: Fixed([9; 16]),
        data: ByteBuf::from(b"x".to_vec()),
        kind: ItemKind::Data,
    })
    .await;
    m.expect_error(ErrorCode::Forbidden).await;

    // Unknown documents are not found, and only owners grant.
    let ghost = Fixed([5; 16]);
    m.grant(ghost, alice.account(), Role::Editor, Some(1), 0)
        .await;
    m.expect_error(ErrorCode::NotFound).await;

    // The manifest is per account: same salt, different ids, no clash.
    let ma = Sub {
        doc: doc_id(&alice.account(), &MANIFEST_SALT),
        salt: Some(MANIFEST_SALT),
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    };
    let mm = Sub {
        doc: doc_id(&mallory.account(), &MANIFEST_SALT),
        salt: Some(MANIFEST_SALT),
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    };
    a.subscribe(ma).await;
    m.subscribe(mm).await;
}

async fn sharing_grant_and_revoke(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("shared");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    a.subscribe(sub.clone()).await;
    a.push(doc, 1, b"hello").await;

    a.grant(doc, bob.account(), Role::Editor, Some(1), 0).await;
    assert_eq!(
        a.recv().await,
        ServerMsg::Granted {
            doc,
            member: bob.account(),
            role: Role::Editor,
            nonce: 0,
        }
    );

    let member_sub = Sub {
        doc,
        salt: None,
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    };
    let (items, _) = b.subscribe(member_sub.clone()).await;
    assert_eq!(items, vec![(1, b"hello".to_vec())]);
    // Members write too, and the owner sees it live.
    assert_eq!(ack_seq(b.push(doc, 1, b"hi alice").await), (2, false));
    match a.recv().await {
        ServerMsg::Updates {
            items, live: true, ..
        } => assert_eq!(items[0].seq, 2),
        other => panic!("expected a live update, got {other:?}"),
    }
    // A member cannot grant others.
    b.grant(doc, alice.account(), Role::Editor, Some(1), 0)
        .await;
    b.expect_error(ErrorCode::Forbidden).await;

    a.revoke(doc, bob.account(), None).await;
    assert!(matches!(a.recv().await, ServerMsg::Revoked { .. }));
    assert!(matches!(b.recv().await, ServerMsg::Revoked { .. }));
    // Revoked: no more live updates, no more writes.
    a.push(doc, 2, b"after").await;
    b.quiet().await;
    b.send(ClientMsg::Push {
        doc,
        update: Fixed([3; 16]),
        data: ByteBuf::from(b"x".to_vec()),
        kind: ItemKind::Data,
    })
    .await;
    b.expect_error(ErrorCode::Forbidden).await;
}

async fn envelopes(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let bob_dev = bob.device();
    let mut a = Client::login(addr, &alice, &alice.device()).await;

    // Bob has never connected: the server does not know him yet.
    a.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(b"sealed".to_vec()),
        nonce: 0,
        doc: None,
        key_version: None,
    })
    .await;
    a.expect_error(ErrorCode::NotFound).await;

    let b = Client::login(addr, &bob, &bob_dev).await;
    drop(b);
    a.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(b"sealed".to_vec()),
        nonce: 0,
        doc: None,
        key_version: None,
    })
    .await;
    assert_eq!(
        a.recv().await,
        ServerMsg::Sent {
            to: bob.account(),
            nonce: 0
        }
    );

    // Stored while Bob was away, delivered on login.
    let mut b = Client::login(addr, &bob, &bob_dev).await;
    let id = match b.recv().await {
        ServerMsg::Envelope { id, from, payload } => {
            assert_eq!(from, alice.account());
            assert_eq!(payload.as_ref(), b"sealed");
            id
        }
        other => panic!("expected an envelope, got {other:?}"),
    };
    // Live while Bob is online.
    a.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(b"second".to_vec()),
        nonce: 0,
        doc: None,
        key_version: None,
    })
    .await;
    a.recv().await;
    match b.recv().await {
        ServerMsg::Envelope { payload, .. } => assert_eq!(payload.as_ref(), b"second"),
        other => panic!("expected an envelope, got {other:?}"),
    }
    b.send(ClientMsg::AckEnvelope { id }).await;
    b.send(ClientMsg::Ping).await;
    assert_eq!(b.recv().await, ServerMsg::Pong);

    // After the ack only the second one is still waiting.
    let mut b = Client::login(addr, &bob, &bob_dev).await;
    match b.recv().await {
        ServerMsg::Envelope { payload, .. } => assert_eq!(payload.as_ref(), b"second"),
        other => panic!("expected an envelope, got {other:?}"),
    }
    b.quiet().await;
}

async fn headers(addr: SocketAddr) {
    let alice = User::new();
    let mallory = User::new();
    let lookup = Fixed([42; 32]);
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.send(ClientMsg::PutHeader {
        lookup,
        blob: ByteBuf::from(b"sealed-header".to_vec()),
        generation: 1,
    })
    .await;
    a.send(ClientMsg::Ping).await;
    assert_eq!(a.recv().await, ServerMsg::Pong);

    // Someone else cannot overwrite it.
    let mut m = Client::login(addr, &mallory, &mallory.device()).await;
    m.send(ClientMsg::PutHeader {
        lookup,
        blob: ByteBuf::from(b"evil".to_vec()),
        generation: 1,
    })
    .await;
    m.expect_error(ErrorCode::Forbidden).await;

    // A new device fetches it before logging in, a limited number of times.
    let (mut c, _) = Client::connect(addr).await;
    c.send(ClientMsg::FetchHeader { lookup }).await;
    match c.recv().await {
        ServerMsg::Header { blob: Some(b) } => assert_eq!(b.as_ref(), b"sealed-header"),
        other => panic!("expected the header, got {other:?}"),
    }
    c.send(ClientMsg::FetchHeader {
        lookup: Fixed([0; 32]),
    })
    .await;
    assert_eq!(c.recv().await, ServerMsg::Header { blob: None });
    c.send(ClientMsg::FetchHeader { lookup }).await;
    c.recv().await;
    c.send(ClientMsg::FetchHeader { lookup }).await;
    c.expect_error(ErrorCode::Forbidden).await;
    assert!(c.closed().await);
}

async fn concurrent_writers_keep_one_order(addr: SocketAddr) {
    let alice = std::sync::Arc::new(User::new());
    let (doc, sub) = alice.doc("busy");
    let mut owner = Client::login(addr, &alice, &alice.device()).await;
    owner.subscribe(sub.clone()).await;
    let mut tasks = Vec::new();
    for w in 0..4u8 {
        let dev = alice.device();
        let user = alice.clone();
        let sub = sub.clone();
        tasks.push(tokio::spawn(async move {
            let mut c = Client::login(addr, &user, &dev).await;
            c.subscribe(Sub { since: 0, ..sub }).await;
            let mut seqs = Vec::new();
            for i in 0..10u8 {
                c.send(ClientMsg::Push {
                    doc,
                    update: Fixed([w * 16 + i; 16]),
                    data: ByteBuf::from(vec![w, i]),
                    kind: ItemKind::Data,
                })
                .await;
                // Live updates from the others may arrive between acks.
                loop {
                    match c.recv().await {
                        ServerMsg::Ack { seq, .. } => {
                            seqs.push(seq);
                            break;
                        }
                        ServerMsg::Updates { .. } => {}
                        other => panic!("unexpected {other:?}"),
                    }
                }
            }
            seqs
        }));
    }
    let mut all = Vec::new();
    for t in tasks {
        all.extend(t.await.unwrap());
    }
    all.sort();
    assert_eq!(all, (1..=40).collect::<Vec<u64>>());
    // The owner's device saw all 40, live, in strictly increasing order.
    let mut last = 0;
    let mut count = 0;
    while count < 40 {
        match owner.recv().await {
            ServerMsg::Updates {
                items, live: true, ..
            } => {
                for i in items {
                    assert!(i.seq > last, "out of order: {} after {last}", i.seq);
                    last = i.seq;
                    count += 1;
                }
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    let fresh = alice.device();
    let mut c = Client::login(addr, &alice, &fresh).await;
    let (items, head) = c.subscribe(sub).await;
    assert_eq!(head, 40);
    assert_eq!(items.len(), 40);
}

async fn too_large(addr: SocketAddr) {
    let alice = User::new();
    let (doc, sub) = alice.doc("big");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub).await;
    a.send(ClientMsg::Push {
        doc,
        update: UpdateId::from([1; 16]),
        data: ByteBuf::from(vec![0; qn_sync_proto::MAX_UPDATE + 1]),
        kind: ItemKind::Data,
    })
    .await;
    a.expect_error(ErrorCode::TooLarge).await;
}

/// Each account keeps one key card on the server, which anyone logged in
/// may read; the server bounds its size, keeps the newest one and forgets
/// it when the account closes. Since protocol 9 it also checks the card is
/// the account's own, and pins its ML-DSA-87 key: a card from before that
/// key existed is kept until one with the key comes, and none after it
/// may drop it.
async fn kem_cards(addr: SocketAddr) {
    let (alice, classic) = User::with_card_from_v0_9_50();
    let bob = User::new();
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    let fetch = |of: AccountId| ClientMsg::FetchKemCard { account: of };
    let put = |card: Vec<u8>| ClientMsg::PutKemCard {
        card: ByteBuf::from(card),
    };

    // None yet: the person has not opened an app that publishes one.
    b.send(fetch(alice.account())).await;
    assert_eq!(
        b.recv().await,
        ServerMsg::KemCard {
            account: alice.account(),
            card: None
        }
    );
    // A card from before ML-DSA (v0.9.49 and v0.9.50) is taken.
    let parsed: serde_json::Value = serde_json::from_slice(&classic).unwrap();
    assert!(
        parsed.get("dsa").is_none(),
        "the recorded card has no ML-DSA key"
    );
    a.send(put(classic.clone())).await;
    assert_eq!(a.recv().await, ServerMsg::KemCardStored);
    // Neither bytes that are no card, nor Bob's card, nor Alice's card
    // with half its ML-DSA part, stands for Alice. (From another device:
    // each refusal is a strike against the connection.)
    let mut half = alice.id.kem_card().unwrap();
    half.dsa_proof.clear();
    let mut other = Client::login(addr, &alice, &alice.device()).await;
    for card in [
        b"second".to_vec(),
        bob.card(),
        serde_json::to_vec(&half).unwrap(),
    ] {
        other.send(put(card)).await;
        other.expect_error(ErrorCode::BadRequest).await;
    }
    b.send(fetch(alice.account())).await;
    assert_eq!(
        b.recv().await,
        ServerMsg::KemCard {
            account: alice.account(),
            card: Some(ByteBuf::from(classic.clone()))
        }
    );
    // Today's card replaces it, and the same card again is taken too.
    for _ in 0..2 {
        a.send(put(alice.card())).await;
        assert_eq!(a.recv().await, ServerMsg::KemCardStored);
    }
    // Its ML-DSA key is now pinned: the old card would drop it.
    a.send(put(classic)).await;
    a.expect_refusal(ErrorCode::Forbidden, DSA_KEY_PINNED).await;
    b.send(fetch(alice.account())).await;
    assert_eq!(
        b.recv().await,
        ServerMsg::KemCard {
            account: alice.account(),
            card: Some(ByteBuf::from(alice.card()))
        }
    );
    a.send(put(vec![0; qn_sync_proto::MAX_KEM_CARD + 1])).await;
    a.expect_error(ErrorCode::TooLarge).await;

    // Closing the account takes the card with it.
    a.send(alice.close()).await;
    assert_eq!(a.recv().await, ServerMsg::AccountClosed);
    assert!(a.closed().await);
    b.send(fetch(alice.account())).await;
    assert_eq!(
        b.recv().await,
        ServerMsg::KemCard {
            account: alice.account(),
            card: None
        }
    );
}

/// Once the account's ML-DSA-87 key is pinned (protocol 9), logging in,
/// revoking a device and closing the account each need the identity's
/// ML-DSA signature beside its Ed25519 one; before, the Ed25519 one is
/// enough, so an app from before that key still logs in. A missing or
/// wrong ML-DSA signature is answered with the words an app acts on.
async fn a_pinned_ml_dsa_key_is_required(addr: SocketAddr) {
    let alice = User::new();
    let mallory = User::new();
    let laptop = alice.device();
    let phone = alice.device();
    // Before the pin, a device certified with Ed25519 alone logs in.
    let mut old = alice.device();
    old.cert_pq.clear();
    let mut l = Client::login(addr, &alice, &laptop).await;
    Client::login(addr, &alice, &old).await;
    Client::login(addr, &alice, &phone).await;
    l.send(ClientMsg::PutKemCard {
        card: ByteBuf::from(alice.card()),
    })
    .await;
    assert_eq!(l.recv().await, ServerMsg::KemCardStored);

    // Now that one is turned away, and so is a certificate whose ML-DSA
    // half is another device's or another identity's.
    let mut other_device = alice.device();
    other_device.cert_pq = alice.id.certify_device_pq(&[9; 32]).unwrap();
    let mut other_identity = alice.device();
    other_identity.cert_pq = mallory
        .id
        .certify_device_pq(&other_identity.key.public())
        .unwrap();
    for dev in [&old, &other_device, &other_identity] {
        let (mut c, nonce) = Client::connect(addr).await;
        c.send_auth(&alice, dev, &nonce, None).await;
        c.expect_refusal(ErrorCode::AuthFailed, PQ_SIGNATURE_REQUIRED)
            .await;
        assert!(c.closed().await);
    }
    // With both certificates, a known device and a new one log in.
    Client::login(addr, &alice, &laptop).await;
    Client::login(addr, &alice, &alice.device()).await;

    // A revocation without its ML-DSA signature, or with another one's,
    // revokes nothing; the session goes on.
    let target = phone.key.public();
    let ClientMsg::RevokeDevice {
        device, signature, ..
    } = alice.revoke(target)
    else {
        unreachable!()
    };
    let other_pq = alice.id.sign_device_revoke_pq(&[9; 32]).unwrap();
    for pq in [Vec::new(), other_pq] {
        l.send(ClientMsg::RevokeDevice {
            device,
            signature,
            pq_signature: ByteBuf::from(pq),
        })
        .await;
        l.expect_refusal(ErrorCode::AuthFailed, PQ_SIGNATURE_REQUIRED)
            .await;
        // The phone is still there: the refusal came before any change.
        l.send(ClientMsg::ListDevices).await;
        match l.recv().await {
            ServerMsg::Devices { items } => {
                let p = items.iter().find(|d| d.device == device).unwrap();
                assert!(!p.revoked, "a refused revocation revoked the phone");
            }
            other => panic!("expected the device list, got {other:?}"),
        }
    }
    l.send(alice.revoke(target)).await;
    assert_eq!(l.recv().await, ServerMsg::DeviceRevoked { device });

    // The same for closing the account.
    let ClientMsg::CloseAccount { signature, .. } = alice.close() else {
        unreachable!()
    };
    let wrong = mallory.id.sign_account_close_pq().unwrap();
    for pq in [Vec::new(), wrong] {
        l.send(ClientMsg::CloseAccount {
            signature,
            pq_signature: ByteBuf::from(pq),
        })
        .await;
        l.expect_refusal(ErrorCode::AuthFailed, PQ_SIGNATURE_REQUIRED)
            .await;
    }
    l.send(ClientMsg::Ping).await;
    assert_eq!(l.recv().await, ServerMsg::Pong);
    l.send(alice.close()).await;
    assert_eq!(l.recv().await, ServerMsg::AccountClosed);
}

/// A card stored before protocol 9 (by a server that kept it as bytes)
/// that carries an ML-DSA-87 key gets that key pinned by the account's
/// first login that brings an ML-DSA certificate, which is then checked
/// against it. A login without one pins nothing, so a close record from
/// before v0.9.54 (which can never sign with ML-DSA) still closes such an
/// account. `handle` reaches the same storage as the server's repository.
async fn a_card_from_before_is_pinned_at_login<R: Repo, H: Repo>(repo: R, handle: H) {
    let addr = serve(repo).await;
    let (alice, bob) = (User::new(), User::new());
    let laptop = alice.device();
    for user in [&alice, &bob] {
        Client::login(addr, user, &user.device()).await;
        handle
            .put_kem_card(user.account(), user.card(), None)
            .await
            .unwrap();
    }

    // A login without the ML-DSA certificate: in, nothing pinned.
    let mut old = alice.device();
    old.cert_pq.clear();
    Client::login(addr, &alice, &old).await;
    assert_eq!(handle.dsa_key(alice.account()).await.unwrap(), None);
    // One with a wrong certificate pins the card's key and is refused.
    let mut wrong = alice.device();
    wrong.cert_pq = bob.id.certify_device_pq(&wrong.key.public()).unwrap();
    let (mut c, nonce) = Client::connect(addr).await;
    c.send_auth(&alice, &wrong, &nonce, None).await;
    c.expect_refusal(ErrorCode::AuthFailed, PQ_SIGNATURE_REQUIRED)
        .await;
    assert_eq!(
        handle.dsa_key(alice.account()).await.unwrap(),
        Some(alice.id.dsa_key().to_bytes())
    );
    // From then on, both certificates are needed.
    Client::login(addr, &alice, &laptop).await;
    let (mut c, nonce) = Client::connect(addr).await;
    c.send_auth(&alice, &old, &nonce, None).await;
    c.expect_refusal(ErrorCode::AuthFailed, PQ_SIGNATURE_REQUIRED)
        .await;

    // An old app's close of an account not yet pinned: no ML-DSA
    // certificate and no ML-DSA signature, and the account closes.
    let mut closing = bob.device();
    closing.cert_pq.clear();
    let mut c = Client::login(addr, &bob, &closing).await;
    let ClientMsg::CloseAccount { signature, .. } = bob.close() else {
        unreachable!()
    };
    c.send(ClientMsg::CloseAccount {
        signature,
        pq_signature: ByteBuf::new(),
    })
    .await;
    assert_eq!(c.recv().await, ServerMsg::AccountClosed);
    assert_eq!(handle.dsa_key(bob.account()).await.unwrap(), None);
}

/// A document of megabyte items (an attachment's pieces) catches up whole:
/// the server spreads a page over several messages that each fit a frame.
async fn large_items_catch_up_in_frames_that_fit(addr: SocketAddr) {
    let alice = User::new();
    let (doc, sub) = alice.doc("pieces");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub.clone()).await;
    let piece = vec![9u8; 1024 * 1024 + 48];
    for n in 0..24u8 {
        assert!(matches!(
            a.push(doc, n, &piece).await,
            ServerMsg::Ack {
                duplicate: false,
                ..
            }
        ));
    }
    let mut b = Client::login(addr, &alice, &alice.device()).await;
    let (items, head) = b.subscribe(sub).await;
    assert_eq!(head, 24);
    assert_eq!(items.len(), 24);
    assert!(items.iter().all(|(_, d)| d == &piece));
}

async fn reader_role(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("read-only");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    a.subscribe(sub).await;
    a.push(doc, 1, b"hello").await;
    a.grant(doc, bob.account(), Role::Reader, Some(1), 0).await;
    assert!(matches!(
        a.recv().await,
        ServerMsg::Granted {
            role: Role::Reader,
            ..
        }
    ));

    // A reader catches up and is told it cannot write.
    let member = Sub {
        doc,
        salt: None,
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    };
    let (items, head, writable) = b.subscribe_full(member).await;
    assert_eq!((items.len(), head, writable), (1, 1, false));
    match b.push(doc, 1, b"nope").await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::Forbidden),
        other => panic!("a reader's push must be refused, got {other:?}"),
    }
    a.push(doc, 2, b"still mine").await;
    match b.recv().await {
        ServerMsg::Updates { items, .. } => assert_eq!(items[0].seq, 2),
        other => panic!("a reader still reads live, got {other:?}"),
    }

    // Promoted to editor: told at once, and the next push lands.
    a.grant(doc, bob.account(), Role::Editor, None, 0).await;
    a.recv().await;
    assert_eq!(
        b.recv().await,
        ServerMsg::Access {
            doc,
            writable: true
        }
    );
    assert_eq!(ack_seq(b.push(doc, 3, b"now I can").await), (3, false));
}

async fn reader_push_is_refused(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("read-only-2");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    a.subscribe(sub).await;
    a.grant(doc, bob.account(), Role::Reader, Some(1), 0).await;
    a.recv().await;
    match b.push(doc, 1, b"x").await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::Forbidden),
        other => panic!("a reader's push must be refused, got {other:?}"),
    }
}

/// Phase 14: every request that names another account's document,
/// envelope or device with a forged or leaked id is refused, whatever the
/// asker's place: a stranger, a reader or an editor. Each attempt reaches
/// nothing (the owner's log, members and inbox stay as they were), and a
/// reader stays read-only.
async fn forged_ids_reach_nothing_of_another_account(addr: SocketAddr) {
    let alice = User::new();
    let rita = User::new();
    let eddie = User::new();
    let mallory = User::new();
    let alice_dev = alice.device();
    let (rita_dev, eddie_dev, mallory_dev) = (rita.device(), eddie.device(), mallory.device());
    let (doc, sub) = alice.doc("only-mine");
    let mut a = Client::login(addr, &alice, &alice_dev).await;
    // The server knows an account once it has logged in.
    for (user, dev) in [
        (&rita, &rita_dev),
        (&eddie, &eddie_dev),
        (&mallory, &mallory_dev),
    ] {
        drop(Client::login(addr, user, dev).await);
    }
    a.subscribe(sub.clone()).await;
    for n in 1..=3 {
        a.push(doc, n, b"secret").await;
    }
    for (member, role) in [
        (rita.account(), Role::Reader),
        (eddie.account(), Role::Editor),
    ] {
        a.grant(doc, member, role, Some(1), 0).await;
        assert!(matches!(a.recv().await, ServerMsg::Granted { .. }));
    }

    // What each of them may not do to Alice's document, and the code the
    // server answers. The editor's own edits are allowed, so they are left
    // out of its row. Each attempt gets a connection of its own: five
    // refusals on one connection end it (checked at the end).
    let askers = [
        ("stranger", &mallory, &mallory_dev),
        ("reader", &rita, &rita_dev),
        ("editor", &eddie, &eddie_dev),
    ];
    for (who, user, dev) in askers {
        let mut refused = Vec::new();
        if who != "editor" {
            refused.push(ClientMsg::Push {
                doc,
                update: Fixed([0xd0; 16]),
                data: ByteBuf::from(b"x".to_vec()),
                kind: ItemKind::Data,
            });
        }
        refused.extend([
            ClientMsg::Push {
                doc,
                update: Fixed([0xd1; 16]),
                data: ByteBuf::from(br#"{"note_id":"n","version":2,"envelopes":[]}"#.to_vec()),
                kind: ItemKind::KeyEpoch,
            },
            ClientMsg::Compact {
                doc,
                covers: 3,
                update: Fixed([0xd2; 16]),
                data: ByteBuf::from(sealed(1, b"swapped base")),
            },
            ClientMsg::DeleteDoc { doc, receipt: None },
            ClientMsg::Grant {
                doc,
                member: mallory.account(),
                role: Role::Editor,
                key_version: Some(1),
                nonce: 0,
            },
            ClientMsg::Revoke {
                doc,
                member: rita.account(),
                before: None,
            },
            ClientMsg::Settle {
                doc,
                reaped_seen: 0,
            },
            // A share envelope that names the document is the owner's.
            ClientMsg::SendEnvelope {
                to: rita.account(),
                payload: ByteBuf::from(b"forged key".to_vec()),
                nonce: 0,
                doc: Some(doc),
                key_version: Some(1),
            },
        ]);
        // A stranger may not even follow it.
        if who == "stranger" {
            refused.push(ClientMsg::Subscribe {
                docs: vec![Sub {
                    salt: None,
                    ..sub.clone()
                }],
            });
        }
        for msg in refused {
            // Granting or removing oneself is turned back as a bad request
            // before any role is looked at.
            let to_self = matches!(&msg,
                ClientMsg::Grant { member, .. } | ClientMsg::Revoke { member, .. }
                    if *member == user.account());
            let expect = if to_self {
                ErrorCode::BadRequest
            } else {
                ErrorCode::Forbidden
            };
            let what = format!("{who}: {msg:?}");
            let mut c = Client::login(addr, user, dev).await;
            c.send(msg).await;
            match c.recv().await {
                ServerMsg::Error { code, .. } => assert_eq!(code, expect, "{what}"),
                other => panic!("{what} must be refused, got {other:?}"),
            }
        }
    }

    // A reader cannot promote itself.
    let mut r = Client::login(addr, &rita, &rita_dev).await;
    r.grant(doc, rita.account(), Role::Editor, None, 0).await;
    r.expect_error(ErrorCode::BadRequest).await;

    // An envelope id that leaks to Mallory does not let her drop it from
    // Rita's inbox.
    a.send(ClientMsg::SendEnvelope {
        to: rita.account(),
        payload: ByteBuf::from(b"for rita".to_vec()),
        nonce: 7,
        doc: None,
        key_version: None,
    })
    .await;
    a.recv().await;
    let id = match r.recv().await {
        ServerMsg::Envelope { id, .. } => id,
        other => panic!("expected the envelope, got {other:?}"),
    };
    let mut m = Client::login(addr, &mallory, &mallory_dev).await;
    m.send(ClientMsg::AckEnvelope { id }).await;
    m.send(ClientMsg::Ping).await;
    assert_eq!(m.recv().await, ServerMsg::Pong);
    let mut r = Client::login(addr, &rita, &rita_dev).await;
    match r.recv().await {
        ServerMsg::Envelope {
            id: kept, payload, ..
        } => {
            assert_eq!((kept, payload.as_ref()), (id, &b"for rita"[..]));
        }
        other => panic!("the envelope must still wait for Rita, got {other:?}"),
    }

    // Mallory's own signature over Alice's device id revokes nothing.
    m.send(mallory.revoke(alice_dev.key.public())).await;
    m.expect_error(ErrorCode::NotFound).await;
    drop(Client::login(addr, &alice, &alice_dev).await);

    // Alice's log, members and roles are as she left them. A device that
    // wrote nothing reads the log: catch-up leaves out a device's own
    // edits, so the one that pushed them would see an empty log either way.
    let whole: Vec<(u64, Vec<u8>)> = (1..=3).map(|seq| (seq, b"secret".to_vec())).collect();
    let mut fresh = Client::login(addr, &alice, &alice.device()).await;
    assert_eq!(fresh.subscribe(sub).await, (whole.clone(), 3));
    let member = Sub {
        doc,
        salt: None,
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    };
    let (items, rita_head, rita_writes) = r
        .subscribe_with(member.clone(), |i| (i.seq, i.data.into_vec()))
        .await;
    assert_eq!((items, rita_head, rita_writes), (whole, 3, false));
    let mut e = Client::login(addr, &eddie, &eddie_dev).await;
    let (_, _, eddie_writes) = e.subscribe_full(member.clone()).await;
    assert!(eddie_writes);

    // Someone who keeps guessing is cut off: the fifth refusal ends the
    // connection.
    let mut m = Client::login(addr, &mallory, &mallory_dev).await;
    for _ in 0..4 {
        m.send(ClientMsg::Subscribe {
            docs: vec![member.clone()],
        })
        .await;
        m.expect_error(ErrorCode::Forbidden).await;
    }
    m.send(ClientMsg::Subscribe { docs: vec![member] }).await;
    m.expect_error(ErrorCode::Forbidden).await;
    assert!(m.closed().await, "five refusals must end the connection");
}

async fn key_epochs_and_compaction(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("rotated");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    a.subscribe(sub.clone()).await;
    for n in 1..=3 {
        a.push(doc, n, b"edit").await;
    }
    a.grant(doc, bob.account(), Role::Editor, Some(1), 0).await;
    a.recv().await;

    // Only the owner publishes key epochs or bases.
    match b.push_kind(doc, 9, ItemKind::KeyEpoch).await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::Forbidden),
        other => panic!("expected a refusal, got {other:?}"),
    }
    match a.push_kind(doc, 8, ItemKind::Base).await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::BadRequest),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(ack_seq(a.push_epoch(doc, 4, 2).await), (4, false));
    assert_eq!(
        ack_seq(a.push(doc, 5, &sealed(2, b"edit under the new key")).await),
        (5, false)
    );

    // Compaction cannot reach past the head, and only the owner compacts.
    a.send(ClientMsg::Compact {
        doc,
        covers: 99,
        update: Fixed([6; 16]),
        data: ByteBuf::from(sealed(2, b"base")),
    })
    .await;
    a.expect_error(ErrorCode::BadRequest).await;
    b.send(ClientMsg::Compact {
        doc,
        covers: 5,
        update: Fixed([6; 16]),
        data: ByteBuf::from(sealed(2, b"base")),
    })
    .await;
    b.expect_error(ErrorCode::Forbidden).await;
    a.send(ClientMsg::Compact {
        doc,
        covers: 5,
        update: Fixed([6; 16]),
        data: ByteBuf::from(sealed(2, b"base")),
    })
    .await;
    assert_eq!(a.recv().await, ServerMsg::Compacted { doc, seq: 6 });

    // A new device sees the key epoch (kept) and the base, not the edits.
    let mut fresh = Client::login(addr, &alice, &alice.device()).await;
    let (items, head, writable) = fresh.subscribe_full(sub).await;
    assert_eq!(head, 6);
    assert!(writable);
    assert_eq!(items, vec![(4, ItemKind::KeyEpoch), (6, ItemKind::Base)]);
    // Bob, subscribed or not, finds the same log.
    let (items, _, _) = b
        .subscribe_full(Sub {
            doc,
            salt: None,
            since: 0,
            intent: qn_sync_proto::SubIntent::Plain,
        })
        .await;
    assert_eq!(items, vec![(4, ItemKind::KeyEpoch), (6, ItemKind::Base)]);
}

/// A sealed item under key `version`: the version in clear, then anything.
fn sealed(version: u32, rest: &[u8]) -> Vec<u8> {
    let mut v = version.to_be_bytes().to_vec();
    v.extend_from_slice(rest);
    v
}

async fn stale_edits_are_turned_back(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("removal");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    a.subscribe(sub.clone()).await;
    a.grant(doc, bob.account(), Role::Editor, Some(1), 0).await;
    a.recv().await;
    // The owner's other device, which follows nothing, so no live updates
    // come between its requests and their answers.
    let mut o = Client::login(addr, &alice, &alice.device()).await;

    // Before any key change, edits under the first key go in.
    assert_eq!(
        ack_seq(b.push(doc, 1, &sealed(1, b"before")).await),
        (1, false)
    );

    // An epoch that does not say which key it brings is refused.
    match o.push_kind(doc, 2, ItemKind::KeyEpoch).await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::BadRequest),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(ack_seq(o.push_epoch(doc, 3, 2).await), (2, false));

    // Bob's edit stored before the change, retried because its Ack was
    // lost: the original Ack, not a request to seal it again.
    assert_eq!(
        ack_seq(b.push(doc, 1, &sealed(1, b"before")).await),
        (1, true)
    );

    // Bob had not seen it: his edit under key 1 is turned back, not stored.
    let stale = ServerMsg::Stale {
        doc,
        update: Fixed([4; 16]),
        key_version: 2,
    };
    assert_eq!(
        b.push(doc, 4, &sealed(1, b"after the removal")).await,
        stale
    );
    // Something that does not say its key is turned back too.
    assert_eq!(
        b.push(doc, 5, &[0, 0]).await,
        ServerMsg::Stale {
            doc,
            update: Fixed([5; 16]),
            key_version: 2,
        }
    );
    // Sealed again under key 2, the same edit goes in.
    assert_eq!(
        ack_seq(b.push(doc, 4, &sealed(2, b"after the removal")).await),
        (3, false)
    );
    // A replayed older epoch, or a second epoch for the version already
    // stored (another device of the owner changing the key at the same
    // time), is turned back: nothing is stored and the key stays.
    for (n, v) in [(6u8, 1u32), (14, 2), (15, 4)] {
        assert_eq!(
            o.push_epoch(doc, n, v).await,
            ServerMsg::EpochStale {
                doc,
                update: Fixed([n; 16]),
                key_version: 2,
            }
        );
    }
    assert_eq!(
        ack_seq(b.push(doc, 16, &sealed(2, b"still under key 2")).await),
        (4, false)
    );
    assert_eq!(
        b.push(doc, 7, &sealed(1, b"late")).await,
        ServerMsg::Stale {
            doc,
            update: Fixed([7; 16]),
            key_version: 2,
        }
    );

    // A base sealed under the old key is turned back as well.
    o.send(ClientMsg::Compact {
        doc,
        covers: 4,
        update: Fixed([8; 16]),
        data: ByteBuf::from(sealed(1, b"base")),
    })
    .await;
    assert_eq!(
        o.recv().await,
        ServerMsg::Stale {
            doc,
            update: Fixed([8; 16]),
            key_version: 2,
        }
    );
    o.send(ClientMsg::Compact {
        doc,
        covers: 4,
        update: Fixed([9; 16]),
        data: ByteBuf::from(sealed(2, b"base")),
    })
    .await;
    assert_eq!(o.recv().await, ServerMsg::Compacted { doc, seq: 5 });

    // A key no epoch announced is refused outright, for edits and bases
    // alike, and nothing is stored: a member cannot invent a version to
    // make everyone else's honest edits look stale.
    for (n, v) in [(10u8, 3u32), (11, 9), (12, u32::MAX)] {
        match b.push(doc, n, &sealed(v, b"from the future")).await {
            ServerMsg::Error { code, doc: d, .. } => {
                assert_eq!(code, ErrorCode::BadRequest);
                assert_eq!(d, Some(doc));
            }
            other => panic!("expected a refusal for key {v}, got {other:?}"),
        }
    }
    o.send(ClientMsg::Compact {
        doc,
        covers: 5,
        update: Fixed([13; 16]),
        data: ByteBuf::from(sealed(7, b"base")),
    })
    .await;
    match o.recv().await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::BadRequest),
        other => panic!("expected a refusal, got {other:?}"),
    }
    // The honest key still goes in after the refusals, right after the
    // base: the refusals stored nothing, so the next number is 6. (A fresh
    // id, because a compaction may forget the ids it folded in.)
    assert_eq!(
        ack_seq(b.push(doc, 14, &sealed(2, b"after the refusals")).await),
        (6, false)
    );

    // Nothing under key 1 after the epoch reached the log (Bob's device
    // reads all of it; epochs are the JSON items).
    let (items, head) = b
        .subscribe(Sub {
            doc,
            salt: None,
            since: 0,
            intent: qn_sync_proto::SubIntent::Plain,
        })
        .await;
    assert_eq!(head, 6);
    let after_epoch: Vec<u32> = items
        .iter()
        .filter(|(seq, d)| *seq > 2 && d.first() != Some(&b'{'))
        .filter_map(|(_, d)| {
            d.get(..4)
                .map(|h| u32::from_be_bytes(h.try_into().unwrap()))
        })
        .collect();
    assert!(!after_epoch.is_empty());
    assert!(after_epoch.iter().all(|v| *v >= 2), "{after_epoch:?}");
}

/// Load: eight editors push 40 edits each while the owner changes the key
/// five times. Editors lag behind on purpose (half their edits use the key
/// before the one they last heard of) and seal again when turned back. In
/// the end every edit is stored exactly once, and no edit in the log comes
/// after an epoch newer than its own key.
async fn key_changes_under_load_never_let_an_old_key_in(addr: SocketAddr) {
    const EDITORS: u8 = 8;
    const EDITS: u8 = 40;
    const NEWEST: u32 = 6;
    let alice = User::new();
    let (doc, sub) = alice.doc("load");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub).await;
    let editors: Vec<User> = (0..EDITORS).map(|_| User::new()).collect();
    let mut sessions = Vec::new();
    for e in &editors {
        sessions.push(Client::login(addr, e, &e.device()).await);
        a.grant(doc, e.account(), Role::Editor, Some(1), 0).await;
        // The owner's own device follows the note, so live edits may come
        // before the answer; skip to it.
        loop {
            if let ServerMsg::Granted { .. } = a.recv().await {
                break;
            }
        }
    }

    let mut o = Client::login(addr, &alice, &alice.device()).await;
    // Each editor holds its first edit, sealed under key 1, until the
    // owner's first key change is stored, so every editor is turned back
    // at least once whatever the timing.
    let (newest_tx, newest_rx) = tokio::sync::watch::channel(1u32);
    let mut tasks = Vec::new();
    for (n, mut c) in sessions.into_iter().enumerate() {
        let mut newest_rx = newest_rx.clone();
        tasks.push(tokio::spawn(async move {
            newest_rx.wait_for(|v| *v >= 2).await.unwrap();
            let mut believed = 1u32;
            let mut seed = 0x9e37_79b9u32 ^ (n as u32 + 1);
            let mut turned_back = 0u32;
            for i in 0..EDITS {
                let mut id = [0u8; 16];
                id[0] = n as u8;
                id[1] = i;
                id[2] = 0xed;
                // Spread the edits over the time the key changes take.
                tokio::time::sleep(Duration::from_millis(2)).await;
                loop {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let lag = seed & 1 == 1 && believed > 1;
                    let v = if lag { believed - 1 } else { believed };
                    c.send(ClientMsg::Push {
                        doc,
                        update: Fixed(id),
                        data: ByteBuf::from(sealed(v, &[n as u8, i])),
                        kind: ItemKind::Data,
                    })
                    .await;
                    match c.recv().await {
                        ServerMsg::Ack { .. } => break,
                        ServerMsg::Stale { key_version, .. } => {
                            turned_back += 1;
                            assert!(key_version > v);
                            believed = believed.max(key_version);
                        }
                        other => panic!("unexpected answer: {other:?}"),
                    }
                }
            }
            turned_back
        }));
    }
    for v in 2..=NEWEST {
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(matches!(
            o.push_epoch(doc, 200 + v as u8, v).await,
            ServerMsg::Ack { .. }
        ));
        newest_tx.send_replace(v);
    }
    let mut turned_back = 0;
    for t in tasks {
        turned_back += t.await.unwrap();
    }
    assert!(
        turned_back >= u32::from(EDITORS),
        "every editor's first edit should have been turned back"
    );

    // A fresh device reads the whole log.
    let mut f = Client::login(addr, &alice, &alice.device()).await;
    let (items, _) = f
        .subscribe(Sub {
            doc,
            salt: None,
            since: 0,
            intent: qn_sync_proto::SubIntent::Plain,
        })
        .await;
    let mut epoch = 1u32;
    let mut edits = std::collections::HashSet::new();
    for (seq, data) in &items {
        if data.first() == Some(&b'{') {
            epoch = epoch.max(qn_sync_proto::key_epoch_version(data).unwrap());
            continue;
        }
        let v = qn_sync_proto::sealed_key_version(data).unwrap();
        assert!(
            v >= epoch,
            "edit at {seq} under key {v} after epoch {epoch}"
        );
        assert!(edits.insert(data[4..].to_vec()), "edit stored twice");
    }
    assert_eq!(epoch, NEWEST);
    assert_eq!(edits.len(), EDITORS as usize * EDITS as usize);
}

/// Penetration: what a removed member, a hostile editor or a hostile
/// owner's client can try against key versions. Each attempt is refused
/// and the server keeps serving.
async fn hostile_key_epochs_and_edits_are_refused(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let eve = User::new();
    let (doc, sub) = alice.doc("hostile");
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    let mut e = Client::login(addr, &eve, &eve.device()).await;
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub).await;
    for member in [bob.account(), eve.account()] {
        a.grant(doc, member, Role::Editor, Some(1), 0).await;
        a.recv().await;
    }
    let mut o = Client::login(addr, &alice, &alice.device()).await;

    // An editor cannot announce a key change, even a well-formed one.
    match e.push_epoch(doc, 1, 99).await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::Forbidden),
        other => panic!("expected a refusal, got {other:?}"),
    }

    // Malformed epochs from the owner's own client: refused, nothing stored.
    let deep = "[".repeat(100_000);
    let hostile: Vec<Vec<u8>> = vec![
        deep.into_bytes(),
        br#"{"version":"2"}"#.to_vec(),
        br#"{"version":2.5}"#.to_vec(),
        br#"{"version":-2}"#.to_vec(),
        br#"{"version":99999999999999999999}"#.to_vec(),
        br#"{"version":2,"version":3}"#.to_vec(),
        br#"{"note_id":"n"}"#.to_vec(),
        vec![0xff; 4096],
        Vec::new(),
    ];
    for (i, data) in hostile.into_iter().enumerate() {
        o.send(ClientMsg::Push {
            doc,
            update: Fixed([0x40 + i as u8; 16]),
            data: ByteBuf::from(data),
            kind: ItemKind::KeyEpoch,
        })
        .await;
        o.expect_error(ErrorCode::BadRequest).await;
        // Too many refusals end a connection; start a fresh one now and then.
        if i % 3 == 2 {
            o = Client::login(addr, &alice, &alice.device()).await;
        }
    }
    let mut o = Client::login(addr, &alice, &alice.device()).await;
    assert_eq!(ack_seq(o.push_epoch(doc, 2, 2).await), (1, false));

    // Bob is removed. His old-key edits are refused for being removed; Eve,
    // still an editor, cannot slip one in under the old key either, in any
    // shape: short, empty, or with the version spelled one below.
    a.revoke(doc, bob.account(), None).await;
    loop {
        if let ServerMsg::Revoked { .. } = a.recv().await {
            break;
        }
    }
    match b.push(doc, 3, &sealed(1, b"removed")).await {
        ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::Forbidden),
        other => panic!("expected a refusal, got {other:?}"),
    }
    for (n, data) in [
        (4u8, sealed(1, b"old")),
        (5, sealed(0, b"zero")),
        (6, vec![0, 0, 0]),
        (7, Vec::new()),
    ] {
        assert_eq!(
            e.push(doc, n, &data).await,
            ServerMsg::Stale {
                doc,
                update: Fixed([n; 16]),
                key_version: 2,
            }
        );
    }
    // A thousand stale pushes in a row cost the server nothing lasting and
    // store nothing.
    for n in 0..1000u16 {
        let mut id = [0x77u8; 16];
        id[..2].copy_from_slice(&n.to_be_bytes());
        e.send(ClientMsg::Push {
            doc,
            update: Fixed(id),
            data: ByteBuf::from(sealed(1, b"flood")),
            kind: ItemKind::Data,
        })
        .await;
    }
    for _ in 0..1000 {
        assert!(matches!(e.recv().await, ServerMsg::Stale { .. }));
    }
    assert_eq!(
        ack_seq(e.push(doc, 8, &sealed(2, b"honest")).await),
        (2, false)
    );
    let (_, head) = Client::login(addr, &alice, &alice.device())
        .await
        .subscribe(Sub {
            doc,
            salt: None,
            since: 0,
            intent: qn_sync_proto::SubIntent::Plain,
        })
        .await;
    assert_eq!(head, 2, "only the epoch and the honest edit were stored");
}

/// Two devices of the owner: one removes Bob (its key epoch lands first, then
/// its `Revoke` comes late), the other shares the note with Bob again after
/// that epoch. The late removal must not undo the later share; a grant made
/// before the epoch (Carol's) is still taken off by it.
async fn a_late_revoke_keeps_a_later_share(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let carol = User::new();
    let (doc, sub) = alice.doc("two devices");
    let mut a1 = Client::login(addr, &alice, &alice.device()).await;
    let mut a2 = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    let mut c = Client::login(addr, &carol, &carol.device()).await;
    a1.subscribe(sub).await;
    assert_eq!(ack_seq(a1.push(doc, 1, b"hello").await), (1, false));
    for who in [bob.account(), carol.account()] {
        a1.grant(doc, who, Role::Editor, Some(1), 0).await;
        assert!(matches!(a1.recv().await, ServerMsg::Granted { .. }));
    }
    // Device 1 removes Bob and Carol: its epoch is stored at seq 2.
    let (epoch_seq, _) = ack_seq(a1.push_epoch(doc, 2, 2).await);
    assert_eq!(epoch_seq, 2);
    // Device 2, which has not heard of the removal, shares with Bob again.
    a2.grant(doc, bob.account(), Role::Editor, Some(2), 0).await;
    assert!(matches!(a2.recv().await, ServerMsg::Granted { .. }));
    // Device 1's removals arrive late, each marked with its epoch.
    for who in [bob.account(), carol.account()] {
        a1.revoke(doc, who, Some(epoch_seq)).await;
        loop {
            if let ServerMsg::Revoked { member, .. } = a1.recv().await
                && member == who
            {
                break;
            }
        }
    }
    // Bob keeps the later share and writes under the new key.
    assert_eq!(
        ack_seq(b.push(doc, 3, &sealed(2, b"still here")).await),
        (3, false)
    );
    // Carol's grant came before the epoch: she is out.
    c.send(ClientMsg::Push {
        doc,
        update: Fixed([4; 16]),
        data: ByteBuf::from(sealed(2, b"let me in")),
        kind: ItemKind::Data,
    })
    .await;
    c.expect_error(ErrorCode::Forbidden).await;
    // A removal with no mark takes Bob off whatever the order.
    a1.revoke(doc, bob.account(), None).await;
    loop {
        if let ServerMsg::Revoked { member, .. } = a1.recv().await
            && member == bob.account()
        {
            break;
        }
    }
    b.send(ClientMsg::Push {
        doc,
        update: Fixed([5; 16]),
        data: ByteBuf::from(sealed(2, b"gone")),
        kind: ItemKind::Data,
    })
    .await;
    b.expect_error(ErrorCode::Forbidden).await;
}

/// A share hands the member a key. If the document already has a newer key
/// epoch (stored by another device of the owner), that key opens nothing
/// new: the grant is turned back and nothing changes.
async fn a_share_under_an_old_key_is_turned_back(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("old key share");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    a.subscribe(sub).await;
    assert_eq!(ack_seq(a.push(doc, 1, b"hello").await), (1, false));
    // Before any epoch, the key is version 1.
    a.grant(doc, bob.account(), Role::Editor, Some(1), 0).await;
    assert!(matches!(a.recv().await, ServerMsg::Granted { .. }));
    a.revoke(doc, bob.account(), None).await;
    assert!(matches!(a.recv().await, ServerMsg::Revoked { .. }));
    assert_eq!(ack_seq(a.push_epoch(doc, 2, 2).await), (2, false));
    // Key 1 after epoch 2: refused, and Bob is still out.
    a.grant(doc, bob.account(), Role::Editor, Some(1), 0).await;
    assert_eq!(
        a.recv().await,
        ServerMsg::GrantStale {
            doc,
            member: bob.account(),
            key_version: 2,
            nonce: 0,
            member_role: None,
        }
    );
    b.send(ClientMsg::Push {
        doc,
        update: Fixed([3; 16]),
        data: ByteBuf::from(sealed(2, b"x")),
        kind: ItemKind::Data,
    })
    .await;
    b.expect_error(ErrorCode::Forbidden).await;
    // Under key 2 it goes, and so does a role change, which names no key.
    for v in [Some(2), None] {
        a.grant(doc, bob.account(), Role::Editor, v, 0).await;
        assert!(matches!(a.recv().await, ServerMsg::Granted { .. }));
    }
    assert_eq!(ack_seq(b.push(doc, 4, &sealed(2, b"in")).await), (3, false));
}

/// Two devices of the owner change the key at the same time: only the
/// first epoch for a version is stored. The second is turned back with the
/// version now stored, a retry of the first gets its original Ack, and the
/// loser's next epoch (built on the winner) goes. A log's first epoch may
/// bring any version past 1 (an owner who moved servers announces the key
/// it holds); after that, no skipping ahead.
async fn one_key_epoch_per_version(addr: SocketAddr) {
    let alice = User::new();
    let (doc, sub) = alice.doc("one epoch");
    let mut a1 = Client::login(addr, &alice, &alice.device()).await;
    let mut a2 = Client::login(addr, &alice, &alice.device()).await;
    a1.subscribe(sub.clone()).await;
    assert_eq!(ack_seq(a1.push(doc, 1, b"hello").await), (1, false));
    // Version 1 is never announced: it is the key a note starts with.
    assert_eq!(
        a2.push_epoch(doc, 8, 1).await,
        ServerMsg::EpochStale {
            doc,
            update: Fixed([8; 16]),
            key_version: 0,
        }
    );
    // The first epoch in a log may bring any later version: the owner moved
    // here with a key already changed on another server.
    assert_eq!(ack_seq(a1.push_epoch(doc, 2, 3).await), (2, false));
    // From then on, one per version, each the one after the newest.
    assert_eq!(
        a2.push_epoch(doc, 3, 3).await,
        ServerMsg::EpochStale {
            doc,
            update: Fixed([3; 16]),
            key_version: 3,
        }
    );
    assert_eq!(
        a2.push_epoch(doc, 9, 5).await,
        ServerMsg::EpochStale {
            doc,
            update: Fixed([9; 16]),
            key_version: 3,
        }
    );
    // The first device's epoch sent again (its Ack was lost).
    assert_eq!(ack_seq(a1.push_epoch(doc, 2, 3).await), (2, true));
    // The second device, now holding the winner's key, changes it again.
    assert_eq!(ack_seq(a2.push_epoch(doc, 4, 4).await), (3, false));
    let mut a3 = Client::login(addr, &alice, &alice.device()).await;
    let (items, head, _) = a3.subscribe_full(sub).await;
    assert_eq!(head, 3);
    let epochs: Vec<u64> = items
        .iter()
        .filter(|(_, k)| *k == ItemKind::KeyEpoch)
        .map(|(seq, _)| *seq)
        .collect();
    assert_eq!(epochs, vec![2, 3], "one epoch per version");

    // At the last version there is no next one: the server neither
    // overflows nor wraps to 0. A retry of the stored epoch still gets its
    // Ack, and any other epoch is turned back.
    let (doc, sub) = alice.doc("last epoch");
    let dev = alice.device();
    let mut a1 = Client::login(addr, &alice, &dev).await;
    let mut a2 = Client::login(addr, &alice, &alice.device()).await;
    a1.subscribe(sub).await;
    assert_eq!(ack_seq(a1.push(doc, 1, b"hello").await), (1, false));
    assert_eq!(ack_seq(a1.push_epoch(doc, 2, u32::MAX).await), (2, false));
    for (n, v) in [(3, u32::MAX), (4, 0), (5, 1), (6, 2)] {
        assert_eq!(
            a2.push_epoch(doc, n, v).await,
            ServerMsg::EpochStale {
                doc,
                update: Fixed([n; 16]),
                key_version: u32::MAX,
            }
        );
    }
    assert_eq!(ack_seq(a1.push_epoch(doc, 2, u32::MAX).await), (2, true));
}

/// A share must hand over the document's newest key: version 1 before any
/// epoch, the newest epoch's after. Older or newer is turned back with the
/// version the server holds, and the device's `nonce` comes back with
/// every answer so it can tell which share was answered.
async fn grants_hand_over_the_newest_key(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("newest key");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let _b = Client::login(addr, &bob, &bob.device()).await;
    a.subscribe(sub).await;
    assert_eq!(ack_seq(a.push(doc, 1, b"hello").await), (1, false));
    let grant = |v: u32, nonce: u64| ClientMsg::Grant {
        doc,
        member: bob.account(),
        role: Role::Editor,
        key_version: Some(v),
        nonce,
    };
    // Key 2 before any epoch: the server never stored it.
    a.send(grant(2, 11)).await;
    assert_eq!(
        a.recv().await,
        ServerMsg::GrantStale {
            doc,
            member: bob.account(),
            key_version: 0,
            nonce: 11,
            member_role: None,
        }
    );
    a.send(grant(1, 12)).await;
    assert_eq!(
        a.recv().await,
        ServerMsg::Granted {
            doc,
            member: bob.account(),
            role: Role::Editor,
            nonce: 12,
        }
    );
    assert_eq!(ack_seq(a.push_epoch(doc, 2, 2).await), (2, false));
    // Bob is in from the grant at 12: a refusal says so, so a device whose
    // reply to that grant was lost, retrying it after the key changed,
    // keeps him on its list with the role the server holds.
    for (v, nonce) in [(1, 13), (3, 14)] {
        a.send(grant(v, nonce)).await;
        assert_eq!(
            a.recv().await,
            ServerMsg::GrantStale {
                doc,
                member: bob.account(),
                key_version: 2,
                nonce,
                member_role: Some(Role::Editor),
            }
        );
    }
    a.send(grant(2, 15)).await;
    assert!(matches!(
        a.recv().await,
        ServerMsg::Granted { nonce: 15, .. }
    ));
}

/// A role change hands over no key: it never adds someone, and it does not
/// move the point a member's grant was made at, so a removal decided before
/// it (marked with its epoch) still takes the member off.
async fn a_role_change_neither_adds_nor_outlives_a_removal(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let carol = User::new();
    let (doc, sub) = alice.doc("role change");
    let mut a1 = Client::login(addr, &alice, &alice.device()).await;
    let mut a2 = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    let mut c = Client::login(addr, &carol, &carol.device()).await;
    a1.subscribe(sub.clone()).await;
    assert_eq!(ack_seq(a1.push(doc, 1, b"hello").await), (1, false));
    a1.grant(doc, bob.account(), Role::Editor, Some(1), 1).await;
    assert!(matches!(a1.recv().await, ServerMsg::Granted { .. }));
    // Device 1 removes Bob: its epoch is stored at seq 2.
    let (epoch_seq, _) = ack_seq(a1.push_epoch(doc, 2, 2).await);
    // Device 2, which has not heard, changes Bob's role, then tries to add
    // Carol with a role change alone.
    for who in [bob.account(), carol.account()] {
        a2.grant(doc, who, Role::Reader, None, 0).await;
    }
    assert!(matches!(a2.recv().await, ServerMsg::Granted { .. }));
    a2.expect_error(ErrorCode::NotFound).await;
    // Device 1's removal arrives: Bob goes all the same.
    a1.revoke(doc, bob.account(), Some(epoch_seq)).await;
    loop {
        match a1.recv().await {
            ServerMsg::Revoked { member, .. } => {
                assert_eq!(member, bob.account());
                break;
            }
            ServerMsg::Updates { .. } => {} // Not it yet: wait for the next one.
            other => panic!("expected Revoked, got {other:?}"),
        }
    }
    for (who, user) in [(&mut b, &bob), (&mut c, &carol)] {
        let _ = user;
        who.send(ClientMsg::Push {
            doc,
            update: Fixed([7; 16]),
            data: ByteBuf::from(sealed(2, b"x")),
            kind: ItemKind::Data,
        })
        .await;
        // Bob may first hear of his removal; either way, nothing is stored.
        loop {
            match who.recv().await {
                ServerMsg::Revoked { .. } | ServerMsg::Access { .. } => {} // Not it yet: wait for the next one.
                ServerMsg::Error { code, .. } => {
                    assert_eq!(code, ErrorCode::Forbidden);
                    break;
                }
                other => panic!("expected a refusal, got {other:?}"),
            }
        }
        // Nor can either of them read it: Bob's role change did not keep
        // him on, and the refused role change gave Carol nothing.
        who.send(ClientMsg::Subscribe {
            docs: vec![Sub {
                salt: None,
                ..sub.clone()
            }],
        })
        .await;
        loop {
            match who.recv().await {
                ServerMsg::Revoked { .. } | ServerMsg::Access { .. } => {} // Not it yet: wait for the next one.
                ServerMsg::Error { code, .. } => {
                    assert_eq!(code, ErrorCode::Forbidden);
                    break;
                }
                other => panic!("expected a refused read, got {other:?}"),
            }
        }
    }
}

/// A share's envelope is stored only for someone still a member, and only
/// if it hands over the newest key: a key epoch stored between the grant
/// and the envelope (another device removing someone) turns the envelope
/// back so the device seals it again under the new key; a removal landed
/// meanwhile turns it back for good.
async fn envelopes_hand_over_the_newest_key_to_members_only(addr: SocketAddr) {
    let alice = User::new();
    let bob = User::new();
    let mallory = User::new();
    let (doc, sub) = alice.doc("envelope check");
    let mut a1 = Client::login(addr, &alice, &alice.device()).await;
    let mut a2 = Client::login(addr, &alice, &alice.device()).await;
    let bob_dev = bob.device();
    let _b = Client::login(addr, &bob, &bob_dev).await;
    let mut m = Client::login(addr, &mallory, &mallory.device()).await;
    a1.subscribe(sub).await;
    assert_eq!(ack_seq(a1.push(doc, 1, b"hello").await), (1, false));
    let envelope = |v: Option<u32>, nonce: u64| ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(b"sealed key".to_vec()),
        nonce,
        doc: v.map(|_| doc),
        key_version: v,
    };
    // The grant lands under key 1 ...
    a1.grant(doc, bob.account(), Role::Editor, Some(1), 1).await;
    assert!(matches!(a1.recv().await, ServerMsg::Granted { .. }));
    // ... then another device stores epoch 2 before the envelope goes.
    assert_eq!(ack_seq(a2.push_epoch(doc, 2, 2).await), (2, false));
    let skip_live = |m: ServerMsg| !matches!(m, ServerMsg::Updates { .. });
    a1.send(envelope(Some(1), 21)).await;
    let mut got = a1.recv().await;
    while !skip_live(got.clone()) {
        got = a1.recv().await;
    }
    assert_eq!(
        got,
        ServerMsg::EnvelopeStale {
            to: bob.account(),
            nonce: 21,
            key_version: 2,
            member: true,
        }
    );
    a1.send(envelope(Some(2), 22)).await;
    assert_eq!(
        a1.recv().await,
        ServerMsg::Sent {
            to: bob.account(),
            nonce: 22,
        }
    );
    // Only the owner may name a document; half a share is refused.
    m.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(b"x".to_vec()),
        nonce: 0,
        doc: Some(doc),
        key_version: Some(2),
    })
    .await;
    m.expect_error(ErrorCode::Forbidden).await;
    a1.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(b"x".to_vec()),
        nonce: 0,
        doc: Some(doc),
        key_version: None,
    })
    .await;
    a1.expect_error(ErrorCode::BadRequest).await;
    // Once Bob is removed, no key reaches him, not even the newest.
    a1.revoke(doc, bob.account(), None).await;
    assert!(matches!(a1.recv().await, ServerMsg::Revoked { .. }));
    a1.send(envelope(Some(2), 23)).await;
    assert_eq!(
        a1.recv().await,
        ServerMsg::EnvelopeStale {
            to: bob.account(),
            nonce: 23,
            key_version: 2,
            member: false,
        }
    );
    // Two envelopes went in all: the one stored, and none of the refused.
    let mut b = Client::login(addr, &bob, &bob_dev).await;
    let mut stored = 0;
    while let Some(m) = b.try_recv(Duration::from_millis(300)).await {
        if let ServerMsg::Envelope { payload, .. } = m {
            assert_eq!(payload.as_ref(), b"sealed key");
            stored += 1;
        }
    }
    assert_eq!(stored, 1);
}

async fn device_revocation(addr: SocketAddr) {
    let alice = User::new();
    let mallory = User::new();
    let laptop = alice.device();
    let phone = alice.device();
    let mut l = Client::login(addr, &alice, &laptop).await;
    let mut p = Client::login(addr, &alice, &phone).await;
    let m_dev = mallory.device();
    let _m = Client::login(addr, &mallory, &m_dev).await;

    l.send(ClientMsg::ListDevices).await;
    match l.recv().await {
        ServerMsg::Devices { items } => {
            assert_eq!(items.len(), 2);
            assert!(items.iter().all(|d| !d.revoked));
        }
        other => panic!("expected the device list, got {other:?}"),
    }

    let target = phone.key.public();
    // A signature that is not the account's identity is refused.
    l.send(mallory.revoke(target)).await;
    l.expect_error(ErrorCode::AuthFailed).await;
    // A device does not revoke itself.
    let me = laptop.key.public();
    l.send(alice.revoke(me)).await;
    l.expect_error(ErrorCode::BadRequest).await;
    // Someone else's device is not found, even with a valid signature.
    let theirs = m_dev.key.public();
    l.send(alice.revoke(theirs)).await;
    l.expect_error(ErrorCode::NotFound).await;

    l.send(alice.revoke(target)).await;
    assert_eq!(
        l.recv().await,
        ServerMsg::DeviceRevoked {
            device: Fixed(target)
        }
    );
    // The phone's live session ends at once, and it cannot log in again.
    p.expect_error(ErrorCode::AuthFailed).await;
    assert!(p.closed().await);
    let (mut again, nonce) = Client::connect(addr).await;
    again.send_auth(&alice, &phone, &nonce, None).await;
    again.expect_error(ErrorCode::AuthFailed).await;

    l.send(ClientMsg::ListDevices).await;
    match l.recv().await {
        ServerMsg::Devices { items } => {
            let phone = items.iter().find(|d| d.device.0 == target).unwrap();
            assert!(phone.revoked);
        }
        other => panic!("expected the device list, got {other:?}"),
    }

    // A device this server never saw (one revoked after the backup it came
    // back from, told again by the device that revoked it) is kept as
    // revoked, so it is refused when it first logs in here (v0.9.67).
    let tablet = alice.device();
    let unseen = tablet.key.public();
    l.send(alice.revoke(unseen)).await;
    assert_eq!(
        l.recv().await,
        ServerMsg::DeviceRevoked {
            device: Fixed(unseen)
        }
    );
    let (mut late, nonce) = Client::connect(addr).await;
    late.send_auth(&alice, &tablet, &nonce, None).await;
    late.expect_error(ErrorCode::AuthFailed).await;
    l.send(ClientMsg::ListDevices).await;
    match l.recv().await {
        ServerMsg::Devices { items } => {
            let tablet = items.iter().find(|d| d.device.0 == unseen).unwrap();
            assert!(tablet.revoked);
        }
        other => panic!("expected the device list, got {other:?}"),
    }
    // Someone else's device is still not theirs to revoke.
    l.send(alice.revoke(theirs)).await;
    l.expect_error(ErrorCode::NotFound).await;
}

async fn header_generations(addr: SocketAddr) {
    let alice = User::new();
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    let put = |lookup: u8, generation: u64| ClientMsg::PutHeader {
        lookup: Fixed([lookup; 32]),
        blob: ByteBuf::from(vec![lookup]),
        generation,
    };
    a.send(put(1, 2)).await;
    // An older header cannot replace a newer one (rollback).
    a.send(put(2, 1)).await;
    a.expect_error(ErrorCode::Forbidden).await;
    a.send(put(3, 3)).await;
    a.send(ClientMsg::Ping).await;
    assert_eq!(a.recv().await, ServerMsg::Pong);
    let (mut c, _) = Client::connect(addr).await;
    c.send(ClientMsg::FetchHeader {
        lookup: Fixed([3; 32]),
    })
    .await;
    assert!(matches!(
        c.recv().await,
        ServerMsg::Header { blob: Some(_) }
    ));
}

/// Alice (laptop and phone) owns a note shared with Bob, who follows it,
/// is an editor of Bob's note, and has an envelope waiting for Carol: the
/// starting point of closing and of deleting her account.
struct Ending {
    alice: User,
    bob: User,
    carol: User,
    laptop: Device,
    phone: Device,
    carol_dev: Device,
    l: Client,
    /// A second session of the laptop itself, following Bob's note.
    l2: Client,
    p: Client,
    b: Client,
    doc: DocId,
    member_sub: Sub,
    bobs: DocId,
    bobs_sub: Sub,
}

impl Ending {
    async fn new(addr: SocketAddr) -> Self {
        let alice = User::new();
        let bob = User::new();
        let carol = User::new();
        let laptop = alice.device();
        let phone = alice.device();
        let carol_dev = carol.device();
        let mut l = Client::login(addr, &alice, &laptop).await;
        let mut l2 = Client::login(addr, &alice, &laptop).await;
        let p = Client::login(addr, &alice, &phone).await;
        let mut b = Client::login(addr, &bob, &bob.device()).await;
        drop(Client::login(addr, &carol, &carol_dev).await);
        let (doc, sub) = alice.doc("shared");
        l.subscribe(sub).await;
        l.push(doc, 1, b"hello").await;
        l.grant(doc, bob.account(), Role::Editor, Some(1), 0).await;
        assert!(matches!(l.recv().await, ServerMsg::Granted { .. }));
        let member_sub = Sub {
            doc,
            salt: None,
            since: 0,
            intent: qn_sync_proto::SubIntent::Plain,
        };
        b.subscribe(member_sub.clone()).await;
        let (bobs, bobs_sub) = bob.doc("bobs");
        b.subscribe(bobs_sub.clone()).await;
        b.grant(bobs, alice.account(), Role::Editor, Some(1), 0)
            .await;
        assert!(matches!(b.recv().await, ServerMsg::Granted { .. }));
        l2.subscribe(Sub {
            doc: bobs,
            salt: None,
            since: 0,
            intent: qn_sync_proto::SubIntent::Plain,
        })
        .await;
        // A key handed to Carol before the end, still waiting for her.
        l.send(ClientMsg::SendEnvelope {
            to: carol.account(),
            payload: ByteBuf::from(b"handover".to_vec()),
            nonce: 0,
            doc: None,
            key_version: None,
        })
        .await;
        assert!(matches!(l.recv().await, ServerMsg::Sent { .. }));
        Self {
            alice,
            bob,
            carol,
            laptop,
            phone,
            carol_dev,
            l,
            l2,
            p,
            b,
            doc,
            member_sub,
            bobs,
            bobs_sub,
        }
    }

    /// Alice's laptop sends `msg`, signed by the wrong key or over the
    /// wrong bytes: it is refused, and the session goes on.
    async fn refused_and_still_on(&mut self, msg: ClientMsg) {
        self.l.send(msg).await;
        self.l.expect_error(ErrorCode::AuthFailed).await;
        self.l.send(ClientMsg::Ping).await;
        assert_eq!(self.l.recv().await, ServerMsg::Pong);
    }

    /// After the answer: every session of Alice's ends, the phone and the
    /// laptop's second session told why (deleted when `deleted` is set,
    /// closed otherwise; CodeRabbit on PR 169), Bob keeps his copy of her
    /// note read-only, and neither the laptop (nor the phone, when
    /// `deleted` is set) nor a newly certified device logs in again.
    async fn ended(&mut self, addr: SocketAddr, deleted: bool) {
        let words = if deleted {
            qn_sync_proto::OWN_ACCOUNT_DELETED
        } else {
            qn_sync_proto::OWN_ACCOUNT_CLOSED
        };
        assert!(self.l.closed().await);
        for c in [&mut self.p, &mut self.l2] {
            c.expect_refusal(ErrorCode::AccountClosed, words).await;
            assert!(c.closed().await);
        }
        assert_eq!(
            self.b.recv().await,
            ServerMsg::Revoked {
                doc: self.doc,
                member: self.bob.account()
            }
        );
        let fresh = self.alice.device();
        let mut devices = vec![&self.laptop, &fresh];
        if deleted {
            devices.push(&self.phone);
        }
        for dev in devices {
            let (mut c, nonce) = Client::connect(addr).await;
            c.send_auth(&self.alice, dev, &nonce, None).await;
            c.expect_refusal(ErrorCode::AccountClosed, words).await;
            assert!(c.closed().await);
        }
    }
}

/// Closing an account after its keys were changed: the server forgets what
/// it held for the account, ends its sessions and refuses it from then on,
/// while what it already sent to others stays theirs.
async fn account_closing(addr: SocketAddr) {
    let mut e = Ending::new(addr).await;
    // Someone else's signature does not close Alice's account, and the
    // session goes on.
    let theirs = e.bob.close();
    e.refused_and_still_on(theirs).await;

    e.l.send(e.alice.close()).await;
    assert_eq!(e.l.recv().await, ServerMsg::AccountClosed);
    e.ended(addr, false).await;
    // Nothing can be shared or sent to the closed account.
    e.b.grant(e.bobs, e.alice.account(), Role::Reader, Some(1), 1)
        .await;
    e.b.expect_error(ErrorCode::AccountClosed).await;
    e.b.send(ClientMsg::SendEnvelope {
        to: e.alice.account(),
        payload: ByteBuf::from(b"sealed".to_vec()),
        nonce: 2,
        doc: None,
        key_version: None,
    })
    .await;
    e.b.expect_error(ErrorCode::AccountClosed).await;
    // Bob's own note no longer lists Alice, and her note is gone.
    e.b.send(ClientMsg::Subscribe {
        docs: vec![e.member_sub.clone()],
    })
    .await;
    assert!(matches!(e.b.recv().await, ServerMsg::Error { .. }));
    e.b.send(ClientMsg::Ping).await;
    assert_eq!(e.b.recv().await, ServerMsg::Pong);

    // What Alice sent before stays with Carol.
    let mut c = Client::login(addr, &e.carol, &e.carol_dev).await;
    match c.recv().await {
        ServerMsg::Envelope { from, payload, .. } => {
            assert_eq!(from, e.alice.account());
            assert_eq!(payload.as_ref(), b"handover");
        }
        other => panic!("expected the envelope, got {other:?}"),
    }
}

/// Deleting an account (protocol 23): a close, or someone else's
/// deletion, does not pass for it; the server answers with what went
/// (owned documents, devices, envelopes still waiting), ends its sessions
/// and refuses its devices from then on, and what it had sent and not yet
/// been fetched is gone, while its edits in someone else's note stay
/// there for that note's owner.
async fn account_deleting(addr: SocketAddr) {
    let mut e = Ending::new(addr).await;
    // Alice edits Bob's note too; Bob sees it live.
    e.l.subscribe(Sub {
        doc: e.bobs,
        salt: None,
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    })
    .await;
    assert!(matches!(
        e.l.push(e.bobs, 2, b"from alice").await,
        ServerMsg::Ack { .. }
    ));
    let bobs = e.bobs;
    assert!(matches!(
        e.b.recv().await,
        ServerMsg::Updates { doc: d, live: true, .. } if d == bobs
    ));

    // Neither her close signature nor Bob's deletion deletes her account.
    let ClientMsg::CloseAccount {
        signature,
        pq_signature,
    } = e.alice.close()
    else {
        unreachable!()
    };
    e.refused_and_still_on(ClientMsg::DeleteAccount {
        signature,
        pq_signature,
    })
    .await;
    let theirs = e.bob.delete();
    e.refused_and_still_on(theirs).await;

    e.l.send(e.alice.delete()).await;
    assert_eq!(
        e.l.recv().await,
        ServerMsg::AccountDeleted {
            docs: 1,
            devices: 2,
            envelopes: 1,
        }
    );
    e.ended(addr, true).await;
    // Carol's inbox no longer holds the envelope.
    let mut c = Client::login(addr, &e.carol, &e.carol_dev).await;
    c.send(ClientMsg::Ping).await;
    assert_eq!(c.recv().await, ServerMsg::Pong);
    // Bob's note keeps Alice's edit: it is his note's content now.
    let mut b2 = Client::login(addr, &e.bob, &e.bob.device()).await;
    let (items, _) = b2.subscribe(e.bobs_sub.clone()).await;
    assert!(items.iter().any(|(_, data)| data == b"from alice"));
}

/// Two sessions of one account close it at the same time: one closes it,
/// the other is told it is already closed; neither is left half way.
async fn closing_twice_at_once(addr: SocketAddr) {
    let alice = User::new();
    let mut l = Client::login(addr, &alice, &alice.device()).await;
    let mut p = Client::login(addr, &alice, &alice.device()).await;
    for i in 0..4u8 {
        let (doc, sub) = alice.doc(&format!("n{i}"));
        l.subscribe(sub).await;
        l.push(doc, 1, b"x").await;
    }
    let close = alice.close();
    l.send(close.clone()).await;
    p.send(close).await;
    let mut closed = 0;
    for c in [&mut l, &mut p] {
        match c.recv().await {
            ServerMsg::AccountClosed => closed += 1,
            ServerMsg::Error {
                code: ErrorCode::AccountClosed,
                ..
            } => {}
            other => panic!("expected the account closed, got {other:?}"),
        }
        assert!(c.closed_after_account_closed().await);
    }
    assert_eq!(closed, 1);
}

/// The owner deletes a shared note for good (protocol 5). Returns what the
/// note left on the server before (its edit, key epoch and share envelope),
/// none of which may be stored afterwards, and what another note left there
/// (an edit and a share envelope still waiting), which must all stay.
async fn doc_deleting(addr: SocketAddr) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let alice = User::new();
    let bob = User::new();
    let mut l = Client::login(addr, &alice, &alice.device()).await;
    let mut p = Client::login(addr, &alice, &alice.device()).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;

    let edit = b"an edit of the deleted note".to_vec();
    let kept = b"an edit of another note".to_vec();
    let (doc, sub) = alice.doc("gone");
    l.subscribe(sub.clone()).await;
    assert_eq!(ack_seq(l.push(doc, 1, &edit).await), (1, false));
    assert_eq!(ack_seq(l.push_epoch(doc, 2, 2).await), (2, false));
    let epoch = br#"{"note_id":"n","version":2,"envelopes":[]}"#.to_vec();
    l.grant(doc, bob.account(), Role::Editor, Some(2), 0).await;
    assert!(matches!(l.recv().await, ServerMsg::Granted { .. }));
    // The share's envelope, still waiting in Bob's inbox (never acked).
    let envelope = b"the note key, sealed to bob".to_vec();
    l.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(envelope.clone()),
        nonce: 5,
        doc: Some(doc),
        key_version: Some(2),
    })
    .await;
    assert!(matches!(l.recv().await, ServerMsg::Sent { nonce: 5, .. }));
    assert!(matches!(b.recv().await, ServerMsg::Envelope { .. }));
    let (other, other_sub) = alice.doc("kept");
    l.subscribe(other_sub).await;
    assert_eq!(ack_seq(l.push(other, 1, &kept).await), (1, false));
    // The other note's share, also waiting in Bob's inbox: deleting one
    // document must not take the envelopes of another.
    l.grant(other, bob.account(), Role::Reader, Some(1), 0)
        .await;
    assert!(matches!(l.recv().await, ServerMsg::Granted { .. }));
    let kept_envelope = b"the other note key, sealed to bob".to_vec();
    l.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(kept_envelope.clone()),
        nonce: 6,
        doc: Some(other),
        key_version: Some(1),
    })
    .await;
    assert!(matches!(l.recv().await, ServerMsg::Sent { nonce: 6, .. }));
    assert!(matches!(b.recv().await, ServerMsg::Envelope { .. }));
    // The phone follows the note, Bob too.
    p.subscribe(sub.clone()).await;
    let member_sub = Sub {
        doc,
        salt: None,
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    };
    b.subscribe(member_sub.clone()).await;

    // Only the owner deletes.
    b.send(ClientMsg::DeleteDoc { doc, receipt: None }).await;
    b.expect_error(ErrorCode::Forbidden).await;
    // The receipt is kept for good: one too large is refused, and the
    // document stays.
    l.send(ClientMsg::DeleteDoc {
        doc,
        receipt: Some(ByteBuf::from(vec![1; MAX_DELETE_RECEIPT + 1])),
    })
    .await;
    l.expect_error(ErrorCode::BadRequest).await;

    let receipt = ByteBuf::from(b"the owner's sealed receipt".to_vec());
    l.send(ClientMsg::DeleteDoc {
        doc,
        receipt: Some(receipt.clone()),
    })
    .await;
    // One answer, without the receipt: this session follows the note too,
    // but it asked, so its follower adds no second notice (the retry
    // below is the next thing it hears).
    assert_eq!(l.recv().await, deleted(doc, None));
    // The phone hears the note is gone, with the owner's receipt; Bob
    // keeps his copy read-only.
    assert_eq!(p.recv().await, deleted(doc, Some(&receipt)));
    assert_eq!(
        b.recv().await,
        ServerMsg::Revoked {
            doc,
            member: bob.account()
        }
    );
    // A retry after a lost answer is answered the same way, and so is an
    // id that never named anything.
    l.send(ClientMsg::DeleteDoc { doc, receipt: None }).await;
    assert_eq!(l.recv().await, deleted(doc, None));
    let never = Fixed([0xEE; 16]);
    l.send(ClientMsg::DeleteDoc {
        doc: never,
        receipt: None,
    })
    .await;
    assert_eq!(l.recv().await, deleted(never, None));
    // No device brings the note back, nor writes to it. One of the
    // owner's that still lists it gets the receipt after the refusal.
    p.send(ClientMsg::Subscribe {
        docs: vec![sub.clone()],
    })
    .await;
    p.expect_error(ErrorCode::NotFound).await;
    assert_eq!(p.recv().await, deleted(doc, Some(&receipt)));
    assert!(matches!(
        l.push(doc, 3, b"late").await,
        ServerMsg::Error {
            code: ErrorCode::NotFound,
            ..
        }
    ));
    b.send(ClientMsg::Subscribe {
        docs: vec![member_sub],
    })
    .await;
    b.expect_error(ErrorCode::NotFound).await;
    // Bob's inbox no longer holds the deleted note's share, only the other.
    let mut b2 = Client::login(addr, &bob, &bob.device()).await;
    match b2.recv().await {
        ServerMsg::Envelope { payload, .. } => assert_eq!(payload.into_vec(), kept_envelope),
        other => panic!("expected the other note's share, got {other:?}"),
    }
    b2.quiet().await;
    // The other note is untouched.
    let (items, _) = p
        .subscribe(Sub {
            doc: other,
            salt: None,
            since: 0,
            intent: qn_sync_proto::SubIntent::Plain,
        })
        .await;
    assert_eq!(items, vec![(1, kept.clone())]);
    (vec![edit, epoch, envelope], vec![kept, kept_envelope])
}

/// Fails if `stored` still holds one of `gone`, or lost one of `kept`.
fn assert_deleted(stored: &[Vec<u8>], gone: &[Vec<u8>], kept: &[Vec<u8>]) {
    for g in gone {
        assert!(
            !stored.iter().any(|s| s == g),
            "the server still keeps {:?}",
            String::from_utf8_lossy(g)
        );
    }
    for k in kept {
        assert!(
            stored.iter().any(|s| s == k),
            "the other note lost {:?}",
            String::from_utf8_lossy(k)
        );
    }
}

#[tokio::test]
async fn deleting_a_doc_leaves_nothing_of_it_in_memory() {
    let repo = MemRepo::new();
    let (gone, kept) = doc_deleting(serve(repo.clone()).await).await;
    assert_deleted(&repo.stored_bytes(), &gone, &kept);
}

/// The same deletion against the database, then a search of every table.
async fn deleting_a_doc_on_db(url: &str) {
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests()
        .await
        .expect("reset the test database");
    let audit = PgRepo::connect(url).await.expect("connect again");
    let (gone, kept) = doc_deleting(serve(repo).await).await;
    assert_deleted(&audit.stored_bytes().await.unwrap(), &gone, &kept);
}

// ------------------------------------------------------------------ runners

macro_rules! mem_tests {
    ($($name:ident),* $(,)?) => {
        $(
            #[tokio::test]
            async fn $name() {
                super::$name(serve(MemRepo::new()).await).await;
            }
        )*
    };
}

mod mem {
    use super::*;
    mem_tests!(
        login_and_bad_signature,
        push_ack_dedupe_and_catch_up,
        squatting_and_access,
        sharing_grant_and_revoke,
        envelopes,
        headers,
        concurrent_writers_keep_one_order,
        too_large,
        large_items_catch_up_in_frames_that_fit,
        reader_role,
        reader_push_is_refused,
        forged_ids_reach_nothing_of_another_account,
        key_epochs_and_compaction,
        stale_edits_are_turned_back,
        key_changes_under_load_never_let_an_old_key_in,
        hostile_key_epochs_and_edits_are_refused,
        device_revocation,
        header_generations,
        a_late_revoke_keeps_a_later_share,
        a_share_under_an_old_key_is_turned_back,
        one_key_epoch_per_version,
        grants_hand_over_the_newest_key,
        a_role_change_neither_adds_nor_outlives_a_removal,
        envelopes_hand_over_the_newest_key_to_members_only,
        account_closing,
        account_deleting,
        closing_twice_at_once,
        kem_cards,
        a_pinned_ml_dsa_key_is_required,
    );
}

/// The log generation a new login of `user` on `dev` is welcomed with
/// (protocol 14).
async fn generation_at_login(addr: SocketAddr, user: &User, dev: &Device) -> [u8; 16] {
    let (mut c, nonce) = Client::connect(addr).await;
    c.send_auth(user, dev, &nonce, None).await;
    match c.recv().await {
        ServerMsg::Welcome {
            generation: Some(g),
            ..
        } => g.0,
        other => panic!("expected a welcome with the log generation, got {other:?}"),
    }
}

/// Protocol 14 (v0.9.67): every login is welcomed with the log's
/// generation, the same at each login and on another server process on
/// the same storage, and a new one once the data came back from a backup
/// (which leaves it out), so the devices know to send again what the
/// backup lacks.
#[tokio::test]
async fn the_log_generation_marks_a_restore_in_memory() {
    let repo = MemRepo::new();
    let alice = User::new();
    let dev = alice.device();
    let addr = serve(repo.clone()).await;
    let seen = generation_at_login(addr, &alice, &dev).await;
    assert_eq!(generation_at_login(addr, &alice, &dev).await, seen);
    let again = serve(repo.clone()).await;
    assert_eq!(generation_at_login(again, &alice, &dev).await, seen);
    let restored = serve(repo.restored_copy()).await;
    let after = generation_at_login(restored, &alice, &dev).await;
    assert_ne!(after, seen, "data from a backup gets a new generation");
    assert_eq!(generation_at_login(restored, &alice, &dev).await, after);
}

/// [`the_log_generation_marks_a_restore_in_memory`] on a database, where a restore
/// is the backup script's dump, made without the generation's row
/// (`deploy/backup`): a server started again on the same database keeps
/// the generation, and one started on the restored data makes a new one.
async fn the_log_generation_marks_a_restore_on_db(url: &str) {
    let first = fresh_db(url).await;
    let alice = User::new();
    let dev = alice.device();
    let again = PgRepo::connect(url)
        .await
        .expect("connect again")
        .writing_without_claim_for_tests();
    let one = generation_at_login(serve(first).await, &alice, &dev).await;
    let reopened = PgRepo::connect(url)
        .await
        .expect("connect again")
        .writing_without_claim_for_tests();
    let two = generation_at_login(serve(reopened).await, &alice, &dev).await;
    assert_eq!(one, two, "a server started again keeps the generation");
    let restored = generation_at_login(
        serve({
            again
                .execute_for_tests("DELETE FROM qn_log_generation")
                .await
                .expect("leave the generation out");
            again
        })
        .await,
        &alice,
        &dev,
    )
    .await;
    assert_ne!(restored, one, "data from a backup gets a new generation");
}

#[tokio::test]
async fn a_card_from_before_is_pinned_at_login_in_memory() {
    let repo = MemRepo::new();
    a_card_from_before_is_pinned_at_login(repo.clone(), repo).await;
}

/// The newest key is read back from the log, not only remembered by the
/// process that saw the epoch: a server started later on the same storage
/// turns back the same stale edit.
#[tokio::test]
async fn a_restarted_server_reads_the_newest_key_from_the_log() {
    let repo = MemRepo::new();
    let alice = User::new();
    let bob = User::new();
    let (doc, sub) = alice.doc("restart");
    {
        let addr = serve(repo.clone()).await;
        let mut a = Client::login(addr, &alice, &alice.device()).await;
        // Bob's account exists once he has logged in.
        Client::login(addr, &bob, &bob.device()).await;
        a.subscribe(sub).await;
        a.grant(doc, bob.account(), Role::Editor, Some(1), 0).await;
        a.recv().await;
        assert_eq!(ack_seq(a.push_epoch(doc, 1, 2).await), (1, false));
    }
    let addr = serve(repo).await;
    let mut b = Client::login(addr, &bob, &bob.device()).await;
    assert_eq!(
        b.push(doc, 2, &sealed(1, b"stale")).await,
        ServerMsg::Stale {
            doc,
            update: Fixed([2; 16]),
            key_version: 2,
        }
    );
    assert_eq!(
        ack_seq(b.push(doc, 2, &sealed(2, b"fresh")).await),
        (2, false)
    );
}

async fn on_db<F, Fut>(url: &str, scenario: F)
where
    F: FnOnce(SocketAddr) -> Fut,
    Fut: Future<Output = ()>,
{
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests()
        .await
        .expect("reset the test database");
    scenario(serve(repo).await).await;
}

/// The pin at login against the database, through a second connection.
async fn a_card_from_before_is_pinned_at_login_on_db(url: &str) {
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests()
        .await
        .expect("reset the test database");
    let handle = PgRepo::connect(url)
        .await
        .expect("connect again")
        .writing_without_claim_for_tests();
    a_card_from_before_is_pinned_at_login(repo, handle).await;
}

/// All scenarios against one database, one after another (they share it).
#[tokio::test(flavor = "multi_thread")]
async fn database() {
    let Ok(url) = std::env::var("QN_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("QN_REQUIRE_DB").is_err(),
            "QN_REQUIRE_DB is set but QN_TEST_DATABASE_URL is not"
        );
        eprintln!("skipping database tests: QN_TEST_DATABASE_URL not set");
        return;
    };
    on_db(&url, login_and_bad_signature).await;
    on_db(&url, push_ack_dedupe_and_catch_up).await;
    on_db(&url, squatting_and_access).await;
    on_db(&url, sharing_grant_and_revoke).await;
    on_db(&url, envelopes).await;
    on_db(&url, headers).await;
    on_db(&url, concurrent_writers_keep_one_order).await;
    on_db(&url, too_large).await;
    on_db(&url, large_items_catch_up_in_frames_that_fit).await;
    on_db(&url, reader_role).await;
    on_db(&url, reader_push_is_refused).await;
    on_db(&url, forged_ids_reach_nothing_of_another_account).await;
    on_db(&url, key_epochs_and_compaction).await;
    on_db(&url, stale_edits_are_turned_back).await;
    on_db(&url, key_changes_under_load_never_let_an_old_key_in).await;
    on_db(&url, hostile_key_epochs_and_edits_are_refused).await;
    on_db(&url, device_revocation).await;
    on_db(&url, header_generations).await;
    on_db(&url, a_late_revoke_keeps_a_later_share).await;
    on_db(&url, a_share_under_an_old_key_is_turned_back).await;
    on_db(&url, one_key_epoch_per_version).await;
    on_db(&url, grants_hand_over_the_newest_key).await;
    on_db(&url, a_role_change_neither_adds_nor_outlives_a_removal).await;
    on_db(&url, envelopes_hand_over_the_newest_key_to_members_only).await;
    on_db(&url, account_closing).await;
    on_db(&url, account_deleting).await;
    on_db(&url, closing_twice_at_once).await;
    on_db(&url, kem_cards).await;
    on_db(&url, a_pinned_ml_dsa_key_is_required).await;
    a_card_from_before_is_pinned_at_login_on_db(&url).await;
    the_ml_dsa_key_is_pinned_once(&url).await;
    quotas_hold(serve_repo_with(fresh_db(&url).await, tiny_quotas()).await).await;
    the_account_index_has_room(serve_repo_with(fresh_db(&url).await, tiny_quotas()).await).await;
    the_day_has_a_ceiling(serve_repo_with(fresh_db(&url).await, daily_only()).await).await;
    items_have_a_ceiling(serve_repo_with(fresh_db(&url).await, few_items()).await).await;
    usage_is_counted_on(fresh_db(&url).await).await;
    device_tombstones_have_a_ceiling_on(fresh_db(&url).await).await;
    a_full_account_still_changes_its_folder_list_on(fresh_db(&url).await).await;
    counters_match_a_recount(&url).await;
    deleting_a_doc_on_db(&url).await;
    closing_is_refused_the_second_time(&url).await;
    deleting_leaves_only_a_closed_id(&url).await;
    one_server_process_per_database(&url).await;
    a_claim_that_fails_halfway_lets_go_of_the_lock(&url).await;
    an_unclaimed_server_does_not_write(&url).await;
    a_server_whose_claim_was_lost_cannot_write(&url).await;
    a_migration_fences_the_previous_version(&url).await;
    a_server_started_mid_restore_migrates_the_restored_database(&url).await;
    a_claim_migrates_what_a_restore_brought_back(&url).await;
    a_maintenance_command_leaves_a_served_database_alone(&url).await;
    the_log_generation_marks_a_restore_on_db(&url).await;
    // What an emptying gave back matches a count made from scratch.
    let emptied = orphans_are_emptied_on(fresh_db(&url).await).await;
    emptied.recount_usage_for_tests().await.unwrap();
    assert_eq!(
        emptied
            .usage(qn_sync_proto::Fixed([0xa1; 16]))
            .await
            .unwrap(),
        (60, 6)
    );
    an_emptying_is_told_and_the_upload_goes_again(
        serve_repo_with(fresh_db(&url).await, reaping_fast()).await,
    )
    .await;
}

/// CodeRabbit on PR 91: a server of the new version that starts while one
/// of the previous version still writes runs its migrations first. Each
/// migration raises the writer generation, so the old server's writes
/// fail from then on, and none can slip past the protocol 12 count of
/// what each account keeps (which would leave the counters low).
async fn a_migration_fences_the_previous_version(url: &str) {
    drop(fresh_db(url).await);
    let old = PgRepo::connect(url).await.expect("connect");
    let claim = old
        .claim_sole_writer()
        .await
        .expect("the old server's claim");
    let account = |b: u8| qn_sync_proto::Fixed([b; 16]);
    let device = |b: u8| qn_sync_proto::Fixed([b; 32]);
    assert!(
        old.register_device(account(0xc1), [1; 64], device(0xf1), [2; 64])
            .await
            .expect("the old server writes")
    );
    // The database as the previous version left it.
    old.execute_for_tests(ONE_STEP_BACK)
        .await
        .expect("go back one step");
    let new = PgRepo::connect(url)
        .await
        .expect("the new version migrates");
    let fenced = old
        .register_device(account(0xc2), [3; 64], device(0xf2), [4; 64])
        .await
        .expect_err("the old server no longer writes");
    assert!(fenced.to_string().contains("took over"), "{fenced}");
    assert!(
        !new.account_exists(account(0xc2)).await.unwrap(),
        "nothing it tried was kept"
    );
    drop(claim);
}

/// Codex on PR 169: `apagar-contas` run while a server still serves a
/// restored copy of an older schema refuses before migrating. Migrating
/// first would raise the writer generation and fence the live server out
/// of its own database. Once the server is gone, the command migrates the
/// copy itself, under its claim.
async fn a_maintenance_command_leaves_a_served_database_alone(url: &str) {
    drop(fresh_db(url).await);
    let server = PgRepo::connect(url).await.expect("connect");
    let claim = server
        .claim_sole_writer()
        .await
        .expect("the server's claim");
    let account = |b: u8| qn_sync_proto::Fixed([b; 16]);
    let device = |b: u8| qn_sync_proto::Fixed([b; 32]);
    server
        .execute_for_tests(ONE_STEP_BACK)
        .await
        .expect("go back one step");
    let refused = match PgRepo::connect_for_maintenance(url).await {
        Ok(_) => panic!("the command ran beside a live server"),
        Err(e) => e,
    };
    assert!(refused.to_string().contains("already uses"), "{refused}");
    assert!(
        server
            .register_device(account(0xe1), [1; 64], device(0xe2), [2; 64])
            .await
            .expect("the server still writes"),
    );
    assert!(
        server.execute_for_tests(LAST_STEP_IS_IN).await.is_err(),
        "the command migrated nothing"
    );
    drop(claim);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let (command, _writer) = once_freed(deadline, || PgRepo::connect_for_maintenance(url)).await;
    command
        .execute_for_tests(LAST_STEP_IS_IN)
        .await
        .expect("the command brought the copy up to date");
    assert_eq!(
        command
            .delete_account(account(0xe1))
            .await
            .unwrap()
            .map(|d| d.closed.devices),
        Some(vec![device(0xe2)])
    );
}

/// Takes the database back to the previous version's schema: without the
/// protocol 14 step (the log's generation), which is the last one, as a
/// copy made before it restores it.
const ONE_STEP_BACK: &str = "DROP TABLE qn_log_generation;
     UPDATE qn_schema SET version = version - 1";

/// Fails unless the last step's table is there again.
const LAST_STEP_IS_IN: &str = "SELECT value FROM qn_log_generation LIMIT 0";

/// The schema lock's key ("QNMIGR"), as the server and restore.sh take it.
/// A test of the server's own pins restore.sh to it; here, a key that no
/// longer matched would let the server start without waiting.
const SCHEMA_LOCK: i64 = 0x514E_4D49_4752;

/// The schema version a database has now, read on its own connection.
async fn schema_version(url: &str) -> i64 {
    let (c, conn) = tokio_postgres::connect(url, tokio_postgres::NoTls)
        .await
        .expect("connect to read the version");
    tokio::spawn(conn);
    c.query_one("SELECT version FROM qn_schema", &[])
        .await
        .expect("read the version")
        .get(0)
}

/// CodeRabbit on PR 100: a server that starts while a restore is under way
/// waits for it, then migrates the database the restore left. Reading the
/// version of the database being replaced, it would skip the steps an older
/// copy still needs, and serve without them.
async fn a_server_started_mid_restore_migrates_the_restored_database(url: &str) {
    drop(fresh_db(url).await);
    let current = schema_version(url).await;
    let (mut restore, conn) = tokio_postgres::connect(url, tokio_postgres::NoTls)
        .await
        .expect("connect as the restore");
    tokio::spawn(conn);
    // As restore.sh: the schema lock for the whole transaction, then an
    // older copy in place of what was there.
    let t = restore.transaction().await.expect("begin the restore");
    t.execute("SELECT pg_advisory_xact_lock($1)", &[&SCHEMA_LOCK])
        .await
        .expect("take the schema lock");
    t.batch_execute(ONE_STEP_BACK)
        .await
        .expect("restore an older copy");
    let address = url.to_owned();
    let starting = tokio::spawn(async move { PgRepo::connect(&address).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !starting.is_finished(),
        "the server must wait for the restore to end"
    );
    t.commit().await.expect("the restore ends");
    let started = starting
        .await
        .expect("the start ran")
        .expect("the server migrates the restored database");
    assert_eq!(schema_version(url).await, current, "every step is back");
    started
        .execute_for_tests(LAST_STEP_IS_IN)
        .await
        .expect("the last step is back");
}

/// A restore that ran between a server's migrations and its claim (the
/// moment it takes the database) can bring back an older copy too: the
/// claim migrates it before the server serves.
async fn a_claim_migrates_what_a_restore_brought_back(url: &str) {
    drop(fresh_db(url).await);
    let current = schema_version(url).await;
    let repo = PgRepo::connect(url).await.expect("connect");
    repo.execute_for_tests(ONE_STEP_BACK)
        .await
        .expect("a restore of an older copy");
    let claim = repo
        .claim_sole_writer()
        .await
        .expect("the claim migrates and holds");
    assert_eq!(schema_version(url).await, current, "every step is back");
    repo.execute_for_tests(LAST_STEP_IS_IN)
        .await
        .expect("the last step is back");
    drop(claim);
}

/// The database drops the session that holds the first server's claim
/// while the process lives on; a second server then claims the database.
/// From then on the first server's writes fail, so the two never write
/// side by side with checks kept in separate memories.
async fn a_server_whose_claim_was_lost_cannot_write(url: &str) {
    let first = PgRepo::connect(url).await.expect("connect");
    let second = PgRepo::connect(url).await.expect("connect again");
    let admin = PgRepo::connect(url).await.expect("connect a third time");
    let account = |b: u8| qn_sync_proto::Fixed([b; 16]);
    let device = |b: u8| qn_sync_proto::Fixed([b; 32]);
    let claim = first.claim_sole_writer().await.expect("the first claim");
    assert!(
        first
            .register_device(account(0xa1), [1; 64], device(0xd1), [2; 64])
            .await
            .expect("the claim holder writes")
    );
    admin
        .terminate_session_for_tests(claim.session_for_tests())
        .await
        .expect("end the claim's session");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !claim.lost() {
        assert!(std::time::Instant::now() < deadline, "the loss went unseen");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let _taken = once_freed(deadline, || second.claim_sole_writer()).await;
    let fenced = first
        .register_device(account(0xa2), [3; 64], device(0xd2), [4; 64])
        .await
        .expect_err("the first server no longer writes");
    assert!(fenced.to_string().contains("took over"), "{fenced}");
    let fenced = first
        .create_doc(
            qn_sync_proto::Fixed([0xc1; 16]),
            account(0xa1),
            qn_sync_proto::SubIntent::Plain,
        )
        .await
        .expect_err("no write of any kind");
    assert!(fenced.to_string().contains("took over"), "{fenced}");
    assert!(
        !first.account_exists(account(0xa2)).await.unwrap(),
        "nothing it tried was kept"
    );
    assert!(
        second
            .register_device(account(0xa2), [3; 64], device(0xd2), [4; 64])
            .await
            .expect("the new holder writes")
    );
}

/// A second server pointed at a database another one already serves does
/// not start: its checks would run against its own memory. When the first
/// one goes, the database is free again.
/// A server that never claimed the database (embedded through `app`
/// without `claim_sole_writer`) must not write beside one that did: its
/// key-version cache and turns live in another memory.
async fn an_unclaimed_server_does_not_write(url: &str) {
    let claimed = PgRepo::connect(url).await.expect("connect");
    let unclaimed = PgRepo::connect(url).await.expect("connect again");
    let account = |b: u8| qn_sync_proto::Fixed([b; 16]);
    let device = |b: u8| qn_sync_proto::Fixed([b; 32]);
    let refused = unclaimed
        .register_device(account(0xb1), [1; 64], device(0xe1), [2; 64])
        .await
        .expect_err("a write before any claim");
    assert!(refused.to_string().contains("has not claimed"), "{refused}");
    let claim = claimed.claim_sole_writer().await.expect("the claim");
    let refused = unclaimed
        .register_device(account(0xb2), [1; 64], device(0xe2), [2; 64])
        .await
        .expect_err("a write beside the claimed server");
    assert!(refused.to_string().contains("has not claimed"), "{refused}");
    assert!(
        claimed
            .register_device(account(0xb3), [1; 64], device(0xe3), [2; 64])
            .await
            .expect("the claimed server writes")
    );
    let stored = claimed.stored_bytes().await.expect("read every table");
    for b in [0xb1u8, 0xb2] {
        assert!(
            !stored.iter().any(|v| v.as_slice() == [b; 16]),
            "an unclaimed write was stored"
        );
    }
    drop(claim);
}

/// A claim that takes the lock and then fails must not leave the lock held
/// by a pooled connection: the next server would be refused as if another
/// one were running.
async fn a_claim_that_fails_halfway_lets_go_of_the_lock(url: &str) {
    let first = PgRepo::connect(url).await.expect("connect");
    let second = PgRepo::connect(url).await.expect("connect again");
    first
        .execute_for_tests("ALTER TABLE qn_writer RENAME TO qn_writer_away")
        .await
        .expect("move the table away");
    let failed = first
        .claim_sole_writer()
        .await
        .err()
        .expect("a failed claim");
    assert!(
        !failed
            .to_string()
            .contains("one server process per database"),
        "{failed}"
    );
    first
        .execute_for_tests("ALTER TABLE qn_writer_away RENAME TO qn_writer")
        .await
        .expect("put the table back");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let claim = loop {
        match second.claim_sole_writer().await {
            Ok(claim) => break claim,
            Err(e) => {
                assert!(std::time::Instant::now() < deadline, "still held: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
    };
    drop(claim);
}

async fn one_server_process_per_database(url: &str) {
    let first = PgRepo::connect(url).await.expect("connect");
    let second = PgRepo::connect(url).await.expect("connect again");
    let claim = first.claim_sole_writer().await.expect("the first claim");
    let refused = second
        .claim_sole_writer()
        .await
        .err()
        .expect("a second claim");
    assert!(
        refused
            .to_string()
            .contains("one server process per database"),
        "{refused}"
    );
    drop(claim);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    drop(once_freed(deadline, || second.claim_sole_writer()).await);
}

/// What `attempt` gives once the database has let go of a claim: the lock
/// goes with the claim's session, which the database closes a moment
/// after the claim is dropped (or its session ended). Fails past
/// `deadline`.
async fn once_freed<T, E: std::fmt::Display, F: std::future::Future<Output = Result<T, E>>>(
    deadline: std::time::Instant,
    mut attempt: impl FnMut() -> F,
) -> T {
    loop {
        match attempt().await {
            Ok(v) => return v,
            Err(e) => {
                assert!(std::time::Instant::now() < deadline, "never freed: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
    }
}

// ------------------------------------------------------------ rate limits

async fn serve_with(options: qn_sync_server::Options) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let router = qn_sync_server::app_with(MemRepo::default(), NAME, options);
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    addr
}

fn limits(f: impl FnOnce(&mut qn_sync_server::Limits)) -> qn_sync_server::Options {
    let mut l = qn_sync_server::Limits::default();
    f(&mut l);
    qn_sync_server::Options {
        limits: l,
        ..Default::default()
    }
}

/// HTTP status of a handshake that the server refused, or None if it opened.
async fn refused(addr: SocketAddr) -> Option<u16> {
    match tokio_tungstenite::connect_async(format!("ws://{addr}/v1/sync")).await {
        Ok(_) => None,
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => Some(r.status().as_u16()),
        Err(e) => panic!("unexpected error: {e}"),
    }
}

#[tokio::test]
async fn forged_logins_lock_the_address_out() {
    let addr = serve_with(limits(|l| {
        l.failed_logins = qn_sync_server::Rate::per_minute(2);
    }))
    .await;
    let user = User::new();
    let dev = user.device();
    for _ in 0..2 {
        let (mut c, nonce) = Client::connect(addr).await;
        c.send_auth(&user, &dev, &nonce, Some([9u8; 64])).await;
        assert!(matches!(
            c.recv().await,
            ServerMsg::Error {
                code: ErrorCode::AuthFailed,
                ..
            }
        ));
        assert!(c.closed().await);
    }
    // Locked out: not even the right signature gets a connection now.
    assert_eq!(refused(addr).await, Some(429));
}

#[tokio::test]
async fn connections_per_address_are_capped() {
    let addr = serve_with(limits(|l| {
        l.connections = qn_sync_server::Rate::per_minute(2);
    }))
    .await;
    let _a = Client::connect(addr).await;
    let _b = Client::connect(addr).await;
    assert_eq!(refused(addr).await, Some(429));
}

#[tokio::test]
async fn new_accounts_per_address_are_capped_but_old_ones_still_log_in() {
    let addr = serve_with(limits(|l| {
        l.new_accounts = qn_sync_server::Rate::per_minute(1);
    }))
    .await;
    let first = User::new();
    let dev = first.device();
    drop(Client::login(addr, &first, &dev).await);

    let second = User::new();
    let (mut c, nonce) = Client::connect(addr).await;
    c.send_auth(&second, &second.device(), &nonce, None).await;
    match c.recv().await {
        ServerMsg::Error {
            code: ErrorCode::Forbidden,
            message,
            ..
        } => assert!(message.contains("too many new accounts"), "{message}"),
        other => panic!("expected the limit, got {other:?}"),
    }
    // The account that already exists is not affected.
    drop(Client::login(addr, &first, &dev).await);
}

#[tokio::test]
async fn header_lookups_are_capped_across_connections() {
    let addr = serve_with(limits(|l| {
        l.header_fetches = qn_sync_server::Rate::per_minute(2);
    }))
    .await;
    for _ in 0..2 {
        let (mut c, _) = Client::connect(addr).await;
        c.send(ClientMsg::FetchHeader {
            lookup: Fixed([1; 32]),
        })
        .await;
        assert_eq!(c.recv().await, ServerMsg::Header { blob: None });
    }
    let (mut c, _) = Client::connect(addr).await;
    c.send(ClientMsg::FetchHeader {
        lookup: Fixed([1; 32]),
    })
    .await;
    assert!(matches!(
        c.recv().await,
        ServerMsg::Error {
            code: ErrorCode::Forbidden,
            ..
        }
    ));
}

#[tokio::test]
async fn a_configured_address_header_must_be_present() {
    let addr = serve_with(qn_sync_server::Options {
        client_ip_header: Some("X-Real-IP".into()),
        ..Default::default()
    })
    .await;
    assert_eq!(refused(addr).await, Some(403));

    // With the header, the address it names is the one that counts.
    let mut req = tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(
        format!("ws://{addr}/v1/sync"),
    )
    .unwrap();
    req.headers_mut()
        .insert("x-real-ip", "203.0.113.7".parse().unwrap());
    assert!(tokio_tungstenite::connect_async(req).await.is_ok());
}

#[tokio::test]
async fn only_the_last_address_field_counts() {
    // A client that sends its own X-Forwarded-For field, before the one the
    // proxy adds, must not pick the address the limits see.
    let mut options = limits(|l| {
        l.connections = qn_sync_server::Rate::per_minute(1);
    });
    options.client_ip_header = Some("X-Forwarded-For".into());
    let addr = serve_with(options).await;
    let connect = |forged: &'static str| {
        let mut req =
            tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(
                format!("ws://{addr}/v1/sync"),
            )
            .unwrap();
        let h = req.headers_mut();
        h.append("x-forwarded-for", forged.parse().unwrap());
        h.append("x-forwarded-for", "203.0.113.7".parse().unwrap());
        tokio_tungstenite::connect_async(req)
    };
    let _first = connect("198.51.100.1").await.unwrap();
    match connect("198.51.100.2").await {
        Err(tokio_tungstenite::tungstenite::Error::Http(r)) => {
            assert_eq!(r.status().as_u16(), 429)
        }
        other => panic!("expected the limit, got {:?}", other.map(|_| ())),
    }
}

/// The repository closes an account once: the second call finds it closed
/// and changes nothing.
async fn closing_is_refused_the_second_time_on<R: Repo>(repo: R) {
    let account = qn_sync_proto::Fixed([0xc7; 16]);
    let device = qn_sync_proto::Fixed([0xe7; 32]);
    let doc = qn_sync_proto::Fixed([0xf7; 16]);
    assert!(
        repo.register_device(account, [1; 64], device, [2; 64])
            .await
            .unwrap()
    );
    repo.create_doc(doc, account, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    repo.put_kem_card(account, b"card".to_vec(), None)
        .await
        .unwrap();
    assert_eq!(
        repo.kem_card(account).await.unwrap(),
        Some(b"card".to_vec())
    );
    assert!(!repo.is_closed(account).await.unwrap());
    let first = repo.close_account(account).await.unwrap().expect("closed");
    assert_eq!(first.devices, vec![device]);
    assert_eq!(first.docs, vec![(doc, vec![])]);
    // A document of the closed account is neither made again nor written.
    assert!(matches!(
        repo.create_doc(doc, account, qn_sync_proto::SubIntent::Plain)
            .await,
        Err(qn_sync_server::RepoError::Closed)
    ));
    assert!(repo.owned_docs(account).await.unwrap().is_empty());
    assert!(
        repo.append(
            doc,
            device,
            qn_sync_proto::Fixed([1; 16]),
            vec![1],
            ItemKind::Data,
            None
        )
        .await
        .is_err()
    );
    assert!(repo.is_closed(account).await.unwrap());
    // Its key card is gone and no new one is stored.
    assert_eq!(repo.kem_card(account).await.unwrap(), None);
    assert!(matches!(
        repo.put_kem_card(account, b"again".to_vec(), None).await,
        Err(qn_sync_server::RepoError::Closed)
    ));
    // Nor is a key pinned on it.
    repo.pin_dsa_key(account, vec![3; 8]).await.unwrap();
    assert_eq!(repo.dsa_key(account).await.unwrap(), None);
    assert_eq!(repo.close_account(account).await.unwrap(), None);
    assert!(matches!(
        repo.register_device(account, [1; 64], device, [2; 64])
            .await,
        Err(qn_sync_server::RepoError::Closed)
    ));
}

/// Deleting an account through the repository leaves only its id,
/// closed: its identity, card and pinned key, devices and the envelopes it
/// sent are gone, nothing logs in as it again (not even with another
/// identity under the same id), and neither a second deletion nor a close
/// finds it open. What others sent it, and its documents, go as on a close.
async fn deleting_leaves_only_a_closed_id_on<R: Repo>(repo: &R) {
    use qn_sync_server::{EnvelopeCaps, RepoError};
    let account = qn_sync_proto::Fixed([0xd1; 16]);
    let device = qn_sync_proto::Fixed([0xd2; 32]);
    let other = qn_sync_proto::Fixed([0xd3; 16]);
    let doc = qn_sync_proto::Fixed([0xd4; 16]);
    let caps = EnvelopeCaps {
        inbox: 10,
        sent_bytes: 10_000,
    };
    for (a, d) in [(account, device), (other, qn_sync_proto::Fixed([0xd5; 32]))] {
        assert!(repo.register_device(a, [1; 64], d, [2; 64]).await.unwrap());
    }
    repo.create_doc(doc, account, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    repo.put_kem_card(account, b"card".to_vec(), Some(vec![4; 8]))
        .await
        .unwrap();
    repo.push_envelope(other, account, b"sent".to_vec(), None, caps)
        .await
        .unwrap();
    repo.push_envelope(account, other, b"got".to_vec(), None, caps)
        .await
        .unwrap();
    // An envelope another account sent elsewhere stays.
    repo.push_envelope(other, other, b"own".to_vec(), None, caps)
        .await
        .unwrap();

    let gone = repo
        .delete_account(account)
        .await
        .unwrap()
        .expect("deleted");
    assert_eq!(gone.closed.devices, vec![device]);
    assert_eq!(gone.closed.docs, vec![(doc, vec![])]);
    assert_eq!(gone.envelopes, 1);

    assert!(repo.is_closed(account).await.unwrap());
    assert!(repo.account_exists(account).await.unwrap());
    assert_eq!(repo.identity(account).await.unwrap(), None);
    assert_eq!(repo.kem_card(account).await.unwrap(), None);
    assert_eq!(repo.dsa_key(account).await.unwrap(), None);
    assert!(repo.devices(account).await.unwrap().is_empty());
    assert_eq!(repo.usage(account).await.unwrap(), (0, 0));
    assert!(repo.owned_docs(account).await.unwrap().is_empty());
    let left: Vec<Vec<u8>> = repo
        .envelopes(other)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.payload)
        .collect();
    assert_eq!(left, vec![b"own".to_vec()]);
    for identity in [[1; 64], [7; 64]] {
        for d in [device, qn_sync_proto::Fixed([0xd6; 32])] {
            assert!(matches!(
                repo.register_device(account, identity, d, [2; 64]).await,
                Err(RepoError::Closed)
            ));
        }
    }
    assert!(repo.devices(account).await.unwrap().is_empty());
    // A device of the account still logged in, writing just after, puts
    // nothing back (Codex on PR 169).
    let lookup = qn_sync_proto::Fixed([0xd7; 32]);
    assert!(matches!(
        repo.put_header(account, lookup, b"header".to_vec(), 9)
            .await,
        Err(RepoError::Closed)
    ));
    assert_eq!(repo.header(lookup).await.unwrap(), None);
    assert!(matches!(
        repo.push_envelope(other, account, b"late".to_vec(), None, caps)
            .await,
        Err(RepoError::Closed)
    ));
    assert!(matches!(
        repo.revoke_device(account, qn_sync_proto::Fixed([0xd8; 32]), [3; 64])
            .await,
        Err(RepoError::Closed)
    ));
    assert!(repo.devices(account).await.unwrap().is_empty());
    assert!(repo.envelopes(other).await.unwrap().len() == 1);
    assert_eq!(repo.delete_account(account).await.unwrap(), None);
    assert_eq!(repo.close_account(account).await.unwrap(), None);
    // The other account is untouched.
    assert!(!repo.is_closed(other).await.unwrap());
    assert_eq!(repo.identity(other).await.unwrap(), Some([1; 64]));

    // `apagar-contas` on a restored backup (Codex on PR 169): an id the
    // copy never saw is kept closed, so a device of it cannot make it
    // again; an account the copy has closed loses what a close keeps.
    let unseen = qn_sync_proto::Fixed([0xda; 16]);
    assert_eq!(
        repo.delete_account(unseen).await.unwrap(),
        Some(qn_sync_server::DeletedAccount::default())
    );
    assert!(repo.is_closed(unseen).await.unwrap());
    assert!(matches!(
        repo.register_device(unseen, [5; 64], qn_sync_proto::Fixed([0xdb; 32]), [2; 64])
            .await,
        Err(RepoError::Closed)
    ));
    assert_eq!(repo.delete_account(unseen).await.unwrap(), None);
    let closed_before = qn_sync_proto::Fixed([0xdc; 16]);
    let its_device = qn_sync_proto::Fixed([0xdd; 32]);
    assert!(
        repo.register_device(closed_before, [6; 64], its_device, [2; 64])
            .await
            .unwrap()
    );
    repo.push_envelope(other, closed_before, b"before".to_vec(), None, caps)
        .await
        .unwrap();
    assert!(repo.close_account(closed_before).await.unwrap().is_some());
    let gone = repo
        .delete_account(closed_before)
        .await
        .unwrap()
        .expect("a closed account is deleted too");
    assert_eq!(
        gone.closed,
        qn_sync_server::ClosedAccount {
            devices: vec![its_device],
            docs: vec![],
        }
    );
    assert_eq!(gone.envelopes, 1);
    assert_eq!(repo.identity(closed_before).await.unwrap(), None);
    assert!(repo.devices(closed_before).await.unwrap().is_empty());
    assert!(repo.is_closed(closed_before).await.unwrap());
    assert_eq!(repo.delete_account(closed_before).await.unwrap(), None);
}

#[tokio::test]
async fn deleting_leaves_only_a_closed_id_in_memory() {
    deleting_leaves_only_a_closed_id_on(&MemRepo::new()).await;
}

async fn deleting_leaves_only_a_closed_id(url: &str) {
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests().await.expect("reset");
    deleting_leaves_only_a_closed_id_on(&repo).await;
    // A copy restored from before closed accounts turned headers away can
    // hold one for an account closed since: its deletion takes it too
    // (CodeRabbit on PR 169).
    let account = qn_sync_proto::Fixed([0xe4; 16]);
    let lookup = qn_sync_proto::Fixed([0xe5; 32]);
    assert!(
        repo.register_device(account, [8; 64], qn_sync_proto::Fixed([0xe6; 32]), [2; 64])
            .await
            .unwrap()
    );
    assert!(repo.close_account(account).await.unwrap().is_some());
    repo.execute_for_tests(&format!(
        "INSERT INTO qn_headers (lookup, account, blob, updated_at, generation) \
         VALUES ('\\x{}', '\\x{}', '\\x00', 0, 1)",
        "e5".repeat(32),
        "e4".repeat(16)
    ))
    .await
    .expect("a header from before");
    assert!(repo.header(lookup).await.unwrap().is_some());
    assert!(repo.delete_account(account).await.unwrap().is_some());
    assert_eq!(repo.header(lookup).await.unwrap(), None);
}

#[tokio::test]
async fn closing_is_refused_the_second_time_in_memory() {
    closing_is_refused_the_second_time_on(MemRepo::new()).await;
}

/// The repository pins an account's ML-DSA-87 key once: the first card
/// with a key pins it, a card without one or with another is refused and
/// leaves the stored card as it was, and pinning again changes nothing.
async fn the_ml_dsa_key_is_pinned_once_on<R: Repo>(repo: R) {
    use qn_sync_server::RepoError;
    let account = qn_sync_proto::Fixed([0xc8; 16]);
    let device = qn_sync_proto::Fixed([0xe8; 32]);
    assert!(
        repo.register_device(account, [1; 64], device, [2; 64])
            .await
            .unwrap()
    );
    repo.put_kem_card(account, b"classic".to_vec(), None)
        .await
        .unwrap();
    assert_eq!(repo.dsa_key(account).await.unwrap(), None);
    repo.put_kem_card(account, b"one".to_vec(), Some(vec![1; 8]))
        .await
        .unwrap();
    assert_eq!(repo.dsa_key(account).await.unwrap(), Some(vec![1; 8]));
    repo.put_kem_card(account, b"one again".to_vec(), Some(vec![1; 8]))
        .await
        .unwrap();
    for dsa in [None, Some(vec![2; 8])] {
        assert!(matches!(
            repo.put_kem_card(account, b"other".to_vec(), dsa).await,
            Err(RepoError::Conflict(qn_sync_proto::DSA_KEY_PINNED))
        ));
    }
    assert_eq!(
        repo.kem_card(account).await.unwrap(),
        Some(b"one again".to_vec())
    );
    repo.pin_dsa_key(account, vec![2; 8]).await.unwrap();
    assert_eq!(repo.dsa_key(account).await.unwrap(), Some(vec![1; 8]));
    // Closing the account takes the pinned key with the card, and nothing
    // pins it again.
    repo.close_account(account).await.unwrap().expect("closed");
    assert_eq!(repo.dsa_key(account).await.unwrap(), None);
    repo.pin_dsa_key(account, vec![2; 8]).await.unwrap();
    assert_eq!(repo.dsa_key(account).await.unwrap(), None);
    assert!(matches!(
        repo.put_kem_card(account, b"after".to_vec(), Some(vec![2; 8]))
            .await,
        Err(RepoError::Closed)
    ));
}

#[tokio::test]
async fn the_ml_dsa_key_is_pinned_once_in_memory() {
    the_ml_dsa_key_is_pinned_once_on(MemRepo::new()).await;
}

async fn the_ml_dsa_key_is_pinned_once(url: &str) {
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests().await.expect("reset");
    the_ml_dsa_key_is_pinned_once_on(repo).await;
}

async fn closing_is_refused_the_second_time(url: &str) {
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests().await.expect("reset");
    closing_is_refused_the_second_time_on(repo).await;
}

// ---------------------------------------------------------------- quotas

/// A fresh database repository for one scenario (it is emptied first).
async fn fresh_db(url: &str) -> PgRepo {
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database")
        .writing_without_claim_for_tests();
    repo.reset_for_tests().await.expect("reset");
    repo
}

/// Serves `repo` with these options on a free local port.
async fn serve_repo_with<R: Repo>(repo: R, options: qn_sync_server::Options) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = qn_sync_server::app_with(repo, NAME, options);
    let service = router.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    addr
}

/// Options with these ceilings and every other setting at its default.
fn with_quotas(q: qn_sync_server::Quotas) -> qn_sync_server::Options {
    qn_sync_server::Options {
        quotas: q,
        ..Default::default()
    }
}

/// Room for two large items: 200 KB, a 10 KB grace for small ones, 20 KB
/// more for small items in the account index, and no day or item limit in
/// the way.
fn tiny_quotas() -> qn_sync_server::Options {
    with_quotas(qn_sync_server::Quotas {
        stored: 200_000,
        stored_grace: 10_000,
        items: 1_000,
        items_grace: 10,
        daily: u64::MAX / 4,
        daily_grace: 0,
        manifest_grace: 20_000,
        manifest_items_grace: 10,
    })
}

/// Only the day is tight: 150 KB, with a 1 KB grace for small items.
fn daily_only() -> qn_sync_server::Options {
    with_quotas(qn_sync_server::Quotas {
        daily: 150_000,
        daily_grace: 1_000,
        ..Default::default()
    })
}

/// Only the item count is tight: three items, one more for small ones.
fn few_items() -> qn_sync_server::Options {
    with_quotas(qn_sync_server::Quotas {
        items: 3,
        items_grace: 1,
        ..Default::default()
    })
}

/// A push of `data` as update `n`, and the answer.
async fn push_bytes(c: &mut Client, doc: DocId, n: u8, data: Vec<u8>) -> ServerMsg {
    c.push(doc, n, &data).await
}

/// What the server says the account keeps: (stored, items, sent today).
async fn usage(c: &mut Client) -> (u64, u64, u64) {
    c.send(ClientMsg::Usage).await;
    match c.recv().await {
        ServerMsg::Usage(u) => (u.stored, u.items, u.sent_today),
        other => panic!("expected usage, got {other:?}"),
    }
}

/// The server's word that `doc` is deleted, with the owner's `receipt`.
fn deleted(doc: DocId, receipt: Option<&ByteBuf>) -> ServerMsg {
    ServerMsg::Deleted {
        doc,
        receipt: receipt.cloned(),
    }
}

/// The refusal for update `n` of `doc` for passing `limit`.
fn over(doc: DocId, n: u8, limit: QuotaLimit) -> ServerMsg {
    ServerMsg::OverQuota {
        doc,
        update: Fixed([n; 16]),
        limit,
    }
}

/// Storage ceilings (phase 14, deliverable 1): a large item that would
/// pass the ceiling is refused and leaves nothing behind; a small one may
/// use the grace, so a full account can still change its folder list and
/// delete notes; a retry of a stored item is acknowledged, not refused;
/// key epochs always go in; a fold that frees space and deleting a note
/// both give the space back. A refusal is not a strike: the connection
/// stays open after more refusals than strikes allow.
async fn quotas_hold(addr: SocketAddr) {
    const BIG: usize = 100_000;
    let alice = User::new();
    let (doc, sub) = alice.doc("full");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub).await;
    assert_eq!(usage(&mut a).await, (0, 0, 0));

    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 1, vec![1; BIG]).await),
        (1, false)
    );
    assert_eq!(
        push_bytes(&mut a, doc, 2, vec![2; BIG + 1]).await,
        over(doc, 2, QuotaLimit::Storage)
    );
    assert_eq!(
        usage(&mut a).await.0,
        BIG as u64,
        "nothing kept from the refusal"
    );
    // Exactly up to the ceiling is fine.
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 3, vec![3; BIG]).await),
        (2, false)
    );
    // Past it, a small item still fits in the grace, until that runs out.
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 4, vec![4; 6_000]).await),
        (3, false)
    );
    assert_eq!(
        push_bytes(&mut a, doc, 5, vec![5; 6_000]).await,
        over(doc, 5, QuotaLimit::Storage)
    );
    // Refusals are not strikes.
    for _ in 0..8 {
        assert_eq!(
            push_bytes(&mut a, doc, 5, vec![5; 6_000]).await,
            over(doc, 5, QuotaLimit::Storage)
        );
    }
    // A retry of what is stored gets its Ack back, even when full.
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 1, vec![1; BIG]).await),
        (1, true)
    );
    // A key epoch always goes in (taking a member out must not wait for
    // space), and is counted.
    assert_eq!(ack_seq(a.push_epoch(doc, 6, 2).await), (4, false));
    let (stored, items, _) = usage(&mut a).await;
    assert_eq!(items, 4);
    assert!(stored > 2 * BIG as u64 + 6_000);

    // A fold that keeps less than it takes out frees the space.
    a.send(ClientMsg::Compact {
        doc,
        covers: 4,
        update: Fixed([7; 16]),
        data: ByteBuf::from(sealed(2, b"base")),
    })
    .await;
    assert_eq!(a.recv().await, ServerMsg::Compacted { doc, seq: 5 });
    let (after, items, _) = usage(&mut a).await;
    assert_eq!(items, 2, "the epoch and the base");
    assert!(after < 1_000, "{after}");
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 8, sealed(2, &[8; BIG])).await),
        (6, false)
    );
    // A fold that would grow past the ceiling is turned back as over the
    // ceiling (so the app keeps it owed and tries again once there is
    // room), without a strike, and the log stays as it was.
    let big_base = sealed(2, &vec![9; 150_000]);
    for _ in 0..6 {
        a.send(ClientMsg::Compact {
            doc,
            covers: 5,
            update: Fixed([9; 16]),
            data: ByteBuf::from(big_base.clone()),
        })
        .await;
        assert_eq!(a.recv().await, over(doc, 9, QuotaLimit::Storage));
    }

    // Deleting the note gives everything back.
    a.send(ClientMsg::DeleteDoc { doc, receipt: None }).await;
    // Only the direct reply: the session that asked does not also hear of
    // it through its subscription.
    assert_eq!(a.recv().await, deleted(doc, None));
    let (stored, items, sent) = usage(&mut a).await;
    assert_eq!((stored, items), (0, 0));
    // Refused pushes and folds were not counted as sent; what went in was.
    let epoch = r#"{"note_id":"n","version":2,"envelopes":[]}"#.len();
    assert_eq!(sent, (2 * BIG + 6_000 + epoch + 8 + BIG + 4) as u64);
}

/// A full account can still change its account index (the folder list
/// and the list of notes), so deleting a note never waits for space: small
/// items there get extra room past the usual grace, large ones do not, and
/// the extra room has an end too.
async fn the_account_index_has_room(addr: SocketAddr) {
    const BIG: usize = 100_000;
    let alice = User::new();
    let (doc, sub) = alice.doc("full");
    let index = doc_id(&alice.account(), &MANIFEST_SALT);
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub).await;
    a.subscribe(Sub {
        doc: index,
        salt: Some(MANIFEST_SALT),
        since: 0,
        intent: qn_sync_proto::SubIntent::Plain,
    })
    .await;
    for n in 1..=2 {
        assert_eq!(
            ack_seq(push_bytes(&mut a, doc, n, vec![n; BIG]).await),
            (u64::from(n), false)
        );
    }
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 3, vec![3; 8_000]).await),
        (3, false)
    );
    // The note is full, grace included.
    assert_eq!(
        push_bytes(&mut a, doc, 4, vec![4; 8_000]).await,
        over(doc, 4, QuotaLimit::Storage)
    );
    // The index still takes small items, past the grace…
    for n in 5..=6 {
        assert_eq!(
            ack_seq(push_bytes(&mut a, index, n, vec![n; 8_000]).await),
            (u64::from(n - 4), false)
        );
    }
    // …but not a large one,
    assert_eq!(
        push_bytes(&mut a, index, 7, vec![7; BIG]).await,
        over(index, 7, QuotaLimit::Storage)
    );
    // and its extra room runs out as well.
    assert_eq!(
        push_bytes(&mut a, index, 8, vec![8; 8_000]).await,
        over(index, 8, QuotaLimit::Storage)
    );
}

/// The day's ceiling counts what the writer sent; a retry of a stored item
/// is not new traffic, and a small item still gets the grace.
async fn the_day_has_a_ceiling(addr: SocketAddr) {
    let alice = User::new();
    let (doc, sub) = alice.doc("day");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub).await;
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 1, vec![1; 100_000]).await),
        (1, false)
    );
    assert_eq!(
        push_bytes(&mut a, doc, 2, vec![2; 70_000]).await,
        over(doc, 2, QuotaLimit::Daily)
    );
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 1, vec![1; 100_000]).await),
        (1, true)
    );
    // 60 KB is a small item: it may use the 1 KB grace, but no more.
    assert_eq!(
        push_bytes(&mut a, doc, 3, vec![3; 60_000]).await,
        over(doc, 3, QuotaLimit::Daily)
    );
    assert_eq!(
        ack_seq(push_bytes(&mut a, doc, 4, vec![4; 50_500]).await),
        (2, false)
    );
    assert_eq!(usage(&mut a).await.2, 150_500);
}

/// The item ceiling, with its grace for small items.
async fn items_have_a_ceiling(addr: SocketAddr) {
    let alice = User::new();
    let (doc, sub) = alice.doc("items");
    let mut a = Client::login(addr, &alice, &alice.device()).await;
    a.subscribe(sub).await;
    for n in 1..=3 {
        assert_eq!(ack_seq(a.push(doc, n, b"x").await), (u64::from(n), false));
    }
    assert_eq!(
        push_bytes(&mut a, doc, 4, vec![4; 70_000]).await,
        over(doc, 4, QuotaLimit::Items)
    );
    assert_eq!(ack_seq(a.push(doc, 5, b"x").await), (4, false));
    assert_eq!(a.push(doc, 6, b"x").await, over(doc, 6, QuotaLimit::Items));
}

/// v0.9.67: an unknown device revoked by its account becomes a tombstone,
/// until the account has [`MAX_DEVICES`] devices on record; past that the
/// revocation is refused, so signed revocations of made-up keys cannot fill
/// the database. Another account's device is never touched, and its own
/// login is refused once revoked this way.
async fn device_tombstones_have_a_ceiling_on<R: Repo>(repo: R) {
    use qn_sync_server::MAX_DEVICES;
    let alice = qn_sync_proto::Fixed([0xa1; 16]);
    let bob = qn_sync_proto::Fixed([0xb2; 16]);
    let laptop = qn_sync_proto::Fixed([0xd1; 32]);
    let bobs = qn_sync_proto::Fixed([0xd2; 32]);
    repo.register_device(alice, [1; 64], laptop, [2; 64])
        .await
        .unwrap();
    repo.register_device(bob, [3; 64], bobs, [4; 64])
        .await
        .unwrap();
    assert!(!repo.revoke_device(alice, bobs, [5; 64]).await.unwrap());
    assert!(
        repo.register_device(bob, [3; 64], bobs, [4; 64])
            .await
            .unwrap()
    );
    // The laptop is on record already: room for MAX_DEVICES - 1 more.
    for n in 1..MAX_DEVICES {
        let mut key = [0u8; 32];
        key[..8].copy_from_slice(&(n as u64).to_be_bytes());
        assert!(
            repo.revoke_device(alice, qn_sync_proto::Fixed(key), [5; 64])
                .await
                .unwrap(),
            "tombstone {n}"
        );
    }
    assert!(
        !repo
            .revoke_device(alice, qn_sync_proto::Fixed([0xee; 32]), [5; 64])
            .await
            .unwrap()
    );
    // A device already on record is still revoked past the ceiling.
    assert!(repo.revoke_device(alice, laptop, [5; 64]).await.unwrap());
    let mut first = [0u8; 32];
    first[..8].copy_from_slice(&1u64.to_be_bytes());
    assert!(
        !repo
            .register_device(alice, [1; 64], qn_sync_proto::Fixed(first), [2; 64])
            .await
            .unwrap()
    );
    let devices = repo.devices(alice).await.unwrap();
    assert_eq!(devices.len(), MAX_DEVICES);
    assert!(devices.iter().all(|d| d.revoked));
}

#[tokio::test]
async fn device_tombstones_have_a_ceiling() {
    device_tombstones_have_a_ceiling_on(MemRepo::new()).await;
}

/// The repository counts each owner's bytes and items through appends,
/// folds, deletions and closed accounts, charges a document's owner for
/// what any writer adds, lets only one of two writes at once take the last
/// room, and adds it all up for the disk alarm.
async fn usage_is_counted_on<R: Repo>(repo: R) {
    use qn_sync_server::{Ceiling, RepoError};
    let alice = qn_sync_proto::Fixed([0xa1; 16]);
    let bob = qn_sync_proto::Fixed([0xb2; 16]);
    let device = qn_sync_proto::Fixed([0xd1; 32]);
    for (who, dev) in [(alice, device), (bob, qn_sync_proto::Fixed([0xd2; 32]))] {
        repo.register_device(who, [1; 64], dev, [2; 64])
            .await
            .unwrap();
    }
    let (one, two) = (
        qn_sync_proto::Fixed([0x11; 16]),
        qn_sync_proto::Fixed([0x22; 16]),
    );
    repo.create_doc(one, alice, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    repo.create_doc(two, bob, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    let room = Some(Ceiling {
        bytes: 25,
        items: 10,
        own_log: None,
    });
    let push = |doc, n: u8, len: usize, kind| {
        repo.append(
            doc,
            device,
            qn_sync_proto::Fixed([n; 16]),
            vec![n; len],
            kind,
            room,
        )
    };
    push(one, 1, 10, ItemKind::Data).await.unwrap();
    push(one, 2, 10, ItemKind::Data).await.unwrap();
    assert!(matches!(
        push(one, 3, 10, ItemKind::Data).await,
        Err(RepoError::OverQuota(QuotaLimit::Storage))
    ));
    // Two writes at once with room for one: exactly one gets in.
    let (x, y) = tokio::join!(
        push(one, 6, 5, ItemKind::Data),
        push(one, 7, 5, ItemKind::Data)
    );
    assert_eq!(usize::from(x.is_ok()) + usize::from(y.is_ok()), 1);
    // Another account's device writing to alice's document is charged to
    // alice, the owner, and refused when she is full.
    assert!(matches!(
        repo.append(
            one,
            qn_sync_proto::Fixed([0xd2; 32]),
            qn_sync_proto::Fixed([8; 16]),
            vec![8],
            ItemKind::Data,
            room,
        )
        .await,
        Err(RepoError::OverQuota(QuotaLimit::Storage))
    ));
    push(two, 4, 7, ItemKind::Data).await.unwrap();
    assert_eq!(repo.usage(alice).await.unwrap(), (25, 3));
    assert_eq!(repo.usage(bob).await.unwrap(), (7, 1));
    assert_eq!(repo.total_stored().await.unwrap(), 32);
    // A fold of the first two items into one of 4 bytes.
    repo.compact(
        one,
        2,
        device,
        qn_sync_proto::Fixed([5; 16]),
        vec![5; 4],
        room,
    )
    .await
    .unwrap();
    assert_eq!(repo.usage(alice).await.unwrap(), (9, 2));
    assert!(matches!(
        repo.delete_doc(one, alice, Some(b"receipt")).await.unwrap(),
        qn_sync_server::Deletion::Gone
    ));
    // The owner's receipt is kept with the deleted id, for the owner only.
    assert_eq!(
        repo.deletion_receipt(one, alice).await.unwrap(),
        Some(b"receipt".to_vec())
    );
    assert_eq!(repo.deletion_receipt(one, bob).await.unwrap(), None);
    assert_eq!(repo.deletion_receipt(two, bob).await.unwrap(), None);
    assert_eq!(repo.usage(alice).await.unwrap(), (0, 0));
    assert_eq!(repo.total_stored().await.unwrap(), 7);
    // Closing an account takes what it kept off the total.
    assert!(repo.close_account(bob).await.unwrap().is_some());
    assert_eq!(repo.usage(bob).await.unwrap(), (0, 0));
    assert_eq!(repo.total_stored().await.unwrap(), 0);
    inbox_cap_holds_on(&repo).await;
}

/// The envelope caps are counted with the insert: senders racing for the
/// last places never take an inbox past its cap, a full inbox refuses the
/// next envelope until one is taken out, and one sender spreading
/// envelopes over many inboxes stops at its own cap in bytes.
async fn inbox_cap_holds_on<R: Repo>(repo: &R) {
    use qn_sync_server::{EnvelopeCaps, INBOX_FULL, RepoError, SENT_FULL};
    let carol = qn_sync_proto::Fixed([0xc3; 16]);
    let dan = qn_sync_proto::Fixed([0xd4; 16]);
    let caps = EnvelopeCaps {
        inbox: 3,
        sent_bytes: 1_000,
    };
    let send = |n: u8| repo.push_envelope(carol, dan, vec![n], None, caps);
    send(1).await.unwrap();
    // Two places left and four senders at once: exactly two get in.
    let all = futures_util::future::join_all((2..6).map(send)).await;
    assert_eq!(all.iter().filter(|r| r.is_ok()).count(), 2);
    assert!(
        all.iter()
            .all(|r| r.is_ok() || matches!(r, Err(RepoError::Conflict(INBOX_FULL))))
    );
    let waiting = repo.envelopes(carol).await.unwrap();
    assert_eq!(waiting.len(), 3);
    assert!(matches!(
        send(9).await,
        Err(RepoError::Conflict(INBOX_FULL))
    ));
    // Taking one out makes room for one more.
    repo.drop_envelope(carol, waiting[0].id).await.unwrap();
    send(9).await.unwrap();
    // Eve spreads 300-byte envelopes over many inboxes: with 1 000 bytes
    // she may have three waiting, whoever they are for, even racing.
    let eve = qn_sync_proto::Fixed([0xe5; 16]);
    let to = |n: u8| qn_sync_proto::Fixed([0x50 + n; 16]);
    let spread = |n: u8| repo.push_envelope(to(n), eve, vec![n; 300], None, caps);
    let all = futures_util::future::join_all((0..5).map(spread)).await;
    assert_eq!(all.iter().filter(|r| r.is_ok()).count(), 3);
    assert!(
        all.iter()
            .all(|r| r.is_ok() || matches!(r, Err(RepoError::Conflict(SENT_FULL))))
    );
    // A smaller one still fits under her cap; one more byte does not.
    repo.push_envelope(to(9), eve, vec![0; 100], None, caps)
        .await
        .unwrap();
    assert!(matches!(
        repo.push_envelope(to(9), eve, vec![0; 1], None, caps).await,
        Err(RepoError::Conflict(SENT_FULL))
    ));
    // Once one of hers is taken out, she has room again.
    let first = all.iter().position(Result::is_ok).unwrap();
    let id = *all[first].as_ref().unwrap();
    repo.drop_envelope(to(first as u8), id).await.unwrap();
    repo.push_envelope(to(9), eve, vec![0; 300], None, caps)
        .await
        .unwrap();
}

/// An account already past its ceilings (an upgrade can leave one there)
/// can still change its folder list within that list's own room: a
/// deletion is never stuck behind a full account. The room is the list's
/// own log, so it is used up by what the list keeps, given back by a fold,
/// and only one of two pushes at once takes its last place.
async fn a_full_account_still_changes_its_folder_list_on<R: Repo>(repo: R) {
    use qn_sync_server::{Ceiling, RepoError};
    let alice = qn_sync_proto::Fixed([0xa1; 16]);
    let device = qn_sync_proto::Fixed([0xd1; 32]);
    repo.register_device(alice, [1; 64], device, [2; 64])
        .await
        .unwrap();
    let (list, notes) = (
        qn_sync_proto::Fixed([0x11; 16]),
        qn_sync_proto::Fixed([0x22; 16]),
    );
    repo.create_doc(list, alice, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    repo.create_doc(notes, alice, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    let push = |doc, n: u8, len: usize, ceiling| {
        repo.append(
            doc,
            device,
            qn_sync_proto::Fixed([n; 16]),
            vec![n; len],
            ItemKind::Data,
            ceiling,
        )
    };
    // Past the account's ceilings before any ceiling applies.
    for n in 1..=3 {
        push(notes, n, 10, None).await.unwrap();
    }
    let full = Ceiling {
        bytes: 25,
        items: 10,
        own_log: None,
    };
    let list_room = Some(Ceiling {
        own_log: Some((12, 3)),
        ..full
    });
    assert!(matches!(
        push(notes, 4, 1, Some(full)).await,
        Err(RepoError::OverQuota(QuotaLimit::Storage))
    ));
    // The list's own room takes changes the account check refuses.
    push(list, 5, 5, list_room).await.unwrap();
    push(list, 6, 5, list_room).await.unwrap();
    // Two at once with room for one: exactly one gets in.
    let (x, y) = tokio::join!(push(list, 7, 2, list_room), push(list, 8, 2, list_room));
    assert_eq!(usize::from(x.is_ok()) + usize::from(y.is_ok()), 1);
    assert!(matches!(
        push(list, 9, 1, list_room).await,
        Err(RepoError::OverQuota(_))
    ));
    // What the room let in is still counted on the account.
    assert_eq!(repo.usage(alice).await.unwrap(), (42, 6));
    // A fold gives the room back: the list then keeps one item of 4 bytes.
    let head = repo.head(list).await.unwrap();
    repo.compact(
        list,
        head,
        device,
        qn_sync_proto::Fixed([0x0f; 16]),
        vec![0x0f; 4],
        list_room,
    )
    .await
    .unwrap();
    assert_eq!(repo.usage(alice).await.unwrap(), (34, 4));
    push(list, 10, 5, list_room).await.unwrap();
    push(list, 11, 1, list_room).await.unwrap();
    // Three items in the list's log: the item room is used up too.
    assert!(matches!(
        push(list, 12, 1, list_room).await,
        Err(RepoError::OverQuota(_))
    ));
    assert_eq!(repo.usage(alice).await.unwrap(), (40, 6));
}

/// The counters kept write by write agree with a fresh count from the logs
/// after mixed traffic (pushes by two writers, a key epoch, a fold, a
/// deleted document), and the protocol 12 count fills counters that start
/// at nothing from what is already stored.
async fn counters_match_a_recount(url: &str) {
    let repo = fresh_db(url).await;
    let alice = qn_sync_proto::Fixed([0xa1; 16]);
    let bob = qn_sync_proto::Fixed([0xb2; 16]);
    let (da, db) = (
        qn_sync_proto::Fixed([0xd1; 32]),
        qn_sync_proto::Fixed([0xd2; 32]),
    );
    repo.register_device(alice, [1; 64], da, [2; 64])
        .await
        .unwrap();
    repo.register_device(bob, [3; 64], db, [4; 64])
        .await
        .unwrap();
    let docs = [0x11, 0x22, 0x33].map(|b| qn_sync_proto::Fixed([b; 16]));
    repo.create_doc(docs[0], alice, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    repo.create_doc(docs[1], alice, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    repo.create_doc(docs[2], bob, qn_sync_proto::SubIntent::Plain)
        .await
        .unwrap();
    for (n, (doc, dev, len)) in [
        (docs[0], da, 300),
        (docs[0], db, 70),
        (docs[1], da, 5),
        (docs[2], db, 40),
        (docs[2], da, 9),
        (docs[0], da, 12),
    ]
    .into_iter()
    .enumerate()
    {
        let n = u8::try_from(n).unwrap() + 1;
        repo.append(
            doc,
            dev,
            qn_sync_proto::Fixed([n; 16]),
            vec![n; len],
            ItemKind::Data,
            None,
        )
        .await
        .unwrap();
    }
    let epoch = br#"{"note_id":"n","version":2,"envelopes":[]}"#.to_vec();
    repo.append(
        docs[2],
        db,
        qn_sync_proto::Fixed([20; 16]),
        epoch,
        ItemKind::KeyEpoch,
        None,
    )
    .await
    .unwrap();
    repo.compact(
        docs[0],
        2,
        da,
        qn_sync_proto::Fixed([21; 16]),
        vec![21; 50],
        None,
    )
    .await
    .unwrap();
    repo.delete_doc(docs[1], alice, None).await.unwrap();
    // A deletion without a receipt keeps none.
    assert_eq!(repo.deletion_receipt(docs[1], alice).await.unwrap(), None);
    let kept = (
        repo.usage(alice).await.unwrap(),
        repo.usage(bob).await.unwrap(),
    );
    assert_eq!(kept.0, (50 + 12, 2));
    repo.execute_for_tests("UPDATE qn_accounts SET used_bytes = 0, used_items = 0")
        .await
        .unwrap();
    assert_eq!(repo.usage(alice).await.unwrap(), (0, 0));
    repo.recount_usage_for_tests().await.unwrap();
    assert_eq!(
        (
            repo.usage(alice).await.unwrap(),
            repo.usage(bob).await.unwrap()
        ),
        kept
    );
}

/// Milliseconds since 1970, as the repository stamps activity.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

/// Protocol 13, in the repository: a provisional document (an upload) left
/// untouched is emptied, its space given back, its row and head kept;
/// pushes and upload subscriptions are activity, follows are not; a plain
/// or settled document is never emptied; a settle that crosses an
/// emptying is answered with its head; and only the owner settles. The
/// repository comes back, for a recount on the database.
async fn orphans_are_emptied_on<R: Repo>(repo: R) -> R {
    use qn_sync_proto::SubIntent::{Follow, Plain, Upload};
    use qn_sync_server::Settling;
    let alice = qn_sync_proto::Fixed([0xa1; 16]);
    let bob = qn_sync_proto::Fixed([0xb2; 16]);
    let device = qn_sync_proto::Fixed([0xd1; 32]);
    repo.register_device(alice, [1; 64], device, [2; 64])
        .await
        .unwrap();
    let doc = |b: u8| qn_sync_proto::Fixed([b; 16]);
    let (upload, note, settled, alive, empty) = (doc(1), doc(2), doc(3), doc(4), doc(5));
    repo.create_doc(upload, alice, Upload).await.unwrap();
    repo.create_doc(note, alice, Plain).await.unwrap();
    repo.create_doc(settled, alice, Upload).await.unwrap();
    repo.create_doc(alive, alice, Upload).await.unwrap();
    repo.create_doc(empty, alice, Upload).await.unwrap();
    let push = |d, n: u8| {
        repo.append(
            d,
            device,
            qn_sync_proto::Fixed([n; 16]),
            vec![n; 10],
            ItemKind::Data,
            None,
        )
    };
    for (d, n) in [
        (upload, 1),
        (upload, 2),
        (note, 3),
        (settled, 4),
        (alive, 5),
    ] {
        push(d, n).await.unwrap();
    }
    assert!(matches!(
        repo.settle(settled, alice, 0).await.unwrap(),
        Settling::Settled
    ));
    // Only the owner settles; an id that names nothing is settled.
    assert!(matches!(
        repo.settle(upload, bob, 0).await.unwrap(),
        Settling::NotOwner
    ));
    assert!(matches!(
        repo.settle(doc(9), alice, 0).await.unwrap(),
        Settling::Settled
    ));
    assert_eq!(repo.usage(alice).await.unwrap(), (50, 5));
    tokio::time::sleep(Duration::from_millis(20)).await;
    let cutoff = now_ms();
    tokio::time::sleep(Duration::from_millis(20)).await;
    // The upload's device comes back to `alive` (a subscription as an
    // upload counts), and only follows `upload`: that counts for nothing.
    repo.create_doc(alive, alice, Upload).await.unwrap();
    repo.create_doc(upload, alice, Follow).await.unwrap();
    // Only `upload`: the note and the settled file are kept for good, the
    // empty one has nothing to give back, `alive` was touched.
    assert_eq!(
        repo.provisional_before(cutoff, 10).await.unwrap(),
        vec![upload]
    );
    assert_eq!(repo.reap(alive, cutoff).await.unwrap(), None);
    assert_eq!(repo.reap(note, cutoff).await.unwrap(), None);
    assert_eq!(repo.reap(upload, cutoff).await.unwrap(), Some(2));
    // Emptied once: a second pass finds nothing new.
    assert_eq!(repo.reap(upload, cutoff).await.unwrap(), None);
    assert!(
        repo.provisional_before(cutoff, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(repo.usage(alice).await.unwrap(), (30, 3));
    assert_eq!(repo.head(upload).await.unwrap(), 2);
    assert_eq!(repo.reaped_head(upload).await.unwrap(), 2);
    assert!(
        repo.updates_since(upload, 0, qn_sync_proto::Fixed([0; 32]), 10)
            .await
            .unwrap()
            .is_empty()
    );
    // A settle that never heard of the emptying is answered with it.
    assert!(matches!(
        repo.settle(upload, alice, 0).await.unwrap(),
        Settling::Reaped(2)
    ));
    // The same piece sent again is stored again, after the head.
    let again = push(upload, 1).await.unwrap();
    assert_eq!((again.seq, again.duplicate), (3, false));
    assert!(matches!(
        repo.settle(upload, alice, 2).await.unwrap(),
        Settling::Settled
    ));
    // Settled: kept for good, and no emptying is told any more.
    assert_eq!(repo.reaped_head(upload).await.unwrap(), 0);
    let later = now_ms() + 60_000;
    assert_eq!(
        repo.provisional_before(later, 10).await.unwrap(),
        vec![alive]
    );
    assert_eq!(repo.reap(upload, later).await.unwrap(), None);
    assert_eq!(repo.usage(alice).await.unwrap(), (40, 4));
    // Key epochs stay through an emptying, as through a fold, and a base
    // stored after the cutoff counts as activity, as a push does.
    let (keyed, based) = (doc(6), doc(7));
    repo.create_doc(keyed, alice, Upload).await.unwrap();
    repo.create_doc(based, alice, Upload).await.unwrap();
    push(keyed, 6).await.unwrap();
    repo.append(
        keyed,
        device,
        qn_sync_proto::Fixed([7; 16]),
        vec![7; 10],
        ItemKind::KeyEpoch,
        None,
    )
    .await
    .unwrap();
    push(based, 8).await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    let cutoff = now_ms();
    tokio::time::sleep(Duration::from_millis(20)).await;
    repo.compact(
        based,
        1,
        device,
        qn_sync_proto::Fixed([9; 16]),
        vec![9; 10],
        None,
    )
    .await
    .unwrap();
    assert_eq!(repo.usage(alice).await.unwrap(), (70, 7));
    assert_eq!(repo.reap(based, cutoff).await.unwrap(), None);
    assert_eq!(repo.reap(keyed, cutoff).await.unwrap(), Some(2));
    assert_eq!(
        repo.updates_since(keyed, 0, qn_sync_proto::Fixed([0; 32]), 10)
            .await
            .unwrap()
            .len(),
        1,
        "the key epoch stays"
    );
    assert_eq!(repo.usage(alice).await.unwrap(), (60, 6));
    repo
}

/// Emptying left the reaper quick: a document untouched for 300 ms is
/// emptied by a pass every 50 ms.
fn reaping_fast() -> qn_sync_server::Options {
    qn_sync_server::Options {
        orphan_after: Some(Duration::from_millis(300)),
        reap_every: Some(Duration::from_millis(50)),
        ..Default::default()
    }
}

/// Protocol 13, end to end on a server whose emptying pass runs: whoever
/// follows an upload is told when it is emptied, the space comes back,
/// following it again as an upload says so again, a settle that crosses
/// it is answered with it, the pieces sent again continue the log and,
/// once settled, the document is never emptied again.
async fn an_emptying_is_told_and_the_upload_goes_again(addr: SocketAddr) {
    let alice = User::new();
    let mut up = Client::login(addr, &alice, &alice.device()).await;
    let mut other = Client::login(addr, &alice, &alice.device()).await;
    let (doc, plain) = alice.doc("file");
    let upload = Sub {
        intent: qn_sync_proto::SubIntent::Upload,
        ..plain.clone()
    };
    assert_eq!(up.subscribe(upload.clone()).await, (vec![], 0));
    // Another device follows it to receive it, before anything is there
    // to empty: the emptying can only reach it live.
    let follow = Sub {
        intent: qn_sync_proto::SubIntent::Follow,
        ..plain
    };
    assert_eq!(other.subscribe(follow).await, (vec![], 0));
    for n in [1, 2] {
        assert!(matches!(
            up.push(doc, n, &[n; 100]).await,
            ServerMsg::Ack { .. }
        ));
    }
    for c in [&mut up, &mut other] {
        // The pieces reach the follower live first.
        let told = loop {
            let m = c.recv().await;
            if !matches!(m, ServerMsg::Updates { .. }) {
                break m;
            }
        };
        match told {
            ServerMsg::Reaped { doc: d, head } => assert_eq!((d, head), (doc, 2)),
            m => panic!("expected the emptying, got {m:?}"),
        }
    }
    up.send(ClientMsg::Usage).await;
    match up.recv().await {
        ServerMsg::Usage(u) => assert_eq!((u.stored, u.items), (0, 0)),
        m => panic!("expected the usage, got {m:?}"),
    }
    // Followed again as an upload, it says so again, after `Subscribed`.
    let mut back = Client::login(addr, &alice, &alice.device()).await;
    assert_eq!(back.subscribe(upload).await, (vec![], 2));
    assert!(matches!(
        back.recv().await,
        ServerMsg::Reaped { head: 2, .. }
    ));
    back.send(ClientMsg::Settle {
        doc,
        reaped_seen: 0,
    })
    .await;
    assert!(matches!(
        back.recv().await,
        ServerMsg::Reaped { head: 2, .. }
    ));
    match back.push(doc, 1, &[1; 100]).await {
        ServerMsg::Ack { seq, .. } => assert_eq!(seq, 3),
        m => panic!("expected the ack, got {m:?}"),
    }
    back.send(ClientMsg::Settle {
        doc,
        reaped_seen: 2,
    })
    .await;
    assert!(matches!(back.recv().await, ServerMsg::Settled { doc: d } if d == doc));
    // Settled: a few passes later it is still all there.
    tokio::time::sleep(Duration::from_millis(500)).await;
    for c in [&mut up, &mut other, &mut back] {
        while let Some(m) = c.try_recv(Duration::from_millis(50)).await {
            assert!(
                !matches!(m, ServerMsg::Reaped { .. }),
                "a settled document was emptied: {m:?}"
            );
        }
    }
    let mut fresh = Client::login(addr, &alice, &alice.device()).await;
    let (_, sub) = alice.doc("file");
    let (items, head) = fresh.subscribe(sub).await;
    assert_eq!((items.len(), head), (1, 3));
    // Someone else's settle is refused.
    let bob = User::new();
    let mut thief = Client::login(addr, &bob, &bob.device()).await;
    thief
        .send(ClientMsg::Settle {
            doc,
            reaped_seen: 0,
        })
        .await;
    thief.expect_error(ErrorCode::Forbidden).await;
}

mod orphans_in_memory {
    use super::*;

    #[tokio::test]
    async fn the_repository_empties_them() {
        orphans_are_emptied_on(MemRepo::new()).await;
    }

    #[tokio::test]
    async fn the_server_tells_and_takes_them_again() {
        an_emptying_is_told_and_the_upload_goes_again(
            serve_repo_with(MemRepo::new(), reaping_fast()).await,
        )
        .await;
    }
}

mod quotas_in_memory {
    use super::*;

    #[tokio::test]
    async fn storage() {
        quotas_hold(serve_repo_with(MemRepo::new(), tiny_quotas()).await).await;
    }

    #[tokio::test]
    async fn account_index() {
        the_account_index_has_room(serve_repo_with(MemRepo::new(), tiny_quotas()).await).await;
    }

    #[tokio::test]
    async fn the_day() {
        the_day_has_a_ceiling(serve_repo_with(MemRepo::new(), daily_only()).await).await;
    }

    #[tokio::test]
    async fn items() {
        items_have_a_ceiling(serve_repo_with(MemRepo::new(), few_items()).await).await;
    }

    #[tokio::test]
    async fn the_repository_counts() {
        usage_is_counted_on(MemRepo::new()).await;
    }

    #[tokio::test]
    async fn a_full_account_changes_its_folder_list() {
        a_full_account_still_changes_its_folder_list_on(MemRepo::new()).await;
    }
}
