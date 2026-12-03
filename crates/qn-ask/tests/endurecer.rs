//! The app closes its own memory to other programs of the same user
//! (Linux). Its own test binary, because the switch stays on for the
//! whole process.

#![cfg(any(target_os = "linux", target_os = "android"))]

use std::process::Command;

/// The effective user of this process, from its status file.
fn euid() -> u32 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("Uid:")).unwrap();
    line.split_whitespace().nth(2).unwrap().parse().unwrap()
}

#[test]
fn after_hardening_another_program_cannot_read_the_apps_environment() {
    let me = std::process::id();
    let path = format!("/proc/{me}/environ");
    // Before: a program of the same user reads it.
    assert!(
        Command::new("cat")
            .arg(&path)
            .output()
            .unwrap()
            .status
            .success()
    );

    let h = qn_ask::sidecar::harden_process();
    assert!(h.memory_closed && h.no_core_files, "{h:?}");
    assert!(!nix::sys::prctl::get_dumpable().unwrap());
    // The process's memory and environment entries now belong to root.
    use std::os::unix::fs::MetadataExt;
    assert_eq!(std::fs::metadata(&path).unwrap().uid(), 0);
    assert_eq!(
        std::fs::metadata(format!("/proc/{me}/mem")).unwrap().uid(),
        0
    );
    // The app itself still finds its own program.
    assert!(std::env::current_exe().is_ok());

    // Root reads everything; for anyone else the door is now shut.
    if euid() != 0 {
        let out = Command::new("cat").arg(&path).output().unwrap();
        assert!(
            !out.status.success(),
            "outro programa leu o ambiente do app"
        );
    }
}
