//! Penetration tests of the sync server, run against a local instance on
//! 127.0.0.1 only. `server.rs` checks the protocol works; this file plays a
//! hostile client: replayed and spliced logins, malformed and hostile
//! frames, commands before login. After each attack the server must still
//! serve an honest client.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use qn_crypto::{DeviceKey, Identity, MasterKey, random_bytes};
use qn_sync_proto::{Auth, ClientMsg, ErrorCode, Fixed, ServerMsg, decode, encode};
use qn_sync_server::{AlertRules, Apps, Limits, MemRepo, Options, Rate, apps};
use serde_bytes::ByteBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

const NAME: &str = "pentest-local";

/// Limits wide enough that the attacks below are judged on their own, not
/// stopped early by the per-address ceilings (those have their own tests).
async fn serve() -> SocketAddr {
    serve_both(AlertRules::default()).await.0
}

/// Both apps on free local ports, with the wide limits of [`serve`] and
/// these alert rules: the public one, and the internal metrics page.
async fn serve_both(alerts: AlertRules) -> (SocketAddr, SocketAddr) {
    serve_with(Options {
        limits: Limits {
            connections: Rate::per_minute(10_000),
            failed_logins: Rate::per_minute(10_000),
            new_accounts: Rate::per_minute(10_000),
            header_fetches: Rate::per_minute(10_000),
        },
        alerts,
        ..Default::default()
    })
    .await
}

/// Both apps on free local ports, set up with `options`: the public one,
/// and the internal metrics page.
async fn serve_with(options: Options) -> (SocketAddr, SocketAddr) {
    let Apps { public, admin } = apps(MemRepo::default(), NAME, options);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let admin_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let admin_addr = admin_listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            public.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    tokio::spawn(async move { axum::serve(admin_listener, admin).await.unwrap() });
    (addr, admin_addr)
}

/// `GET path` on `addr`, written by hand (the tests have no HTTP client):
/// the status code and the body.
async fn get(addr: SocketAddr, path: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: local\r\nConnection: close\r\n\r\n");
    s.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    s.read_to_string(&mut answer).await.unwrap();
    let status = answer
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .expect("an HTTP status line");
    let body = answer
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_owned())
        .unwrap_or_default();
    (status, body)
}

struct User {
    id: Identity,
    dev: DeviceKey,
    cert: [u8; 64],
}

impl User {
    fn new() -> Self {
        let id = Identity::from_master(&MasterKey::generate().unwrap());
        let dev = DeviceKey::generate().unwrap();
        let cert = id.certify_device(&dev.public());
        Self { id, dev, cert }
    }

    fn auth(&self, server: &str, nonce: &[u8; 32], client_nonce: [u8; 32]) -> Auth {
        let public = self.id.public();
        Auth {
            identity_x25519: Fixed(public.x25519),
            identity_ed25519: Fixed(public.ed25519),
            device: Fixed(self.dev.public()),
            cert: Fixed(self.cert),
            client_nonce: Fixed(client_nonce),
            signature: Fixed(self.dev.sign_auth(
                server,
                nonce,
                &client_nonce,
                &self.id.account_id(),
            )),
            cert_pq: ByteBuf::from(self.id.certify_device_pq(&self.dev.public()).unwrap()),
        }
    }
}

struct Client {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    nonce: [u8; 32],
}

impl Client {
    async fn connect(addr: SocketAddr) -> Self {
        let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/v1/sync"))
            .await
            .unwrap();
        let mut c = Self { ws, nonce: [0; 32] };
        match c.recv().await {
            Some(ServerMsg::Challenge { nonce, .. }) => c.nonce = nonce.0,
            other => panic!("expected a challenge, got {other:?}"),
        }
        c
    }

    async fn send(&mut self, m: ClientMsg) {
        self.raw(Message::Binary(encode(&m).unwrap().into())).await;
    }

    async fn raw(&mut self, m: Message) {
        // The server may already have closed on a previous frame.
        let _ = self.ws.send(m).await;
    }

    /// Next message, or None once the server has closed the connection.
    async fn recv(&mut self) -> Option<ServerMsg> {
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(5), self.ws.next())
                .await
                .expect("the server neither answered nor closed")?;
            match frame.ok()? {
                Message::Binary(b) => return Some(decode(&b).unwrap()),
                Message::Close(_) => return None,
                _ => {} // Not it yet: wait for the next one.
            }
        }
    }

    async fn expect_error(&mut self, code: ErrorCode) {
        match self.recv().await {
            Some(ServerMsg::Error { code: c, .. }) => assert_eq!(c, code),
            other => panic!("expected {code:?}, got {other:?}"),
        }
    }

    async fn closed(&mut self) -> bool {
        loop {
            match self.recv().await {
                None => return true,
                Some(ServerMsg::Error { .. }) => {} // Not it yet: wait for the next one.
                Some(other) => panic!("expected a close, got {other:?}"),
            }
        }
    }
}

