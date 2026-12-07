//! Finding `clamd` from outside the crate: a daemon that answers well is
//! still refused when its socket, or a link on the way to it, stands where
//! another user could have put it. (The conversation itself, verdicts and
//! timeouts, is tested inside the crate against a pretend daemon.)
#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};

use qn_antivirus::Clamd;

/// A socket at `path` whose daemon says PONG to anything, as a look-alike
/// would.
fn answers_pong(path: &Path) {
    let listener = UnixListener::bind(path).expect("bind");
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 64];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"PONG\0");
        }
    });
}

/// A new folder `name` in `parent` with permission bits `mode`.
fn folder(parent: &Path, name: &str, mode: u32) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir(&dir).expect("dir");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).expect("chmod");
    dir
}

#[test]
fn a_daemon_that_answers_is_still_refused_in_a_folder_anyone_can_write_to() {
    let tmp = tempfile::tempdir().expect("dir");
    let open = folder(tmp.path(), "open", 0o777);
    let path = open.join("clamd.sock");
    answers_pong(&path);
    assert!(Clamd::at(&path).is_none());
    assert!(Clamd::at(&open.join("missing.sock")).is_none());
}

/// A folder where a socket can be trusted, with a daemon answering in its
/// `private` folder: every folder above a trusted socket must be safe, and
/// the system's temporary folder never is, so the build folder is tried,
/// then the home folder. With neither, the test fails and says why: a check
/// that cannot run is an error, never "nothing to check".
fn trusted_fixture() -> (tempfile::TempDir, PathBuf) {
    let bases = [
        Some(PathBuf::from(env!("CARGO_TARGET_TMPDIR"))),
        std::env::var_os("HOME").map(PathBuf::from),
    ];
    for base in bases.iter().flatten() {
        let Ok(tmp) = tempfile::tempdir_in(base) else {
            continue;
        };
        let target = folder(tmp.path(), "private", 0o700).join("clamd.sock");
        answers_pong(&target);
        if Clamd::at(&target).is_some() {
            return (tmp, target);
        }
    }
    panic!(
        "no folder with safe parents to hold a trusted socket (tried {bases:?}): \
         some folder above each is writable by its group or others, or owned by \
         another user"
    );
}

/// A link to a real, trusted socket is refused when the link itself stands
/// in a folder anyone can write to (anyone could point it elsewhere), and
/// accepted in a folder only this user can write to.
#[test]
fn a_link_where_anyone_could_swap_it_is_refused_even_to_a_trusted_socket() {
    let (tmp, target) = trusted_fixture();
    let open = folder(tmp.path(), "open", 0o777);
    let swappable = open.join("clamd.ctl");
    std::os::unix::fs::symlink(&target, &swappable).expect("link");
    assert!(Clamd::at(&swappable).is_none());
    let kept = folder(tmp.path(), "kept", 0o700).join("clamd.ctl");
    std::os::unix::fs::symlink(&target, &kept).expect("link");
    assert!(Clamd::at(&kept).is_some());
}
