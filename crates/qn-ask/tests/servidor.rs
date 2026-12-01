//! The real llama-server, started the way the app starts it. Needs
//! `QN_LLAMA_SERVER` (the program) and `QN_ASK_MODEL` (any GGUF; CI uses
//! the tiny random one from `tiny_gguf.py`), otherwise it is skipped.

#![cfg(feature = "llm")]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::ops::ControlFlow;
use std::path::PathBuf;

use qn_ask::sidecar::{LlamaServer, ServerConfig, health};
use qn_ask::{Llm, RigLlm};

fn setup() -> Option<ServerConfig> {
    let exe = std::env::var_os("QN_LLAMA_SERVER")?;
    let model = std::env::var_os("QN_ASK_MODEL")?;
    let mut cfg = ServerConfig::new(PathBuf::from(exe), PathBuf::from(model), 2);
    cfg.ctx = 2048;
    Some(cfg)
}

fn post_without_token(port: u16) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let body = r#"{"messages":[{"role":"user","content":"oi"}],"max_tokens":4}"#;
    write!(
        s,
        "POST /v1/chat/completions HTTP/1.0\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn the_server_answers_only_on_loopback_with_its_token_and_stops_with_the_app() {
    let Some(cfg) = setup() else {
        eprintln!("QN_LLAMA_SERVER/QN_ASK_MODEL ausentes: teste pulado");
        return;
    };
    let server = LlamaServer::start(&cfg, || true).expect("servidor");
    let port = server.port();
    assert_eq!(health(port).unwrap(), 200);
    assert!(server.base_url().starts_with("http://127.0.0.1:"));

    // Without the token, the API refuses.
    let refused = post_without_token(port);
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");

    // With it, Rig streams text back.
    let llm = RigLlm::connect(&server.base_url(), server.token()).unwrap();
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
    let wrong = RigLlm::connect(&server.base_url(), "errado").unwrap();
    assert!(
        wrong
            .complete("s", "u", &mut |_| ControlFlow::Continue(()), &|| true)
            .is_err()
    );

    drop(server);
    assert!(health(port).is_err(), "o servidor deveria ter parado");
}

#[test]
fn only_loopback_addresses_are_accepted() {
    assert!(RigLlm::connect("http://10.0.0.2:8080/v1", "t").is_err());
    assert!(RigLlm::connect("https://example.com/v1", "t").is_err());
    assert!(RigLlm::connect("http://127.0.0.1.example.com/v1", "t").is_err());
}
