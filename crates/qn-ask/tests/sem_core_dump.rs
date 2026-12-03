//! A crash leaves no core file written by the kernel, in the app or in
//! anything it starts, and a started program cannot turn core files back
//! on. Where crashes go to a collector program instead, the zero limit is
//! the collector's to honour, and the test checks the one thing the kernel
//! itself enforces there: this process is not dumpable at all. Its own
//! test binary, because the limit stays for the whole process.

#![cfg(unix)]

use std::process::Command;

fn sh(script: &str, dir: &std::path::Path) -> std::process::Output {
    Command::new("sh")
        .arg("-c")
        .arg(script)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn no_core_file_after_a_crash_and_no_way_back() {
    let dir = tempfile::tempdir().unwrap();

    // Where crashes go. Not being able to read it fails the test.
    #[cfg(target_os = "linux")]
    let pattern = std::fs::read_to_string("/proc/sys/kernel/core_pattern")
        .expect("/proc/sys/kernel/core_pattern must be readable for this test");
    #[cfg(target_os = "linux")]
    let piped = pattern.trim_start().starts_with('|');
    #[cfg(target_os = "linux")]
    assert_eq!(qn_ask::sidecar::crash_collector(), piped);
    #[cfg(target_os = "linux")]
    assert!(
        piped || !pattern.contains('/'),
        "core files go to a fixed folder ({pattern:?}); this test only knows how to look in the working directory"
    );

    // Control: where the system writes plain core files in the working
    // directory, a crash before the limit does leave one, so the check
    // after it means something.
    #[cfg(target_os = "linux")]
    if !piped {
        let control = tempfile::tempdir().unwrap();
        sh(
            "ulimit -c unlimited 2>/dev/null; kill -SEGV $$",
            control.path(),
        );
        assert!(
            std::fs::read_dir(control.path()).unwrap().next().is_some(),
            "the control crash left no core file"
        );
    }

    assert!(qn_ask::sidecar::forbid_core_files());
    assert_eq!(
        nix::sys::resource::getrlimit(nix::sys::resource::Resource::RLIMIT_CORE).unwrap(),
        (0, 0)
    );

    // A program started from here inherits both limits.
    let out = sh("ulimit -c; ulimit -H -c", dir.path());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "0\n0\n");

    // Attack: a compromised child tries to raise them again and cannot,
    // soft or hard.
    for raise in [
        "ulimit -c unlimited",
        "ulimit -H -c unlimited",
        "ulimit -c 1",
    ] {
        let out = sh(&format!("{raise} 2>/dev/null && echo raised"), dir.path());
        assert!(
            !String::from_utf8_lossy(&out.stdout).contains("raised"),
            "{raise} went through"
        );
    }

    // Children crash on purpose, with the signals that dump core; none
    // leaves a core file where the system would write one.
    for sig in ["SEGV", "ABRT", "QUIT", "BUS"] {
        let out = sh(&format!("kill -{sig} $$"), dir.path());
        assert!(!out.status.success());
    }
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "core files left: {left:?}");

    // With a collector, the kernel ignores the zero limit and hands the
    // crash over: what the collector keeps of a started program is its own
    // choice, and the app promises nothing about it. What the kernel does
    // enforce is that a process marked not dumpable is never handed over,
    // and the app marks itself so at start.
    #[cfg(target_os = "linux")]
    if piped {
        assert!(qn_ask::sidecar::harden_process().memory_closed);
        assert!(!nix::sys::prctl::get_dumpable().unwrap());
    }

    // On Linux the kernel's own view of a child agrees.
    #[cfg(target_os = "linux")]
    {
        let out = sh("grep 'Max core file size' /proc/$$/limits", dir.path());
        let line = String::from_utf8_lossy(&out.stdout);
        let fields: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(&fields[4..6], ["0", "0"], "{line}");
    }
}
