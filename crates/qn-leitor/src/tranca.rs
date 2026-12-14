//! The kernel locks on the reader (Linux only), set once the whole file
//! has been read and before a byte of it is parsed.
//!
//! The resource limits in the crate root are the room's size: so much
//! memory, so much time. These are the locks on its doors and windows:
//!
//! - Landlock takes away every file system right (read, write, run, make,
//!   delete, anything the running kernel knows of), the network rights it
//!   knows of (TCP bind and connect only), and signals or abstract sockets
//!   reaching outside the reader. Other kinds of socket are seccomp's.
//!   No path is allowed, so not even a file already named can be opened.
//! - seccomp leaves only the system calls that parsing and answering need:
//!   memory (never executable), threads' futexes, time, randomness, the
//!   reply on stdout or a message on stderr, and exiting. Anything else,
//!   opening a file, a socket, a new process, comes back refused.
//!
//! Landlock works best effort: an older kernel enforces less of it or none,
//! and seccomp still holds; Landlock failing on a kernel that has it stops
//! the reader. seccomp must hold: a reader that cannot set it answers
//! nothing, and so does one on a processor seccompiler does not know (it
//! knows x86_64, aarch64 and riscv64).

use std::collections::BTreeMap;

use landlock::{ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, Scope};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter,
    SeccompRule, TargetArch,
};

/// The reader could not lock itself: Landlock failed on a kernel that has
/// it, the processor is one seccompiler does not know, or the seccomp
/// filter could not be built or installed.
#[derive(Debug)]
pub struct LockError;

/// What Landlock did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landlock {
    /// The ruleset holds, all of it or what the kernel knows of.
    Enforced,
    /// The kernel has no Landlock (not built in, or not turned on).
    Unsupported,
}

/// Locks the calling thread (the reader's only one): Landlock first, then
/// seccomp, which must hold. A kernel without
/// Landlock, or with less of it, is no reason to stop; Landlock failing on
/// a kernel that has it is, since something is wrong with the reader.
pub fn lock_down() -> Result<Landlock, LockError> {
    // Landlock's own calls are not on seccomp's list, so it goes first.
    let status = landlock_all_out().map_err(|_| LockError)?;
    let landlock = match (status.landlock, status.ruleset) {
        (landlock::LandlockStatus::Available { .. }, landlock::RulesetStatus::NotEnforced) => {
            return Err(LockError);
        }
        (landlock::LandlockStatus::Available { .. }, _) => Landlock::Enforced,
        _ => Landlock::Unsupported,
    };
    let arch = TargetArch::try_from(std::env::consts::ARCH).map_err(|_| LockError)?;
    let filter = seccomp_filter(arch).map_err(|_| LockError)?;
    seccompiler::apply_filter(&filter).map_err(|_| LockError)?;
    Ok(landlock)
}

/// A Landlock ruleset that handles every right the newest ABI this crate
/// knows of names, with no rule granting any of them back.
fn landlock_all_out() -> Result<landlock::RestrictionStatus, landlock::RulesetError> {
    let abi = ABI::V10;
    Ruleset::default()
        .handle_access(AccessFs::from_all(abi))?
        .handle_access(AccessNet::from_all(abi))?
        .scope(Scope::from_all(abi))?
        .create()?
        .restrict_self()
}

