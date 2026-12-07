//! Finding `clamd` from outside the crate: a daemon that answers well is
//! still refused when its socket stands where another user could have put
//! it. (The conversation itself, verdicts and timeouts, is tested inside
//! the crate against a pretend daemon.)
#![cfg(unix)]

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;

use qn_antivirus::Clamd;

#[test]
fn a_daemon_that_answers_is_still_refused_in_a_folder_anyone_can_write_to() {
    let tmp = tempfile::tempdir().expect("dir");
    let open = tmp.path().join("open");
    std::fs::create_dir(&open).expect("dir");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).expect("chmod");
    let path = open.join("clamd.sock");
    let listener = UnixListener::bind(&path).expect("bind");
    // Says PONG to anything, as a look-alike would.
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 64];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"PONG\0");
        }
    });
    assert!(Clamd::at(&path).is_none());
    assert!(Clamd::at(&open.join("missing.sock")).is_none());
}
