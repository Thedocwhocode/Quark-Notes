//! A pretend `clamd` on a real local socket: the app's side of the
//! conversation, start to end, without ClamAV installed.
#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

use qn_antivirus::{Clamd, Unchecked, Verdict};

/// The text the pretend daemon treats as a virus (ClamAV's own test file
/// starts like this).
const MARK: &[u8] = b"EICAR-STANDARD-ANTIVIRUS-TEST-FILE";

/// The most the pretend daemon takes, in bytes, like `StreamMaxLength`.
const LIMIT: usize = 256 * 1024;

/// A folder for the socket under cargo's own scratch folder, which no
/// other user can write to (a socket under `/tmp` would not be trusted).
fn socket_path(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("qn-antivirus");
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join(format!("{name}-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// Reads a `z` command up to its NUL.
fn command(s: &mut UnixStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut byte = [0u8];
    while s.read_exact(&mut byte).is_ok() && byte[0] != 0 {
        out.push(byte[0]);
    }
    out
}

/// Answers one connection as clamd would: `PONG` to `PING`; for
/// `INSTREAM`, reads the chunks and says `OK`, `<name> FOUND` or that
/// the size limit was exceeded (and closes without reading the rest).
fn answer(mut s: UnixStream) {
    let reply: &[u8] = match command(&mut s).as_slice() {
        b"zPING" => b"PONG\0",
        b"zINSTREAM" => {
            let mut got = Vec::new();
            loop {
                let mut len = [0u8; 4];
                if s.read_exact(&mut len).is_err() {
                    return;
                }
                let len = u32::from_be_bytes(len) as usize;
                if len == 0 {
                    break;
                }
                if got.len() + len > LIMIT {
                    let _ = s.write_all(b"INSTREAM size limit exceeded. ERROR\0");
                    return;
                }
                let mut chunk = vec![0u8; len];
                if s.read_exact(&mut chunk).is_err() {
                    return;
                }
                got.extend_from_slice(&chunk);
            }
            if got.windows(MARK.len()).any(|w| w == MARK) {
                b"stream: Eicar-Test-Signature FOUND\0"
            } else {
                b"stream: OK\0"
            }
        }
        _ => b"UNKNOWN COMMAND\0",
    };
    let _ = s.write_all(reply);
}

/// Starts the pretend daemon on a new socket, one thread per connection.
fn pretend_clamd(name: &str) -> PathBuf {
    let path = socket_path(name);
    let listener = UnixListener::bind(&path).expect("bind");
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            std::thread::spawn(move || answer(s));
        }
    });
    path
}

#[test]
fn a_clean_file_a_marked_one_and_one_too_big_each_get_their_verdict() {
    let clamd = Clamd::at(pretend_clamd("verdicts")).expect("a trusted daemon that answers");
    assert_eq!(clamd.scan(b"%PDF-1.5 an article"), Verdict::Clean);
    // The mark split across two chunks is still found: the whole file goes.
    let mut marked = vec![b'x'; 64 * 1024 - 10];
    marked.extend_from_slice(MARK);
    assert_eq!(
        clamd.scan(&marked),
        Verdict::Flagged(Some("Eicar-Test-Signature".into()))
    );
    assert_eq!(clamd.scan(&[]), Verdict::Clean);
    assert_eq!(
        clamd.scan(&vec![b'x'; 4 * LIMIT]),
        Verdict::Unchecked(Unchecked::TooBig)
    );
}

#[test]
fn a_socket_with_no_daemon_or_one_that_is_no_clamd_is_not_used() {
    assert!(Clamd::at(socket_path("missing")).is_none());
    // Something listens, but never says PONG.
    let path = socket_path("mute");
    let listener = UnixListener::bind(&path).expect("bind");
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let _ = s.write_all(b"hello\0");
        }
    });
    assert!(Clamd::at(path).is_none());
}

#[test]
fn a_daemon_that_goes_away_leaves_the_file_unchecked() {
    let path = pretend_clamd("gone");
    let clamd = Clamd::at(path.clone()).expect("daemon");
    std::fs::remove_file(&path).expect("remove socket");
    assert_eq!(clamd.scan(b"%PDF"), Verdict::Unchecked(Unchecked::Failed));
}