/// The seccomp filter: the listed calls allowed (some only with the
/// arguments shown), every other one refused with "operation not
/// permitted".
fn seccomp_filter(arch: TargetArch) -> Result<BpfProgram, seccompiler::BackendError> {
    let to_stdout_or_stderr = vec![
        SeccompRule::new(vec![SeccompCondition::new(
            0,
            SeccompCmpArgLen::Dword,
            SeccompCmpOp::Eq,
            1,
        )?])?,
        SeccompRule::new(vec![SeccompCondition::new(
            0,
            SeccompCmpArgLen::Dword,
            SeccompCmpOp::Eq,
            2,
        )?])?,
    ];
    // Memory may be mapped, or have its protection changed, never as code
    // (the third argument of both calls is the protection). Typst grows its
    // stack for deep documents on a fresh mapping with a guard page made
    // inaccessible with `mprotect`.
    let exec = libc::PROT_EXEC as u64;
    let never_executable = || -> Result<Vec<SeccompRule>, seccompiler::BackendError> {
        Ok(vec![SeccompRule::new(vec![SeccompCondition::new(
            2,
            SeccompCmpArgLen::Dword,
            SeccompCmpOp::MaskedEq(exec),
            0,
        )?])?])
    };
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> = BTreeMap::new();
    rules.insert(libc::SYS_write, to_stdout_or_stderr);
    rules.insert(libc::SYS_mmap, never_executable()?);
    rules.insert(libc::SYS_mprotect, never_executable()?);
    for call in [
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_brk,
        libc::SYS_madvise,
        libc::SYS_futex,
        libc::SYS_clock_gettime,
        libc::SYS_getrandom,
        libc::SYS_sched_yield,
        libc::SYS_rt_sigreturn,
        libc::SYS_rt_sigprocmask,
        libc::SYS_sigaltstack,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ] {
        rules.insert(call, Vec::new());
    }
    let refused = SeccompAction::Errno(libc::EPERM as u32);
    SeccompFilter::new(rules, refused, SeccompAction::Allow, arch)?.try_into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The variable that turns a copy of this test binary into the locked
    /// side of [`a_locked_reader_cannot_open_write_or_start_anything`].
    const LOCKED_SIDE: &str = "QN_LEITOR_PROVA_TRANCADA";

    #[test]
    fn the_filter_builds_for_this_processor() {
        if let Ok(arch) = TargetArch::try_from(std::env::consts::ARCH) {
            assert!(seccomp_filter(arch).is_ok());
        }
    }

    #[test]
    fn a_locked_reader_cannot_open_write_or_start_anything() {
        if std::env::var_os(LOCKED_SIDE).is_some() {
            locked_side();
            return;
        }
        // Run this same test again in a child, as the locked side: the lock
        // holds for the rest of a thread's life, and the harness needs its
        // own threads free.
        // Only to run this same test binary again.
        // nosemgrep: rust.lang.security.current-exe.current-exe
        let me = std::env::current_exe().expect("test binary");
        let out = std::process::Command::new(me)
            .args([
                "--exact",
                "tranca::tests::a_locked_reader_cannot_open_write_or_start_anything",
                "--nocapture",
            ])
            .args(["--test-threads", "1"])
            .env(LOCKED_SIDE, "1")
            .output()
            .expect("child test");
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "the locked side failed:\n{text}");
        assert!(
            text.contains("TRANCADO_OK"),
            "the locked side did not run:\n{text}"
        );
    }

    /// Locks itself, then tries what a taken-over reader would: read a file
    /// it can name, write one, open a socket, start a program. Each must
    /// fail; memory and stdout must still work. (Executable memory cannot
    /// be asked for without unsafe code, which the workspace forbids; the
    /// filter's mmap and mprotect rules cover it.)
    fn locked_side() {
        // A file that surely exists (this test binary) and a name beside it
        // in the build folder, not in a folder other users can write to.
        // nosemgrep: rust.lang.security.current-exe.current-exe
        let existing = std::env::current_exe().expect("test binary");
        let scratch = existing.with_extension(format!("prova-{}", std::process::id()));
        // In the reader's order: its own limits first (one spare file
        // descriptor is all Landlock gets), then the locks.
        crate::limit_self_early().expect("limits");
        let landlock = lock_down().expect("lock");
        println!("landlock: {landlock:?}");
        assert!(std::fs::read(&existing).is_err(), "read a file");
        assert!(std::fs::write(&scratch, b"x").is_err(), "wrote a file");
        assert!(
            std::net::TcpListener::bind("127.0.0.1:0").is_err(),
            "opened a socket"
        );
        assert!(
            std::process::Command::new("/bin/true").status().is_err(),
            "started a program"
        );
        let still: Vec<u8> = vec![7; 8 * 1024 * 1024];
        assert_eq!(
            still.iter().map(|&b| u64::from(b)).sum::<u64>(),
            7 * 8 * 1024 * 1024
        );
        println!("TRANCADO_OK");
    }
}
