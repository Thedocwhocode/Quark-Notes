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
//! - it gains an HTTP route other than the WebSocket and the health check,
//!   such as one that hands out a stored file.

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

/// The server's own source files, with their text.
fn server_sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files: Vec<(String, String)> = std::fs::read_dir(&dir)
        .expect("read src")
        .map(|entry| entry.expect("list src").path())
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("read a source file");
            (path.display().to_string(), text)
        })
        .collect();
    files.sort();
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
    const DISK: &[&str] = &[
        "std::fs",
        "tokio::fs",
        "File::create",
        "File::open",
        "OpenOptions",
        "fs::write",
    ];
    let mut hits = Vec::new();
    for (path, text) in server_sources() {
        for (n, line) in code_lines(&text) {
            if DISK.iter().any(|word| line.contains(word)) {
                hits.push(format!("{path}:{n}: {line}"));
            }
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
    // Every way axum or tower-http adds something a browser can fetch.
    const ROUTING: &[&str] = &[
        ".route(",
        ".route_service(",
        ".nest(",
        ".nest_service(",
        ".fallback",
        "ServeDir",
        "ServeFile",
    ];
    let mut routes = Vec::new();
    for (path, text) in server_sources() {
        for (n, line) in code_lines(&text) {
            if ROUTING.iter().any(|word| line.contains(word)) {
                routes.push((format!("{path}:{n}"), line.to_owned()));
            }
        }
    }
    let paths: Vec<&str> = routes
        .iter()
        .map(|(_, line)| line.split('"').nth(1).unwrap_or(line.as_str()))
        .collect();
    assert_eq!(
        paths,
        ["/v1/sync", "/health"],
        "the server answers the WebSocket and the health check only: {routes:?}"
    );
}