/// The server still logs an honest client in.
async fn still_serves(addr: SocketAddr) {
    let user = User::new();
    let mut c = Client::connect(addr).await;
    let auth = user.auth(NAME, &c.nonce, [1; 32]);
    c.send(ClientMsg::Auth(auth)).await;
    assert!(matches!(c.recv().await, Some(ServerMsg::Welcome { .. })));
}

#[tokio::test]
async fn a_captured_login_cannot_be_replayed_on_a_new_connection() {
    let addr = serve().await;
    let alice = User::new();
    let mut first = Client::connect(addr).await;
    let captured = alice.auth(NAME, &first.nonce, [4; 32]);
    first.send(ClientMsg::Auth(captured.clone())).await;
    assert!(matches!(
        first.recv().await,
        Some(ServerMsg::Welcome { .. })
    ));

    // An eavesdropper replays the exact same Auth message.
    let mut replay = Client::connect(addr).await;
    assert_ne!(replay.nonce, first.nonce, "server nonces must be fresh");
    replay.send(ClientMsg::Auth(captured)).await;
    replay.expect_error(ErrorCode::AuthFailed).await;
    assert!(replay.closed().await);
    still_serves(addr).await;
}

#[tokio::test]
async fn a_login_signed_for_another_server_is_refused() {
    let addr = serve().await;
    let alice = User::new();
    let mut c = Client::connect(addr).await;
    let auth = alice.auth("outro-servidor", &c.nonce, [5; 32]);
    c.send(ClientMsg::Auth(auth)).await;
    c.expect_error(ErrorCode::AuthFailed).await;
}

#[tokio::test]
async fn a_device_cannot_be_spliced_onto_someone_elses_identity() {
    let addr = serve().await;
    let alice = User::new();
    let bob = User::new();

    // Alice's valid device and certificate presented under Bob's identity.
    let mut c = Client::connect(addr).await;
    let mut auth = alice.auth(NAME, &c.nonce, [6; 32]);
    let bob_public = bob.id.public();
    auth.identity_x25519 = Fixed(bob_public.x25519);
    auth.identity_ed25519 = Fixed(bob_public.ed25519);
    c.send(ClientMsg::Auth(auth)).await;
    c.expect_error(ErrorCode::AuthFailed).await;

    // Bob's certificate on Alice's device key.
    let mut c = Client::connect(addr).await;
    let mut auth = alice.auth(NAME, &c.nonce, [6; 32]);
    auth.cert = Fixed(bob.cert);
    c.send(ClientMsg::Auth(auth)).await;
    c.expect_error(ErrorCode::AuthFailed).await;

    // Keys that are not valid curve points at all.
    let mut c = Client::connect(addr).await;
    let mut auth = alice.auth(NAME, &c.nonce, [6; 32]);
    auth.device = Fixed([0xff; 32]);
    auth.identity_ed25519 = Fixed([0xff; 32]);
    c.send(ClientMsg::Auth(auth)).await;
    c.expect_error(ErrorCode::AuthFailed).await;
    still_serves(addr).await;
}

#[tokio::test]
async fn commands_before_login_get_nowhere_and_end_the_connection() {
    let addr = serve().await;
    let mut c = Client::connect(addr).await;
    for _ in 0..5 {
        c.send(ClientMsg::Subscribe { docs: vec![] }).await;
    }
    c.expect_error(ErrorCode::Unauthenticated).await;
    assert!(c.closed().await, "five strikes must close the connection");
}

#[tokio::test]
async fn a_second_login_on_the_same_connection_is_refused() {
    let addr = serve().await;
    let alice = User::new();
    let mallory = User::new();
    let mut c = Client::connect(addr).await;
    let nonce = c.nonce;
    c.send(ClientMsg::Auth(alice.auth(NAME, &nonce, [1; 32])))
        .await;
    assert!(matches!(c.recv().await, Some(ServerMsg::Welcome { .. })));
    // Switching accounts mid-connection would be a privilege change.
    c.send(ClientMsg::Auth(mallory.auth(NAME, &nonce, [2; 32])))
        .await;
    c.expect_error(ErrorCode::BadRequest).await;
}

#[tokio::test]
async fn malformed_frames_close_the_connection_and_nothing_else() {
    let addr = serve().await;
    let hostile: Vec<Message> = vec![
        Message::Text("{\"Auth\": {}}".into()),
        Message::Binary(Vec::new().into()),
        Message::Binary(vec![0xff; 64].into()),
        // CBOR map claiming 2^63 entries.
        Message::Binary(vec![0xbb, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff].into()),
        // Byte string claiming 2^63 bytes.
        Message::Binary(vec![0x5b, 0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff].into()),
        // 200 000 nested arrays: must not blow the server's stack.
        Message::Binary(vec![0x81; 200_000].into()),
        // 200 000 nested maps.
        Message::Binary(vec![0xa1; 200_000].into()),
    ];
    for frame in hostile {
        let mut c = Client::connect(addr).await;
        c.raw(frame).await;
        c.expect_error(ErrorCode::BadRequest).await;
        assert!(c.closed().await);
    }
    still_serves(addr).await;
}

