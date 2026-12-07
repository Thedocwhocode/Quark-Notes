//! Phase 14 guard: the sync server never reads what it stores. Every piece
//! of a file, every edit and every envelope reaches it sealed, and it keeps
//! them as opaque bytes, so a hostile PDF or image has nothing on the
//! server to run against. These tests fail the build the day that stops
//! being true:
//!
//! - the server comes to depend, even through another crate, on a reader of
//!   a file format (PDF, image, archive, Office, audio) or on a decompressor;
//! - its code writes or opens files on disk, where a client could choose a
//!   name;
//! - it gains an HTTP route other than the WebSocket and the health check on
//!   the public port, or other than the counters page and the health check on
//!   the internal one (v0.9.66), such as one that hands out a stored file.

use std::path::Path;
use std::process::Command;

/// Crates that parse a file format or undo compression. None of them may be
/// in the server's build: each is code that walks attacker-chosen bytes.
/// Grouped by what they read; a name here is matched exactly.
const FORMAT_READERS: &[&str] = &[
    // PDF.
    "lopdf",
    "pdf",
    "pdf-extract",
    "pdfium-render",
    "mupdf",
    "poppler-rs",
    // Images and fonts.
    "image",
    "png",
    "jpeg-decoder",
    "zune-jpeg",
    "gif",
    "tiff",
    "image-webp",
    "webp",
    "ravif",
    "resvg",
    "usvg",
    "ttf-parser",
    "kamadak-exif",
    // Archives.
    "zip",
    "tar",
    "sevenz-rust",
    "unrar",
    // Decompression.
    "flate2",
    "miniz_oxide",
    "zstd",
    "zstd-sys",
    "brotli",
    "brotli-decompressor",
    "bzip2",
    "xz2",
    "liblzma",
    "lzma-rs",
    "lz4",
    "lz4_flex",
    "snap",
    "async-compression",
    // Office documents and the XML inside them.
    "calamine",
    "docx-rs",
    "quick-xml",
    "xml-rs",
    "roxmltree",
    // Audio and video.
    "symphonia",
    "hound",
    "lofty",
    // Guessing a file's type from its first bytes.
    "infer",
    "tree_magic",
    "tree_magic_mini",
];

/// The names of the crates in the server's normal build (not its tests or
/// build scripts), as Cargo resolves them from the lock file.
fn server_build() -> Vec<String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let out = Command::new(cargo)
        .args([
            "tree", "--frozen", "-e", "normal", "--prefix", "none", "-f", "{p}",
        ])
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .expect("cargo tree prints UTF-8")
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// The server's own source files, with their text: every `.rs` under
/// `src/`, at any depth, so a module moved to `src/storage/mod.rs` is still
/// checked. A directory or file that cannot be read fails the test.
fn server_sources() -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("read a source directory") {
            let path = entry.expect("list a source directory").path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("read a source file");
                files.push((path.display().to_string(), text));
            }
        }
    }
    files.sort();
    assert!(!files.is_empty(), "no server source found");
    files
}

/// The lines of `text` that are code, not comments, so a comment that
/// names what the server must not do does not trip the checks.
fn code_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim_start()))
        .filter(|(_, line)| !line.starts_with("//"))
}

/// The code lines of `text` that touch the disk. Matched by identifier,
/// not by path, so `use std::{fs}; fs::read(..)`, `use tokio::fs as disk`
/// and a bare `File` are all caught.
fn disk_hits(text: &str) -> Vec<(usize, String)> {
    const DISK: &[&str] = &["fs", "File", "OpenOptions", "DirBuilder", "Mmap", "MmapMut"];
    code_lines(text)
        .filter(|(_, line)| {
            line.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|word| DISK.contains(&word))
        })
        .map(|(n, line)| (n, line.to_owned()))
        .collect()
}

