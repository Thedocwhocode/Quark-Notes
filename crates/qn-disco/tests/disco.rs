//! The scratch disk under use, under load and under attack: someone with
//! the disk in hand (a stolen laptop, a backup, a crash left behind) and
//! someone who can plant files and links in the folder.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use qn_disco::{Disco, DiscoError, PIECE};

fn texto(n: usize, seed: u8) -> Vec<u8> {
    // Readable text, with the seed every 1000 bytes so files differ.
    (0..n)
        .map(|i| {
            if i % 1000 == 999 {
                seed
            } else {
                b"Paciente com dor toracica; segredo clinico. "[i % 44]
            }
        })
        .collect()
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

fn adulterado<T: std::fmt::Debug>(r: Result<T, DiscoError>) {
    assert!(
        matches!(r, Err(DiscoError::Adulterado)),
        "expected a refused read, got {r:?}"
    );
}

#[test]
fn what_goes_in_comes_back_at_every_size() {
    let d = tempfile::tempdir().unwrap();
    let disco = Disco::abrir(&d.path().join("rascunho")).unwrap();
    for n in [0, 1, 4096, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE + 7] {
        let bytes = texto(n, n as u8);
        let r = disco.gravar(&bytes).unwrap();
        assert_eq!(
            disco.ler(&r).unwrap().as_slice(),
            bytes.as_slice(),
            "size {n}"
        );
        disco.apagar(r).unwrap();
    }
    assert_eq!(disco.quantos().unwrap(), 0);
}

#[test]
fn nothing_on_disk_is_in_clear() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    let disco = Disco::abrir(&dir).unwrap();
    let bytes = texto(3 * PIECE, 1);
    let _r = disco.gravar(&bytes).unwrap();
    let needle = b"segredo clinico";
    for f in files(&dir) {
        let raw = fs::read(&f).unwrap();
        assert!(
            !raw.windows(needle.len()).any(|w| w == needle),
            "clear text in {}",
            f.display()
        );
    }
}

#[test]
fn any_changed_byte_is_caught() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    let disco = Disco::abrir(&dir).unwrap();
    let r = disco.gravar(&texto(PIECE + 100, 2)).unwrap();
    let path = dir.join(r.nome());
    let good = fs::read(&path).unwrap();
    // The marker, the count, a length, the nonce, the middle, the last tag.
    for at in [0, 5, 9, 12, 40, good.len() / 2, good.len() - 1] {
        let mut bad = good.clone();
        bad[at] ^= 0x01;
        fs::write(&path, &bad).unwrap();
        adulterado(disco.ler(&r));
    }
    fs::write(&path, &good).unwrap();
    assert!(disco.ler(&r).is_ok());
}

/// Splits a file into its header and its pieces (length prefix included).
fn pieces(raw: &[u8]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let head = raw[..8].to_vec();
    let mut rest = &raw[8..];
    let mut out = Vec::new();
    while !rest.is_empty() {
        let len = u32::from_le_bytes(rest[..4].try_into().unwrap()) as usize;
        out.push(rest[..4 + len].to_vec());
        rest = &rest[4 + len..];
    }
    (head, out)
}

#[test]
fn pieces_cannot_be_dropped_reordered_swapped_or_replayed() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    let disco = Disco::abrir(&dir).unwrap();
    let a = disco.gravar(&texto(3 * PIECE, 3)).unwrap();
    let b = disco.gravar(&texto(3 * PIECE, 4)).unwrap();
    let pa = dir.join(a.nome());
    let pb = dir.join(b.nome());
    let (head, ps) = pieces(&fs::read(&pa).unwrap());
    let (_, qs) = pieces(&fs::read(&pb).unwrap());
    let build = |head: &[u8], parts: &[&Vec<u8>]| {
        let mut v = head.to_vec();
        for p in parts {
            v.extend_from_slice(p);
        }
        v
    };
    // The last piece cut off, with the count left as it was.
    fs::write(&pa, build(&head, &[&ps[0], &ps[1]])).unwrap();
    adulterado(disco.ler(&a));
    // The last piece cut off and the count lowered to match.
    let mut two = head.clone();
    two[4..8].copy_from_slice(&2u32.to_le_bytes());
    fs::write(&pa, build(&two, &[&ps[0], &ps[1]])).unwrap();
    adulterado(disco.ler(&a));
    // Two pieces in the wrong order.
    fs::write(&pa, build(&head, &[&ps[1], &ps[0], &ps[2]])).unwrap();
    adulterado(disco.ler(&a));
    // A piece from another file in its place.
    fs::write(&pa, build(&head, &[&ps[0], &qs[1], &ps[2]])).unwrap();
    adulterado(disco.ler(&a));
    // A piece replayed in place of another.
    fs::write(&pa, build(&head, &[&ps[0], &ps[0], &ps[2]])).unwrap();
    adulterado(disco.ler(&a));
    // A whole other file under this one's name.
    fs::copy(&pb, &pa).unwrap();
    adulterado(disco.ler(&a));
    // Junk after the last piece.
    let mut extra = build(&head, &[&ps[0], &ps[1], &ps[2]]);
    extra.extend_from_slice(b"junk");
    fs::write(&pa, extra).unwrap();
    adulterado(disco.ler(&a));
}

