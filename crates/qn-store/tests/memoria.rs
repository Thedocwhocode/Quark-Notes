//! Attack test for finding 14: someone who can read the app's memory (a
//! memory dump, a debugger, a crash report) must not find the vault's
//! database key in it at any time, nor the text that went through the
//! encrypted database once the vault is closed.
//!
//! Each check runs in a child process that scans its own writable memory
//! through `/proc/self/mem` for a value it only ever holds masked. A first
//! child keeps a live copy on purpose and must be found: proof that the
//! scan sees, so a zero elsewhere means something.
//!
//! What it does not cover: while the vault is open, SQLite's page cache
//! holds the pages in use decrypted (that is what makes it readable), so
//! open notes are in memory by design.
#![cfg(target_os = "linux")]

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::process::Command;

use qn_crypto::Key32;
use qn_store::Store;
use zeroize::Zeroizing;

const CHILD: &str = "QN_MEMORIA_FILHO";
const MASK: u8 = 0xA5;
const WRITES: usize = 64;

/// A random marker in hex, built in place so no other copy of it exists.
fn marker() -> Zeroizing<Vec<u8>> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let raw: Zeroizing<[u8; 24]> = Zeroizing::new(qn_crypto::random_bytes().unwrap());
    let mut out = Zeroizing::new(Vec::with_capacity(48));
    for b in raw.iter() {
        out.push(HEX[usize::from(b >> 4)]);
        out.push(HEX[usize::from(b & 15)]);
    }
    out
}

/// The key in hex, as the `PRAGMA key` statement spells it, held masked.
fn masked_hex(key: &[u8; 32]) -> Zeroizing<Vec<u8>> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = Zeroizing::new(Vec::with_capacity(64));
    for b in key {
        out.push(HEX[usize::from(b >> 4)] ^ MASK);
        out.push(HEX[usize::from(b & 15)] ^ MASK);
    }
    out
}

/// Counts the places in this process's writable memory that hold the
/// marker. The marker is only ever held masked here, so the search does not
/// find itself, and the read buffer is wiped after each piece.
/// The writable mappings now: `(start, end, the maps line)`.
fn writable() -> Vec<(u64, u64, String)> {
    let maps = BufReader::new(File::open("/proc/self/maps").unwrap());
    let mut regions = Vec::new();
    for line in maps.lines() {
        let line = line.unwrap();
        let mut parts = line.split_whitespace();
        let (Some(range), Some(perms)) = (parts.next(), parts.next()) else {
            continue;
        };
        if !perms.starts_with("rw") || line.contains("[vvar") || line.contains("[vsyscall") {
            continue;
        }
        let Some((a, b)) = range.split_once('-') else {
            continue;
        };
        let (Ok(a), Ok(b)) = (u64::from_str_radix(a, 16), u64::from_str_radix(b, 16)) else {
            continue;
        };
        regions.push((a, b, line.clone()));
    }
    regions
}

/// Reads `buf.len()` bytes at `pos`. A page that cannot be read is
/// zeroed only when it cannot hold anything: it is no longer mapped
/// writable (a thread of the test harness ended and took its stack), it is
/// device memory, or it is a guard page at the low end of a mapping (newer
/// C libraries mark a thread stack's guard inside the stack's own mapping,
/// and any access to it faults, so the process itself never stored a byte
/// there). Anything else fails the scan, so a zero means "looked and found
/// nothing", never "skipped".
fn read_at(mem: &mut File, pos: u64, buf: &mut [u8]) {
    if mem
        .seek(SeekFrom::Start(pos))
        .and_then(|_| mem.read_exact(buf))
        .is_ok()
    {
        return;
    }
    const PAGE: usize = 4096;
    let mut off = 0;
    while off < buf.len() {
        let len = (PAGE - (pos as usize + off) % PAGE).min(buf.len() - off);
        let at = pos + off as u64;
        let page = &mut buf[off..off + len];
        if let Err(e) = mem
            .seek(SeekFrom::Start(at))
            .and_then(|_| mem.read_exact(page))
        {
            page.fill(0);
            const GUARD: u64 = 64 * 1024;
            if let Some((start, _, line)) =
                writable().into_iter().find(|(a, b, _)| *a <= at && at < *b)
                && at - start >= GUARD
                && !line
                    .split_whitespace()
                    .nth(5)
                    .is_some_and(|p| p.starts_with("/dev/"))
            {
                panic!("could not read memory at {at:#x} ({line}): {e}");
            }
        }
        off += len;
    }
}