/// Every route path registered with `.route("…", …)` in `text`, however
/// many share a line, and every other way of adding something a browser
/// can fetch (nested routers, a fallback, a merged router, static files),
/// which the server must not use at all.
fn routes_in(text: &str) -> (Vec<String>, Vec<(usize, String)>) {
    const FORBIDDEN: &[&str] = &[
        ".route_service(",
        ".nest(",
        ".nest_service(",
        ".fallback",
        ".merge(",
        "ServeDir",
        "ServeFile",
    ];
    let mut paths = Vec::new();
    let mut forbidden = Vec::new();
    for (n, line) in code_lines(text) {
        for (at, _) in line.match_indices(".route(") {
            let rest = &line[at + ".route(".len()..];
            let path = rest
                .trim_start()
                .strip_prefix('"')
                .and_then(|p| p.split('"').next())
                .unwrap_or(rest);
            paths.push(path.to_owned());
        }
        if FORBIDDEN.iter().any(|word| line.contains(word)) {
            forbidden.push((n, line.to_owned()));
        }
    }
    (paths, forbidden)
}

#[test]
fn the_server_builds_no_reader_of_file_formats() {
    let build = server_build();
    // A broken command must not pass by printing nothing.
    for expected in ["qn-sync-server", "tokio", "axum"] {
        assert!(
            build.iter().any(|name| name == expected),
            "{expected} missing from the server's build: {build:?}"
        );
    }
    let mut found: Vec<&str> = build
        .iter()
        .map(String::as_str)
        .filter(|name| FORMAT_READERS.contains(name))
        .collect();
    found.sort_unstable();
    found.dedup();
    assert!(
        found.is_empty(),
        "the sync server must keep stored bytes opaque, but its build now \
         reads file formats through: {found:?} (see `cargo tree -p \
         qn-sync-server -i <crate>`)"
    );
}

#[test]
fn no_piece_becomes_a_file_on_disk() {
    let mut hits = Vec::new();
    for (path, text) in server_sources() {
        for (n, line) in disk_hits(&text) {
            hits.push(format!("{path}:{n}: {line}"));
        }
    }
    assert!(
        hits.is_empty(),
        "the sync server keeps everything in its repository, never in files \
         a client could name:\n{}",
        hits.join("\n")
    );
}

#[test]
fn no_route_hands_out_a_file() {
    let mut paths = Vec::new();
    let mut forbidden = Vec::new();
    for (path, text) in server_sources() {
        let (found, refused) = routes_in(&text);
        paths.extend(found);
        forbidden.extend(
            refused
                .into_iter()
                .map(|(n, line)| format!("{path}:{n}: {line}")),
        );
    }
    assert!(
        forbidden.is_empty(),
        "the server must not nest, merge, fall back or serve files:\n{}",
        forbidden.join("\n")
    );
    // In the order `apps` builds them: the internal app (the security
    // counters and its own health check, never on the public port; see
    // `tests/ataques.rs`), then the public one.
    assert_eq!(
        paths,
        ["/metrics", "/health", "/v1/sync", "/health"],
        "the server answers the counters page and the health check on its \
         internal port, and the WebSocket and the health check on the public \
         one, nothing else"
    );
}

/// The guards themselves catch what they promise, on code written to slip
/// past a simpler check (CodeRabbit on PR 94).
#[test]
fn the_guards_catch_what_slips_past_a_plain_search() {
    let grouped = "use std::{fs, io};\nfn f() { let _ = fs::read(\"stored-piece\"); }";
    assert_eq!(disk_hits(grouped).len(), 2);
    assert_eq!(disk_hits("use tokio::fs as disk;").len(), 1);
    assert!(disk_hits("// fs::write is what we never do\nlet offset = 3;").is_empty());

    let (paths, forbidden) =
        routes_in(r#".route("/health", get(ok)).route("/download", get(file)).fallback(handler)"#);
    assert_eq!(paths, ["/health", "/download"]);
    assert_eq!(forbidden.len(), 1);
    let (paths, forbidden) = routes_in(".nest_service(\"/files\", ServeDir::new(\"data\"))");
    assert!(paths.is_empty());
    assert_eq!(forbidden.len(), 1);
}