#[test]
fn another_session_cannot_read_what_this_one_wrote() {
    let d = tempfile::tempdir().unwrap();
    let um = Disco::abrir(&d.path().join("um")).unwrap();
    let dois = Disco::abrir(&d.path().join("dois")).unwrap();
    let r = um.gravar(b"so a sessao que escreveu le").unwrap();
    fs::copy(um.dir().join(r.nome()), dois.dir().join(r.nome())).unwrap();
    adulterado(dois.ler(&r));
}

#[test]
fn a_crash_leaves_only_noise_and_the_next_session_wipes_it() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    let disco = Disco::abrir(&dir).unwrap();
    let r = disco.gravar(&texto(2 * PIECE, 5)).unwrap();
    // A crash: the process dies, the key with it, the files stay.
    std::mem::forget(disco);
    assert_eq!(files(&dir).len(), 1);
    let next = Disco::abrir(&dir).unwrap();
    assert_eq!(next.quantos().unwrap(), 0, "leftovers were not wiped");
    assert!(next.ler(&r).is_err());
}

#[test]
fn closing_the_disk_wipes_it() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    {
        let disco = Disco::abrir(&dir).unwrap();
        for i in 0..10 {
            disco.gravar(&texto(10_000, i)).unwrap();
        }
        assert_eq!(disco.quantos().unwrap(), 10);
    }
    assert!(files(&dir).is_empty());
}

#[cfg(unix)]
#[test]
fn a_planted_link_cannot_make_it_delete_anything_else() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    fs::create_dir(&dir).unwrap();
    let victim = d.path().join("tese.docx");
    fs::write(&victim, b"anos de trabalho").unwrap();
    // Links named like the disk's own files, one of them a temp file.
    let name = "0123456789abcdef0123456789abcdef";
    symlink(&victim, dir.join(name)).unwrap();
    symlink(&victim, dir.join(format!("{name}.tmp"))).unwrap();
    // And a file that is not the disk's.
    fs::write(dir.join("notas.txt"), b"de outra pessoa").unwrap();
    let disco = Disco::abrir(&dir).unwrap();
    assert_eq!(fs::read(&victim).unwrap(), b"anos de trabalho");
    assert!(!dir.join(name).exists() && fs::symlink_metadata(dir.join(name)).is_err());
    assert_eq!(fs::read(dir.join("notas.txt")).unwrap(), b"de outra pessoa");
    drop(disco);
    assert_eq!(fs::read(&victim).unwrap(), b"anos de trabalho");
}

#[cfg(unix)]
#[test]
fn a_scratch_folder_that_is_a_link_is_refused() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let elsewhere = d.path().join("documentos");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("0123456789abcdef0123456789abcdef"), b"meu").unwrap();
    let dir = d.path().join("rascunho");
    symlink(&elsewhere, &dir).unwrap();
    assert!(matches!(Disco::abrir(&dir), Err(DiscoError::Link)));
    assert_eq!(
        fs::read(elsewhere.join("0123456789abcdef0123456789abcdef")).unwrap(),
        b"meu"
    );
}

#[cfg(unix)]
#[test]
fn the_folder_is_private_to_this_user() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
    let _disco = Disco::abrir(&dir).unwrap();
    let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

#[test]
fn load_many_writers_at_once() {
    let d = tempfile::tempdir().unwrap();
    let disco = Arc::new(Disco::abrir(&d.path().join("rascunho")).unwrap());
    let started = Instant::now();
    let threads: Vec<_> = (0..8u8)
        .map(|t| {
            let disco = Arc::clone(&disco);
            std::thread::spawn(move || {
                let mut names = Vec::new();
                for i in 0..250usize {
                    let bytes = texto(4096 + (i * 977) % 60_000, t ^ i as u8);
                    let r = disco.gravar(&bytes).unwrap();
                    assert_eq!(disco.ler(&r).unwrap().as_slice(), bytes.as_slice());
                    names.push(r.nome());
                    if i % 3 == 0 {
                        disco.apagar(r).unwrap();
                    }
                }
                names
            })
        })
        .collect();
    let mut all = HashSet::new();
    for t in threads {
        for n in t.join().unwrap() {
            assert!(all.insert(n), "two files got the same name");
        }
    }
    assert_eq!(all.len(), 2000);
    assert_eq!(disco.quantos().unwrap(), 8 * (250 - 84));
    let big = texto(64 * PIECE, 9);
    let t = Instant::now();
    let r = disco.gravar(&big).unwrap();
    let w = t.elapsed();
    let t = Instant::now();
    assert_eq!(disco.ler(&r).unwrap().len(), big.len());
    println!(
        "CARGA 2000 arquivos em 8 linhas: {:?}; 64 MiB gravar {:?}, ler {:?}",
        started.elapsed() - w - t.elapsed(),
        w,
        t.elapsed()
    );
}
