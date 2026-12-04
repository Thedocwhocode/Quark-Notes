//! The first vaults a process opens, opened at the same moment from several
//! threads. SQLite marks itself ready before SQLCipher's own start-up has
//! run (SQLCipher starts in `SQLITE_EXTRA_INIT`, after the init mutex is
//! released): a second thread that asks in that window is told SQLite is
//! ready and keys its vault before SQLCipher can, and gets "An error
//! occurred with PRAGMA key or rekey" (the CI log of the desktop's cloud
//! tests showed SQLCipher's "sqlcipher not initialized"). The window opens
//! once per process, so each round runs in a fresh child process. It is
//! narrow: on a fast machine it may never open, and this test then passes
//! with or without `sqlcipher_ready`; on a busy CI runner it did open.

use std::process::Command;
use std::sync::{Arc, Barrier};

use qn_crypto::Key32;
use qn_store::Store;

const CHILD: &str = "QN_PRIMEIRA_ABERTURA";
const THREADS: usize = 16;
const ROUNDS: usize = 20;

/// The child's side: `THREADS` vaults keyed at once, as the process's very
/// first use of SQLite.
#[test]
#[ignore = "run by the_first_vaults_opened_at_once_all_open in a child process"]
fn primeira_abertura_filho() {
    if std::env::var(CHILD).is_err() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let start = Arc::new(Barrier::new(THREADS));
    // Every thread must be started before any is joined: they all wait at the
    // barrier, so joining while the iterator still spawns would wait forever.
    #[allow(
        clippy::needless_collect,
        reason = "the collect starts every thread before the first join"
    )]
    let handles: Vec<_> = (0..THREADS)
        .map(|i| {
            let start = Arc::clone(&start);
            let path = dir.path().join(format!("cofre-{i}.db"));
            std::thread::spawn(move || {
                let key = Key32::random().unwrap();
                start.wait();
                let store = Store::open(&path, &key).map_err(|e| e.to_string())?;
                store.set_meta("k", b"v").map_err(|e| e.to_string())?;
                Ok::<(), String>(())
            })
        })
        .collect();
    let failed: Vec<String> = handles
        .into_iter()
        .filter_map(|h| h.join().unwrap().err())
        .collect();
    assert!(
        failed.is_empty(),
        "{} of {THREADS} failed: {failed:?}",
        failed.len()
    );
}

#[test]
fn the_first_vaults_opened_at_once_all_open() {
    for round in 0..ROUNDS {
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "primeira_abertura_filho",
                "--ignored",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "round {round}: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