fn scan(masked: &[u8]) -> usize {
    let n = masked.len();
    // Mappings that touch are read as one stretch: an allocation can run
    // across the line between two of them (one heap page next to another
    // mapping), and a copy split there would be missed by reading each on
    // its own.
    let mut regions: Vec<(u64, u64)> = Vec::new();
    for (a, b, _) in writable() {
        match regions.last_mut() {
            Some((_, end)) if *end == a => *end = b,
            _ => regions.push((a, b)),
        }
    }
    let mut mem = File::open("/proc/self/mem").unwrap();
    const PIECE: usize = 1 << 20;
    let mut buf = vec![0u8; PIECE + n];
    let mut hits = 0;
    for (start, end) in regions {
        let mut pos = start;
        while pos < end {
            let want = usize::try_from((end - pos).min((PIECE + n) as u64)).unwrap();
            read_at(&mut mem, pos, &mut buf[..want]);
            let got = want;
            if got >= n {
                for i in 0..=got - n {
                    if buf[i] ^ MASK == masked[0]
                        && buf[i..i + n]
                            .iter()
                            .zip(masked)
                            .all(|(x, m)| x ^ MASK == *m)
                    {
                        hits += 1;
                    }
                }
            }
            buf.fill(0);
            if pos + got as u64 >= end || got <= n {
                break;
            }
            pos += (got - (n - 1)) as u64;
        }
    }
    hits
}

/// The child's side: write, read back, close, scan.
#[test]
#[ignore = "run by leftovers_of_closed_vault_are_wiped in a child process"]
fn memoria_filho() {
    let Ok(mode) = std::env::var(CHILD) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    if let Some(which) = mode.strip_prefix("chave-") {
        let key = Key32::from_bytes(qn_crypto::random_bytes().unwrap());
        let masked = masked_hex(key.expose());
        let store = Store::open(&dir.path().join("cofre.db"), &key).unwrap();
        store.set_meta("k", b"v").unwrap();
        if which == "self" {
            // Checking the scan: the key in hex, kept on purpose.
            std::mem::forget(masked.iter().map(|b| b ^ MASK).collect::<Vec<u8>>());
        }
        println!("CHAVE {}", scan(&masked));
        drop(store);
        return;
    }
    let masked: Zeroizing<Vec<u8>> = {
        let key = Key32::from_bytes(qn_crypto::random_bytes().unwrap());
        let store = Store::open(&dir.path().join("cofre.db"), &key).unwrap();
        let m = marker();
        for i in 0..WRITES {
            store.set_meta(&format!("k{i}"), &m).unwrap();
            let back = Zeroizing::new(store.meta(&format!("k{i}")).unwrap().unwrap());
            assert_eq!(back.as_slice(), m.as_slice());
        }
        let masked: Zeroizing<Vec<u8>> = Zeroizing::new(m.iter().map(|b| b ^ MASK).collect());
        if mode == "self" {
            // Checking the scan: a live copy must be found.
            std::mem::forget(m.to_vec());
        }
        drop(m);
        drop(store);
        masked
    };
    println!("ACHADOS {}", scan(&masked));
}

fn run_child(mode: &str, label: &str) -> usize {
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "memoria_filho", "--ignored", "--nocapture"])
        .env(CHILD, mode)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "child failed: {text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    text.lines()
        .find_map(|l| l.strip_prefix(label))
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or_else(|| panic!("no count from the child: {text}"))
}

#[test]
fn leftovers_of_closed_vault_are_wiped() {
    // The scan must see a copy that is really there; otherwise it is blind
    // and the zeros below prove nothing.
    assert!(
        run_child("self", "ACHADOS ") > 0,
        "the scan missed a live copy"
    );
    // Once the vault is closed, nothing it wrote or read is left.
    assert_eq!(
        run_child("on", "ACHADOS "),
        0,
        "text left in memory after closing"
    );
    // The database key, in the hex the key statement spells, is never left
    // in memory, even with the vault open.
    assert!(
        run_child("chave-self", "CHAVE ") > 0,
        "the scan missed a live key"
    );
    assert_eq!(
        run_child("chave-on", "CHAVE "),
        0,
        "database key left in memory"
    );
}