#[tokio::test]
async fn a_frame_over_the_limit_is_cut_off() {
    let addr = serve().await;
    let mut c = Client::connect(addr).await;
    c.raw(Message::Binary(
        vec![0; qn_sync_proto::MAX_FRAME + 1].into(),
    ))
    .await;
    assert!(c.closed().await);
    still_serves(addr).await;
}

#[tokio::test]
async fn a_storm_of_random_frames_leaves_the_server_standing() {
    let addr = serve().await;
    let mut seed = u64::from_le_bytes(random_bytes().unwrap()) | 1;
    eprintln!("fuzz seed: {seed:#x}");
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut tasks = Vec::new();
    for _ in 0..50 {
        let frames: Vec<Vec<u8>> = (0..20)
            .map(|_| {
                let len = (next() % 512) as usize;
                (0..len).map(|_| next() as u8).collect()
            })
            .collect();
        tasks.push(tokio::spawn(async move {
            let mut c = Client::connect(addr).await;
            for f in frames {
                c.raw(Message::Binary(f.into())).await;
            }
            // Whatever it made of the noise, it answers or closes.
            while c.recv().await.is_some() {}
        }));
    }
    for t in tasks {
        t.await.unwrap();
    }
    still_serves(addr).await;
}

/// Refused logins in a burst raise one alert, shown with the counts on the
/// internal metrics page (phase 14, deliverable 7); the page is not on the
/// public port and names no address.
#[tokio::test]
async fn a_burst_of_refused_logins_raises_one_alert_on_the_internal_page() {
    let three = Rate::per_minute(3);
    let (addr, admin) = serve_both(AlertRules {
        login_refused: three,
        quota_exceeded: three,
        closed_by_error: three,
        rate_limited: three,
        quiet: Duration::from_secs(60 * 60),
    })
    .await;
    let alice = User::new();
    for i in 0..4u8 {
        let mut c = Client::connect(addr).await;
        let auth = alice.auth("outro-servidor", &c.nonce, [i; 32]);
        c.send(ClientMsg::Auth(auth)).await;
        c.expect_error(ErrorCode::AuthFailed).await;
        assert!(c.closed().await);
    }
    still_serves(addr).await;

    let (status, page) = get(admin, "/metrics").await;
    assert_eq!(status, 200);
    for line in [
        "qn_security_events_total{kind=\"login_refused\"} 4",
        "qn_security_alerts_total{kind=\"login_refused\"} 1",
        "qn_security_events_total{kind=\"closed_by_error\"} 4",
        "qn_security_alerts_total{kind=\"closed_by_error\"} 1",
        "qn_security_events_total{kind=\"quota_exceeded\"} 0",
        "qn_security_alerts_total{kind=\"rate_limited\"} 0",
    ] {
        assert!(
            page.lines().any(|l| l == line),
            "missing {line:?} in:\n{page}"
        );
    }
    assert!(!page.contains("127.0.0.1"));
    assert_eq!(get(admin, "/health").await, (200, "ok".to_owned()));
    // The public port has no metrics page.
    assert_eq!(get(addr, "/metrics").await.0, 404);
}

/// Copies of what the server writes to its log, for the test below.
#[derive(Clone, Default)]
struct LogCopy(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for LogCopy {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A connection refused by the per-address limit, before any connection
/// exists, still writes its security line with the event's name, so a
/// search of the log by `event` finds it like every other (CodeRabbit on
/// PR 99). The test runs on one thread, so the log copy set here sees the
/// server's tasks too.
#[tokio::test]
async fn a_connection_refused_by_the_limit_is_named_in_the_security_log() {
    let log = LogCopy::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .with_max_level(tracing::Level::WARN)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let (addr, _) = serve_with(Options {
        limits: Limits {
            connections: Rate::per_minute(1),
            ..Limits::default()
        },
        ..Default::default()
    })
    .await;
    let url = format!("ws://{addr}/v1/sync");
    let first = tokio_tungstenite::connect_async(url.as_str()).await;
    assert!(first.is_ok(), "the first connection is under the limit");
    let second = tokio_tungstenite::connect_async(url.as_str()).await;
    assert!(second.is_err(), "the second one is over it");

    let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    let line = text
        .lines()
        .find(|l| l.contains("connection refused by rate limit"))
        .unwrap_or_else(|| panic!("no refusal line in:\n{text}"));
    assert!(line.contains("qn_security"), "{line}");
    assert!(line.contains("event=\"rate_limited\""), "{line}");
}
