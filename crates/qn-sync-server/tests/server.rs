//! End-to-end tests of the sync server over a real WebSocket.
//!
//! Every scenario runs against the in-memory repository. Set
//! `QN_TEST_DATABASE_URL` (Postgres or pgrust) to run them all against a
//! database as well; `QN_REQUIRE_DB=1` makes a missing URL a failure (CI).

use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use qn_crypto::{DeviceKey, Identity, MasterKey};
use qn_sync_proto::{
    AccountId, Auth, ClientMsg, DocId, ErrorCode, Fixed, MANIFEST_SALT, ServerMsg, Sub, UpdateId,
    decode, doc_id, doc_salt, encode,
};
use qn_sync_server::{MemRepo, PgRepo, Repo, app};
use serde_bytes::ByteBuf;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const NAME: &str = "test-server";

async fn serve<R: Repo>(repo: R) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app(repo, NAME)).await.unwrap();
    });
    addr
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

    fn device(&self) -> Device {
        let key = DeviceKey::generate().unwrap();
        let cert = self.id.certify_device(&key.public());
        Device { key, cert }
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
            },
        )
    }
}

struct Device {
    key: DeviceKey,
    cert: [u8; 64],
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
            ServerMsg::Welcome { account } => assert_eq!(account, user.account()),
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
                _ => continue,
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

    async fn closed(&mut self) -> bool {
        self.try_recv(Duration::from_secs(5)).await.is_none()
    }

    async fn push(&mut self, doc: DocId, n: u8, data: &[u8]) -> ServerMsg {
        self.send(ClientMsg::Push {
            doc,
            update: Fixed([n; 16]),
            data: ByteBuf::from(data.to_vec()),
        })
        .await;
        self.recv().await
    }

    /// Subscribes and returns the catch-up items and the head.
    async fn subscribe(&mut self, sub: Sub) -> (Vec<(u64, Vec<u8>)>, u64) {
        let doc = sub.doc;
        self.send(ClientMsg::Subscribe { docs: vec![sub] }).await;
        let mut items = Vec::new();
        loop {
            match self.recv().await {
                ServerMsg::Updates {
                    doc: d,
                    items: page,
                    live: false,
                } if d == doc => {
                    items.extend(page.into_iter().map(|i| (i.seq, i.data.into_vec())));
                }
                ServerMsg::Subscribed { doc: d, head } if d == doc => return (items, head),
                other => panic!("unexpected during subscribe: {other:?}"),
            }
        }
    }

    async fn expect_error(&mut self, code: ErrorCode) {
        match self.recv().await {
            ServerMsg::Error { code: c, .. } => assert_eq!(c, code),
            other => panic!("expected {code:?}, got {other:?}"),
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
    })
    .await;
    m.expect_error(ErrorCode::Forbidden).await;

    // Unknown documents are not found, and only owners grant.
    let ghost = Fixed([5; 16]);
    m.send(ClientMsg::Grant {
        doc: ghost,
        member: alice.account(),
    })
    .await;
    m.expect_error(ErrorCode::NotFound).await;

    // The manifest is per account: same salt, different ids, no clash.
    let ma = Sub {
        doc: doc_id(&alice.account(), &MANIFEST_SALT),
        salt: Some(MANIFEST_SALT),
        since: 0,
    };
    let mm = Sub {
        doc: doc_id(&mallory.account(), &MANIFEST_SALT),
        salt: Some(MANIFEST_SALT),
        since: 0,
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

    a.send(ClientMsg::Grant {
        doc,
        member: bob.account(),
    })
    .await;
    assert_eq!(
        a.recv().await,
        ServerMsg::Granted {
            doc,
            member: bob.account()
        }
    );

    let member_sub = Sub {
        doc,
        salt: None,
        since: 0,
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
    b.send(ClientMsg::Grant {
        doc,
        member: alice.account(),
    })
    .await;
    b.expect_error(ErrorCode::Forbidden).await;

    a.send(ClientMsg::Revoke {
        doc,
        member: bob.account(),
    })
    .await;
    assert!(matches!(a.recv().await, ServerMsg::Revoked { .. }));
    assert!(matches!(b.recv().await, ServerMsg::Revoked { .. }));
    // Revoked: no more live updates, no more writes.
    a.push(doc, 2, b"after").await;
    b.quiet().await;
    b.send(ClientMsg::Push {
        doc,
        update: Fixed([3; 16]),
        data: ByteBuf::from(b"x".to_vec()),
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
    })
    .await;
    a.expect_error(ErrorCode::NotFound).await;

    let b = Client::login(addr, &bob, &bob_dev).await;
    drop(b);
    a.send(ClientMsg::SendEnvelope {
        to: bob.account(),
        payload: ByteBuf::from(b"sealed".to_vec()),
    })
    .await;
    assert_eq!(a.recv().await, ServerMsg::Sent { to: bob.account() });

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
    })
    .await;
    a.send(ClientMsg::Ping).await;
    assert_eq!(a.recv().await, ServerMsg::Pong);

    // Someone else cannot overwrite it.
    let mut m = Client::login(addr, &mallory, &mallory.device()).await;
    m.send(ClientMsg::PutHeader {
        lookup,
        blob: ByteBuf::from(b"evil".to_vec()),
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
    })
    .await;
    a.expect_error(ErrorCode::TooLarge).await;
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
    );
}

async fn on_db<F, Fut>(url: &str, scenario: F)
where
    F: FnOnce(SocketAddr) -> Fut,
    Fut: Future<Output = ()>,
{
    let repo = PgRepo::connect(url)
        .await
        .expect("connect to the test database");
    repo.reset_for_tests()
        .await
        .expect("reset the test database");
    scenario(serve(repo).await).await;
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
}
