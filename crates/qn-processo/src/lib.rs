//! How the app starts a copy of itself to do one job apart.
//!
//! Some jobs run in a child process: the PDF reader (`qn-leitor`), which
//! reads files from anyone, and the voice separator (`qn-voice`), whose
//! engine leaves sound in memory it does not erase. Each child is the app's
//! own program started again with a flag that names the job. Like a clean
//! room for a lab sample, the child gets nothing it does not need: no
//! environment from the app, a working folder nobody can plant code in,
//! and only pipes to talk through.

use std::path::Path;
use std::process::{Command, Stdio};

/// The command that starts `program` as the helper named by `flag`: an
/// empty environment (but for what the system needs to load the program),
/// a working folder nobody can write to, stdin and stdout piped and stderr
/// thrown away. The caller adds the job's own arguments after `flag`.
pub fn helper_command(program: &Path, flag: &str) -> Command {
    let mut command = Command::new(program);
    command
        .arg(flag)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    command.current_dir("/");
    // An AppImage finds the libraries it carries through this variable;
    // without it the helper would not even start. It names folders the app
    // itself already loads from.
    #[cfg(target_os = "linux")]
    if let Some(path) = std::env::var_os("LD_LIBRARY_PATH") {
        command.env("LD_LIBRARY_PATH", path);
    }
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        // Windows needs this to load its own libraries. The working folder
        // is the system one, which a user cannot write to: the working
        // folder is searched for libraries, so one anyone can write to
        // (like the temporary folder) could plant code in the helper.
        command.current_dir(Path::new(&root).join("System32"));
        command.env("SystemRoot", root);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn the_helper_gets_its_flag_first_and_none_of_the_apps_environment() {
        let mut command = helper_command(Path::new("quark-notes"), "--qn-ajudante");
        command.arg("job");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, [OsStr::new("--qn-ajudante"), OsStr::new("job")]);
        // Only what the system needs to load the program is passed on, and
        // passed on as set; everything else is cleared.
        for (name, value) in command.get_envs() {
            let name = name.to_string_lossy();
            assert!(
                name == "LD_LIBRARY_PATH" || name == "SystemRoot",
                "{name} reaches the helper"
            );
            assert!(value.is_some(), "{name} is set, not removed");
        }
        #[cfg(unix)]
        assert_eq!(command.get_current_dir(), Some(Path::new("/")));
    }

    #[test]
    fn a_program_that_is_not_there_fails_to_start() {
        // A path under a folder that is not there: nothing is created.
        let missing = Path::new("/qn-processo-pasta-que-nao-existe/programa");
        assert!(helper_command(missing, "--x").spawn().is_err());
    }
}
