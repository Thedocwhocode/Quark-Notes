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

#[test]
fn a_reply_too_deep_to_read_is_an_error_at_once_not_a_timeout() {
    // Nested past serde_json's limit, the reply cannot be read whole; its
    // id still can, so the call fails now instead of waiting 30 s.
    let deep = format!("{}1{}", "[".repeat(300), "]".repeat(300));
    // The fake engine answers with the request's own id.
    let body = format!(
        "read line\nid=$(echo \"$line\" | sed 's/.*\"id\":\\([0-9]*\\).*/\\1/')\n\
         echo \"{{\\\"id\\\":$id,\\\"ok\\\":true,\\\"pong\\\":{deep}}}\"\nsleep 30"
    );
    let dir = tempfile::tempdir().unwrap();
    let e = EngineClient::new(script(&dir, "deep", &body)).with_timeout(Duration::from_secs(30));
    let started = std::time::Instant::now();
    let r = e.ping();
    assert!(
        matches!(&r, Err(EngineError::Engine(m)) if m.contains("unreadable")),
        "{r:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_deeply_nested_note_gives_an_answer_not_a_timeout() {
    // Each quote level is several JSON levels in the tree: a note nested
    // far enough once left the caller waiting for nothing.
    let e = EngineClient::new(engine_path()).with_timeout(Duration::from_secs(20));
    let started = std::time::Instant::now();
    let r = e.tree(&RenderRequest {
        source: format!("{}fundo", "> ".repeat(60)),
        ..Default::default()
    });
    assert!(!matches!(r, Err(EngineError::Timeout)), "{r:?}");
    assert!(started.elapsed() < Duration::from_secs(10));
}
