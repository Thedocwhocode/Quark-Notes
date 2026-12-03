//! The scratch disk under use, under load and under attack: someone with
//! the disk in hand (a stolen laptop, a backup, a crash left behind) and
//! someone who can plant files and links in the folder.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use qn_disco::{Disco, DiscoError, PIECE};

/// The vault these disks belong to.
const DONO: [u8; 16] = [7; 16];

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
    let disco = Disco::abrir(&d.path().join("rascunho"), &DONO).unwrap();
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
    let disco = Disco::abrir(&dir, &DONO).unwrap();
    let bytes = texto(3 * PIECE, 1);
    let _r = disco.gravar(&bytes).unwrap();
    let needle = b"segredo clinico";
    for f in files(disco.dir()) {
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
    let disco = Disco::abrir(&dir, &DONO).unwrap();
    let r = disco.gravar(&texto(PIECE + 100, 2)).unwrap();
    let path = disco.dir().join(r.nome());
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
    let disco = Disco::abrir(&dir, &DONO).unwrap();
    let a = disco.gravar(&texto(3 * PIECE, 3)).unwrap();
    let b = disco.gravar(&texto(3 * PIECE, 4)).unwrap();
    let pa = disco.dir().join(a.nome());
    let pb = disco.dir().join(b.nome());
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
    let um = Disco::abrir(&d.path().join("um"), &DONO).unwrap();
    let dois = Disco::abrir(&d.path().join("dois"), &DONO).unwrap();
    let r = um.gravar(b"so a sessao que escreveu le").unwrap();
    fs::copy(um.dir().join(r.nome()), dois.dir().join(r.nome())).unwrap();
    adulterado(dois.ler(&r));
}

/// The exit status the crashing child leaves with.
const CRASHED: i32 = 86;
const CHILD: &str = "QN_DISCO_QUEDA";

/// The crashing side: opens the disk, writes, says where, and dies on the
/// spot, with nothing run on the way out (the lock goes with the process).
#[test]
#[ignore = "run by a_crash_leaves_only_noise_and_the_next_session_wipes_it"]
fn queda_filho() {
    let Ok(dir) = std::env::var(CHILD) else {
        return;
    };
    let disco = Disco::abrir(Path::new(&dir), &DONO).unwrap();
    let r = disco.gravar(&texto(2 * PIECE, 5)).unwrap();
    println!("DEIXOU {}", disco.dir().join(r.nome()).display());
    // Leaves without dropping anything, like a crash, but with an exit
    // status of its own and no core dump: a dump taken now would copy the
    // open session's memory to somewhere this test does not clean.
    std::process::exit(CRASHED);
}

/// Runs `queda_filho` in a process of its own and returns the file it
/// left behind.
fn crash_in_child(dir: &Path) -> PathBuf {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "queda_filho", "--nocapture"])
        .env(CHILD, dir)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(CRASHED),
        "the child did not stop where it was meant to: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let left = stdout
        .lines()
        .find_map(|l| l.strip_prefix("DEIXOU "))
        .unwrap_or_else(|| panic!("the child said nothing: {stdout}"));
    PathBuf::from(left)
}

#[test]
fn a_crash_leaves_only_noise_and_the_next_session_wipes_it() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    // A crash: the process dies, the key with it, the files stay.
    let left = crash_in_child(&dir);
    assert!(left.exists());
    let needle = b"segredo clinico";
    let raw = fs::read(&left).unwrap();
    assert!(!raw.windows(needle.len()).any(|w| w == needle));
    let next = Disco::abrir(&dir, &DONO).unwrap();
    assert!(!left.exists(), "leftovers were not wiped");
    assert!(
        !left.parent().unwrap().exists(),
        "the dead session's folder stayed"
    );
    assert_eq!(next.quantos().unwrap(), 0);
}

#[test]
fn two_disks_on_one_folder_leave_each_other_alone() {
    // Two windows on one vault share its scratch folder.
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    let a = Disco::abrir(&dir, &DONO).unwrap();
    let ra = a.gravar(&texto(PIECE + 5, 7)).unwrap();
    let b = Disco::abrir(&dir, &DONO).unwrap();
    assert_ne!(a.dir(), b.dir());
    assert_eq!(
        a.ler(&ra).unwrap().len(),
        PIECE + 5,
        "the second disk wiped the first"
    );
    let rb = b.gravar(b"do segundo").unwrap();
    drop(b);
    assert_eq!(
        a.ler(&ra).unwrap().len(),
        PIECE + 5,
        "closing the second wiped the first"
    );
    let c = Disco::abrir(&dir, &DONO).unwrap();
    assert!(c.ler(&rb).is_err());
    assert_eq!(a.quantos().unwrap(), 1);
    drop((a, c));
    assert!(files(&dir).is_empty());
}

