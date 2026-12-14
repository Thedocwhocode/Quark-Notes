//! Runs against the real engine binary built from engine/. The gate
//! (scripts/check.sh) builds the engine first; set QD_ENGINE_BIN to override.

use std::path::PathBuf;
use std::time::Duration;

use qn_engine_client::*;

fn engine_path() -> PathBuf {
    if let Ok(p) = std::env::var("QD_ENGINE_BIN") {
        return p.into();
    }
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../engine/target/debug/qd-engine");
    assert!(
        root.exists(),
        "engine binary missing at {}; run `cargo build` in engine/ first",
        root.display()
    );
    root
}

#[test]
fn renders_and_lists_functions() {
    let e = EngineClient::new(engine_path());
    e.ping().unwrap();
    let (_, license) = e.version().unwrap();
    assert_eq!(license, "GPL-3.0-only");
    let fns = e.functions().unwrap();
    assert!(fns.len() >= 80);
    assert!(fns.iter().any(|f| f.name == "tableofcontents"));

    let out = e
        .render(&RenderRequest {
            source: "# Olá\n\n.center {oi}".into(),
            ..Default::default()
        })
        .unwrap();
    assert!(out.html.contains("<h1"));
    assert_eq!(out.outline[0].text, "Olá");
    assert!(out.diagnostics.is_empty());
}

#[test]
fn the_tree_gives_the_nodes_the_thesis_is_written_from() {
    let e = EngineClient::new(engine_path());
    let out = e
        .tree(&RenderRequest {
            source: "# Introdução\n\nComo diz .cite {silva2020}.".into(),
            ..Default::default()
        })
        .unwrap();
    let nodes = out.nodes.as_array().expect("a list of nodes");
    assert_eq!(nodes[0]["t"], "Heading");
    assert_eq!(nodes[0]["c"]["level"], 1);
    assert!(out.nodes.to_string().contains("\"Cite\""));
    assert!(out.diagnostics.is_empty());
}

#[test]
fn diagnostics_and_files_pass_through() {
    let e = EngineClient::new(engine_path());
    let mut req = RenderRequest {
        source: ".include {cap.qd}\n\n.naoexiste {x}".into(),
        doctype: Some("paged".into()),
        ..Default::default()
    };
    req.files.insert("cap.qd".into(), "## Capítulo".into());
    let out = e.render(&req).unwrap();
    assert!(out.html.contains("Capítulo"));
    assert!(out.css.contains("@page"));
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.message.contains("naoexiste"))
    );
}

#[test]
fn concurrent_calls_get_their_own_answers() {
    let e = std::sync::Arc::new(EngineClient::new(engine_path()));
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let e = e.clone();
            std::thread::spawn(move || {
                let out = e
                    .render(&RenderRequest {
                        source: format!("# Nota {i}"),
                        ..Default::default()
                    })
                    .unwrap();
                assert!(out.html.contains(&format!("Nota {i}")));
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

#[test]
fn missing_binary_is_a_clear_error() {
    let e = EngineClient::new("/nonexistent/qd-engine").with_timeout(Duration::from_millis(500));
    assert!(matches!(e.ping(), Err(EngineError::Spawn { .. })));
}

fn script(dir: &tempfile::TempDir, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.path().join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn a_crashing_engine_reports_gone_instead_of_hanging() {
    let dir = tempfile::tempdir().unwrap();
    let e = EngineClient::new(script(&dir, "crash", "exit 1")).with_timeout(Duration::from_secs(3));
    let r = e.ping();
    assert!(matches!(r, Err(EngineError::Gone)), "{r:?}");
}

#[test]
fn a_hung_engine_times_out() {
    let dir = tempfile::tempdir().unwrap();
    let e = EngineClient::new(script(&dir, "hang", "sleep 30"))
        .with_timeout(Duration::from_millis(300));
    assert!(matches!(e.ping(), Err(EngineError::Timeout)));
}

/// A fake engine that answers its first request with `reply`, where `$id`
/// stands for the request's own id.
fn answering(dir: &tempfile::TempDir, name: &str, reply: &str) -> EngineClient {
    let body = format!(
        "read line\nid=$(echo \"$line\" | sed 's/.*\"id\":\\([0-9]*\\).*/\\1/')\n\
         echo \"{reply}\"\nsleep 30"
    );
    EngineClient::new(script(dir, name, &body)).with_timeout(Duration::from_secs(30))
}

#[test]
fn a_reply_too_deep_to_read_is_a_protocol_error_at_once_not_a_timeout() {
    // Nested past the client's cap, the reply is not read whole; its id
    // still is, so the call fails now instead of waiting 30 s.
    let deep = format!("{}1{}", "[".repeat(2000), "]".repeat(2000));
    let dir = tempfile::tempdir().unwrap();
    let e = answering(
        &dir,
        "deep",
        &format!("{{\\\"id\\\":$id,\\\"ok\\\":true,\\\"pong\\\":{deep}}}"),
    );
    let started = std::time::Instant::now();
    let r = e.ping();
    assert!(
        matches!(&r, Err(EngineError::Protocol(m)) if m.contains("unreadable")),
        "{r:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_broken_reply_that_names_no_request_is_a_protocol_error_and_a_new_engine() {
    // Not JSON, so its id cannot be read: no call is guessed at, every
    // waiting one fails now, and the next call starts a new engine (this
    // fake answers each start the same way, so it fails fast again).
    let dir = tempfile::tempdir().unwrap();
    let e = answering(
        &dir,
        "broken",
        "{\\\"id\\\":$id,\\\"ok\\\":true,\\\"nodes\\\":[}",
    );
    for _ in 0..2 {
        let started = std::time::Instant::now();
        let r = e.tree(&RenderRequest::default());
        assert!(
            matches!(&r, Err(EngineError::Protocol(m)) if m.contains("names no request")),
            "{r:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}

#[test]
fn a_tree_deeper_than_serde_default_is_read_whole() {
    // 1000 levels: past serde_json's own limit of 128, under the client's cap.
    let deep = format!("{}1{}", "[".repeat(1000), "]".repeat(1000));
    let dir = tempfile::tempdir().unwrap();
    let e = answering(
        &dir,
        "deeptree",
        &format!(
            "{{\\\"id\\\":$id,\\\"ok\\\":true,\\\"nodes\\\":{deep},\\\"meta\\\":{{}},\\\"diagnostics\\\":[]}}"
        ),
    );
    let tree = e.tree(&RenderRequest::default()).unwrap();
    let mut level = &tree.nodes;
    let mut depth = 0;
    while let Some(inner) = level.as_array().and_then(|a| a.first()) {
        level = inner;
        depth += 1;
    }
    assert_eq!(depth, 1000);
}

#[test]
fn a_deeply_nested_note_gives_its_tree() {
    // Each quote level is several JSON levels in the tree: 44 quotes once
    // passed serde_json's limit and the export lost the section. The
    // engine keeps nesting past 48 levels as plain text, so 60 reads too.
    let e = EngineClient::new(engine_path()).with_timeout(Duration::from_secs(20));
    for levels in [44, 48, 60] {
        let started = std::time::Instant::now();
        let tree = e
            .tree(&RenderRequest {
                source: format!("{}fundo", "> ".repeat(levels)),
                ..Default::default()
            })
            .unwrap_or_else(|err| panic!("{levels} quotes: {err:?}"));
        assert!(tree.nodes.to_string().contains("fundo"), "{levels} quotes");
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
