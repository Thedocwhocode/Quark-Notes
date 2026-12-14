//! IPC entry point. Reads one JSON request per line on stdin and writes one
//! JSON response per line on stdout. See `engine/protocol/ipc.schema.json`.

use std::io::{self, BufRead, Write};
use std::panic::{self, AssertUnwindSafe};

use qd_engine::{render, stdlib, tree, RenderRequest, PROTOCOL_VERSION};
use serde_json::{json, Value};

fn handle(line: &str) -> Value {
    let req: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return json!({ "id": null, "ok": false, "error": format!("invalid JSON: {e}") }),
    };
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let v = req
        .get("v")
        .and_then(Value::as_u64)
        .unwrap_or(PROTOCOL_VERSION as u64);
    if v != PROTOCOL_VERSION as u64 {
        return json!({ "id": id, "ok": false, "error": format!("unsupported protocol version {v}") });
    }
    match req.get("op").and_then(Value::as_str).unwrap_or("render") {
        "ping" => json!({ "id": id, "ok": true, "pong": true }),
        "version" => json!({
            "id": id, "ok": true,
            "engine": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL_VERSION,
            "license": "GPL-3.0-only",
        }),
        "functions" => json!({ "id": id, "ok": true, "functions": stdlib::catalog() }),
        "render" | "tree" => {
            let r: RenderRequest = match serde_json::from_value(req.clone()) {
                Ok(r) => r,
                Err(e) => {
                    return json!({ "id": id, "ok": false, "error": format!("invalid render request: {e}") })
                }
            };
            let tree_asked = req.get("op").and_then(Value::as_str) == Some("tree");
            let answer = panic::catch_unwind(AssertUnwindSafe(|| {
                if tree_asked {
                    let out = tree(&r);
                    json!({
                        "id": id, "ok": true,
                        "nodes": out.nodes, "meta": out.meta,
                        "diagnostics": out.diagnostics,
                    })
                } else {
                    let out = render(&r);
                    json!({
                        "id": id, "ok": true,
                        "html": out.html, "css": out.css, "meta": out.meta,
                        "outline": out.outline, "diagnostics": out.diagnostics,
                    })
                }
            }));
            answer.unwrap_or_else(
                |_| json!({ "id": id, "ok": false, "error": "internal engine error" }),
            )
        }
        other => json!({ "id": id, "ok": false, "error": format!("unknown op '{other}'") }),
    }
}

fn main() {
    // Panics are reported as JSON errors; keep stderr quiet.
    panic::set_hook(Box::new(|_| {}));
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let resp = handle(&line);
        if writeln!(out, "{resp}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}