#[test]
fn a_claim_of_zero_pieces_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let disco = Disco::abrir(&d.path().join("rascunho"), &DONO).unwrap();
    let r = disco.gravar(b"").unwrap();
    assert!(disco.ler(&r).unwrap().is_empty());
    fs::write(disco.dir().join(r.nome()), b"QND1\0\0\0\0").unwrap();
    adulterado(disco.ler(&r));
}

#[test]
fn closing_the_disk_wipes_it() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    {
        let disco = Disco::abrir(&dir, &DONO).unwrap();
        for i in 0..10 {
            disco.gravar(&texto(10_000, i)).unwrap();
        }
        assert_eq!(disco.quantos().unwrap(), 10);
    }
    assert!(files(&dir).is_empty());
}

/// A leftover session folder, as a crash leaves it: its lock is free.
#[cfg(unix)]
fn stale_session(dir: &Path, id: &str) -> PathBuf {
    let s = dir.join(format!("s{id}"));
    fs::create_dir_all(&s).unwrap();
    fs::write(s.join("lock"), DONO).unwrap();
    s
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
    let name = "0123456789abcdef0123456789abcdef";
    // In a leftover session: links named like the disk's own files, one of
    // them a temp file, and a hard link, which writing over would ruin.
    let stale = stale_session(&dir, &"1".repeat(32));
    symlink(&victim, stale.join(name)).unwrap();
    symlink(&victim, stale.join(format!("{name}.tmp"))).unwrap();
    fs::hard_link(&victim, stale.join("fedcba9876543210fedcba9876543210")).unwrap();
    // A session folder that is a link to somewhere else, with a file named
    // like ours there and a free marker of this very vault: following the
    // link would make it a leftover to wipe, so only refusing it keeps it.
    let elsewhere = d.path().join("documentos");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("lock"), DONO).unwrap();
    fs::write(elsewhere.join(name), b"meu").unwrap();
    symlink(&elsewhere, dir.join(format!("s{}", "2".repeat(32)))).unwrap();
    // And files that are not the disk's.
    fs::write(dir.join("notas.txt"), b"de outra pessoa").unwrap();
    fs::write(dir.join(name), b"tambem de outra pessoa").unwrap();
    let disco = Disco::abrir(&dir, &DONO).unwrap();
    assert_eq!(fs::read(&victim).unwrap(), b"anos de trabalho");
    assert!(!stale.exists(), "the leftover session stayed");
    assert_eq!(fs::read(elsewhere.join(name)).unwrap(), b"meu");
    assert_eq!(fs::read(dir.join("notas.txt")).unwrap(), b"de outra pessoa");
    assert_eq!(fs::read(dir.join(name)).unwrap(), b"tambem de outra pessoa");
    drop(disco);
    assert_eq!(fs::read(&victim).unwrap(), b"anos de trabalho");
    assert_eq!(fs::read(elsewhere.join(name)).unwrap(), b"meu");
}

#[cfg(unix)]
#[test]
fn a_planted_pipe_does_not_hang_the_opening() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    let stale = stale_session(&dir, &"3".repeat(32));
    let pipe = stale.join("0123456789abcdef0123456789abcdef");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .expect("mkfifo is needed for this test");
    assert!(made.success());
    // Opened the plain way, a pipe would block until someone reads it: a
    // hang reads here as a failure, not as a test that never ends.
    let (tx, rx) = std::sync::mpsc::channel();
    let d2 = dir.clone();
    std::thread::spawn(move || tx.send(Disco::abrir(&d2, &DONO).map(drop).is_ok()));
    let opened = rx
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("opening hung on a planted pipe");
    assert!(opened);
    assert!(fs::symlink_metadata(&pipe).is_err());
}

#[cfg(unix)]
#[test]
fn moving_the_folder_and_planting_a_link_after_opening_changes_nothing() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let parent = d.path().join("cofre");
    let disco = Disco::abrir(&parent.join("rascunho"), &DONO).unwrap();
    let r = disco.gravar(&texto(10_000, 8)).unwrap();
    // The vault folder moves away and a link to somewhere else takes its
    // name, with a leftover-looking session there.
    let moved = d.path().join("cofre-movido");
    fs::rename(&parent, &moved).unwrap();
    let elsewhere = d.path().join("documentos");
    fs::create_dir_all(elsewhere.join("rascunho")).unwrap();
    symlink(&elsewhere, &parent).unwrap();
    let name = "0123456789abcdef0123456789abcdef";
    let bait = stale_session(&elsewhere.join("rascunho"), &"4".repeat(32));
    fs::write(bait.join(name), b"meu").unwrap();
    // The disk keeps working in the folder it opened.
    assert_eq!(disco.ler(&r).unwrap().len(), 10_000);
    let r2 = disco.gravar(b"depois").unwrap();
    assert_eq!(disco.ler(&r2).unwrap().as_slice(), b"depois");
    assert_eq!(disco.quantos().unwrap(), 2);
    drop(disco);
    assert_eq!(fs::read(bait.join(name)).unwrap(), b"meu");
    assert!(files(&moved.join("rascunho")).is_empty());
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
    assert!(matches!(Disco::abrir(&dir, &DONO), Err(DiscoError::Link)));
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
    let _disco = Disco::abrir(&dir, &DONO).unwrap();
    let mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
}

