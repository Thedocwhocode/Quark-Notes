//! Golden tests: every `tests/golden/*.qd` is rendered and compared with the
//! matching `.out` file. Run with `UPDATE_GOLDEN=1` to accept new output.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use qd_engine::{render, RenderRequest};

fn pretty(html: &str) -> String {
    // One tag per line keeps diffs readable without a real formatter.
    html.replace("><", ">\n<")
}

#[test]
fn golden_files() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut files = BTreeMap::new();
    for e in fs::read_dir(dir.join("files")).unwrap() {
        let p = e.unwrap().path();
        files.insert(
            p.file_name().unwrap().to_string_lossy().to_string(),
            fs::read_to_string(&p).unwrap(),
        );
    }
    let update = std::env::var_os("UPDATE_GOLDEN").is_some();
    let mut failures = Vec::new();
    let mut cases: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "qd"))
        .collect();
    cases.sort();
    assert!(!cases.is_empty(), "no golden cases found");
    for case in cases {
        let source = fs::read_to_string(&case).unwrap();
        let out = render(&RenderRequest {
            source,
            doctype: None,
            files: files.clone(),
        });
        let actual = format!(
            "{}\n/* css */\n{}\n/* outline */\n{}\n/* diagnostics */\n{}\n",
            pretty(&out.html),
            out.css,
            serde_json::to_string_pretty(&out.outline).unwrap(),
            serde_json::to_string_pretty(&out.diagnostics).unwrap()
        );
        let expected_path = case.with_extension("out");
        if update {
            fs::write(&expected_path, &actual).unwrap();
            continue;
        }
        match fs::read_to_string(&expected_path) {
            Ok(expected) if expected == actual => {}
            Ok(expected) => {
                failures.push(case.display().to_string());
                eprintln!("--- {} ---", case.display());
                for (i, (a, b)) in expected.lines().zip(actual.lines()).enumerate() {
                    if a != b {
                        eprintln!(
                            "first difference at line {}:\n  expected: {a}\n  actual:   {b}",
                            i + 1
                        );
                        break;
                    }
                }
            }
            Err(_) => failures.push(format!(
                "{} (missing .out; run with UPDATE_GOLDEN=1)",
                case.display()
            )),
        }
    }
    assert!(failures.is_empty(), "golden mismatches: {failures:?}");
}
