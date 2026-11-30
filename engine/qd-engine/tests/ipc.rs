//! End-to-end test of the JSON-lines protocol through the real binary.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

#[test]
fn json_lines_round_trip() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qd-engine"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("engine binary runs");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let requests = [
        json!({"id": 1, "v": 1, "op": "ping"}),
        json!({"id": 2, "v": 1, "op": "render", "source": "# Hi\n\n.sum {1} {2}"}),
        json!({"id": "x", "v": 1, "op": "functions"}),
        json!({"id": 4, "v": 9, "op": "ping"}),
    ];
    for r in &requests {
        writeln!(stdin, "{r}").unwrap();
    }
    writeln!(stdin, "not json").unwrap();
    drop(stdin);
    let mut lines = Vec::new();
    let mut line = String::new();
    while stdout.read_line(&mut line).unwrap() > 0 {
        lines.push(serde_json::from_str::<Value>(&line).unwrap());
        line.clear();
    }
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0]["pong"], true);
    assert_eq!(lines[1]["id"], 2);
    assert!(
        lines[1]["html"].as_str().unwrap().contains("<p>3</p>")
            || lines[1]["html"].as_str().unwrap().contains(">3</p>")
    );
    assert_eq!(lines[1]["outline"][0]["text"], "Hi");
    assert!(lines[2]["functions"].as_array().unwrap().len() > 60);
    assert_eq!(lines[3]["ok"], false);
    assert_eq!(lines[4]["ok"], false);
    assert!(child.wait().unwrap().success());
}