#[test]
fn load_many_writers_at_once() {
    let d = tempfile::tempdir().unwrap();
    let disco = Arc::new(Disco::abrir(&d.path().join("rascunho"), &DONO).unwrap());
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

#[cfg(unix)]
#[test]
fn another_vaults_leftovers_are_left_alone_even_through_a_link_set_before_opening() {
    use std::os::unix::fs::symlink;
    // CodeRabbit on PR 53: the path to the vault resolves its links once,
    // at opening; a link planted along it before then leads to another
    // folder. Whatever is there, only this vault's own leftovers go.
    let d = tempfile::tempdir().unwrap();
    let other = d.path().join("outro-cofre");
    let theirs = other.join("rascunho");
    let name = "0123456789abcdef0123456789abcdef";
    let bait = theirs.join(format!("s{}", "5".repeat(32)));
    fs::create_dir_all(&bait).unwrap();
    fs::write(bait.join("lock"), [9u8; 16]).unwrap();
    fs::write(bait.join(name), b"do outro cofre").unwrap();
    // A session of ours that crashed there too, and one closed half way.
    let ours = stale_session(&theirs, &"6".repeat(32));
    fs::write(ours.join(name), b"ruido").unwrap();
    let half = theirs.join(format!("s{}", "7".repeat(32)));
    fs::create_dir(&half).unwrap();
    let alias = d.path().join("atalho");
    symlink(&other, &alias).unwrap();
    let disco = Disco::abrir(&alias.join("rascunho"), &DONO).unwrap();
    assert_eq!(fs::read(bait.join(name)).unwrap(), b"do outro cofre");
    assert_eq!(fs::read(bait.join("lock")).unwrap(), [9u8; 16]);
    assert!(!ours.exists(), "our own leftover stayed");
    assert!(!half.exists(), "an empty session folder stayed");
    drop(disco);
    assert_eq!(fs::read(bait.join(name)).unwrap(), b"do outro cofre");
}

#[test]
fn a_lockless_session_with_files_in_it_is_not_entered() {
    // A session closed half way has no files left; one that has files and
    // no lock was not made by this disk, and nothing in it is touched.
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("rascunho");
    let odd = dir.join(format!("s{}", "8".repeat(32)));
    fs::create_dir_all(&odd).unwrap();
    let name = "0123456789abcdef0123456789abcdef";
    fs::write(odd.join(name), b"sem trava").unwrap();
    let _disco = Disco::abrir(&dir, &DONO).unwrap();
    assert_eq!(fs::read(odd.join(name)).unwrap(), b"sem trava");
}

/// CodeRabbit on PR 53: a process of the same user copies a vault's marker
/// into a decoy session and points the scratch folder's parent there
/// before the next opening. The sweep takes the decoy for a leftover, and
/// all it can remove are names planted there: a link loses only its own
/// name, and a file with another name elsewhere is not written over.
#[cfg(unix)]
#[test]
fn a_copied_marker_behind_a_redirected_folder_costs_only_what_was_planted() {
    use std::os::unix::fs::symlink;
    let d = tempfile::tempdir().unwrap();
    let real = d.path().join("cofre");
    drop(Disco::abrir(&real.join("rascunho"), &DONO).unwrap());
    let victim = d.path().join("tese.docx");
    fs::write(&victim, b"anos de trabalho").unwrap();
    // The decoy, with the copied marker and names like the disk's own.
    let decoy = d.path().join("isca");
    let s = decoy.join("rascunho").join(format!("s{}", "9".repeat(32)));
    fs::create_dir_all(&s).unwrap();
    fs::write(s.join("lock"), DONO).unwrap();
    symlink(&victim, s.join("0".repeat(32))).unwrap();
    fs::hard_link(&victim, s.join("1".repeat(32))).unwrap();
    // The vault's folder now leads to the decoy.
    let via = d.path().join("atalho");
    symlink(&decoy, &via).unwrap();
    drop(Disco::abrir(&via.join("rascunho"), &DONO).unwrap());
    assert_eq!(fs::read(&victim).unwrap(), b"anos de trabalho");
}
