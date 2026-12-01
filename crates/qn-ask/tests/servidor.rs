//! The real llama-server, started the way the app starts it. Needs
//! `QN_LLAMA_SERVER` (the program) and `QN_ASK_MODEL` (any GGUF; CI uses
//! the tiny random one from `tiny_gguf.py`), otherwise it is skipped.

#![cfg(all(feature = "llm", unix))]

use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use qn_ask::sidecar::{LlamaServer, ServerConfig, health};
use qn_ask::{Llm, RigLlm};

fn setup() -> Option<ServerConfig> {
    let exe = std::env::var_os("QN_LLAMA_SERVER")?;
    let model = std::env::var_os("QN_ASK_MODEL")?;
    let mut cfg = ServerConfig::new(PathBuf::from(exe), PathBuf::from(model), 2);
    cfg.ctx = 2048;
    Some(cfg)
}

fn post_without_token(socket: &Path) -> String {
    let mut s = UnixStream::connect(socket).unwrap();
    let body = r#"{"messages":[{"role":"user","content":"oi"}],"max_tokens":4}"#;
    write!(
        s,
        "POST /v1/chat/completions HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

/// The process whose command line names `socket` (Linux only).
#[cfg(target_os = "linux")]
fn server_pid(socket: &Path) -> u32 {
    let want = socket.as_os_str().as_encoded_bytes();
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .find(|pid| {
            std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|c| c.split(|b| *b == 0).any(|a| a == want))
        })
        .expect("processo do servidor")
}

#[test]
fn the_server_answers_only_on_its_private_socket_with_its_token_and_stops_with_the_app() {
    let Some(cfg) = setup() else {
        eprintln!("QN_LLAMA_SERVER/QN_ASK_MODEL ausentes: teste pulado");
        return;
    };
    let server = LlamaServer::start(&cfg, || true).expect("servidor");
    let socket = server.socket().to_path_buf();
    assert_eq!(health(&socket).unwrap(), 200);
    // The socket sits in a folder only this user can open.
    let folder = socket.parent().unwrap();
    let mode = std::fs::metadata(folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700, "{}", folder.display());

    // The token reached the server down a pipe: it is not in the
    // environment that other programs of this user can read.
    #[cfg(target_os = "linux")]
    {
        let environ = std::fs::read(format!("/proc/{}/environ", server_pid(&socket))).unwrap();
        let token = server.token().as_bytes();
        assert!(
            !environ.windows(token.len()).any(|w| w == token),
            "o token apareceu no ambiente do servidor"
        );
    }

    // Without the token, the API refuses.
    let refused = post_without_token(&socket);
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");

    // With it, Rig streams text back.
    let llm = RigLlm::connect(&socket, server.token(), server.peer_check()).unwrap();
    let mut got = String::new();
    llm.complete(
        "Responda curto.",
        "Diga oi.",
        &mut |t| {
            got.push_str(t);
            ControlFlow::Continue(())
        },
        &|| true,
    )
    .expect("resposta");
    assert!(!got.is_empty());

    // A wrong token is refused through the same client.
    let wrong = RigLlm::connect(&socket, "errado", server.peer_check()).unwrap();
    assert!(
        wrong
            .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
            .is_err()
    );

    // Someone running as this user swaps the socket file for one of their
    // own after the server came up. The next question meets the impostor,
    // and the app hangs up before writing a byte: no token, no passage.
    std::fs::remove_file(&socket).unwrap();
    let impostor = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    // Bounded waits, so a client that never connects or never hangs up
    // fails the test instead of hanging it.
    impostor.set_nonblocking(true).unwrap();
    let heard = std::thread::spawn(move || {
        use std::io::Read;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut c = loop {
            match impostor.accept() {
                Ok((c, _)) => break c,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(std::time::Instant::now() < deadline, "o app nunca conectou");
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(e) => panic!("{e}"),
            }
        };
        c.set_nonblocking(false).unwrap();
        c.set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        let mut got = Vec::new();
        c.read_to_end(&mut got)
            .expect("o app deveria ter desligado");
        got
    });
    let r = llm.complete("s", "segredo", &mut |_| ControlFlow::Continue(()), &|| true);
    assert!(
        matches!(r, Err(qn_ask::AskError::Llm(ref m)) if m.contains(qn_ask::sidecar::NOT_OURS)),
        "o app deveria ter recusado o impostor: {r:?}"
    );
    assert!(heard.join().unwrap().is_empty(), "nada deveria ter saído");

    drop(server);
    assert!(health(&socket).is_err(), "o servidor deveria ter parado");
    assert!(!folder.exists(), "a pasta privada deveria ter sumido");
}
