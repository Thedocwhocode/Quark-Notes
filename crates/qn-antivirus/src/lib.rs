//! The optional check with the antivirus the computer already has (phase
//! 14, deliverable 6), asked before a copy of an attachment leaves the
//! vault for the Downloads folder.
//!
//! Think of it as asking the building's own security guard to look at a
//! parcel before it goes out the door: the app brings no guard of its own,
//! it only knows how to knock on the door of the one that is there.
//!
//! - **ClamAV** (Linux and macOS): the `clamd` daemon, reached through its
//!   local socket. The file never leaves the computer. Only a socket in a
//!   folder no other user can write to is trusted, so another program
//!   cannot pose as the guard and read the file.
//! - **Microsoft Defender** (Windows): `MpCmdRun.exe` on a private copy of
//!   the file. Depending on how sample submission and cloud protection are
//!   set, Defender may send the file to Microsoft for analysis, so
//!   [`Scanner::may_send_away`] says whether that can happen, and the app
//!   asks before each check when it can. Defender is used only when it is
//!   the antivirus at work, not in the passive mode another antivirus puts
//!   it in.
//!
//! No crate is needed: both conversations are written here with the
//! standard library alone.

#[cfg(unix)]
mod clamd;
mod defender;

use std::path::Path;

#[cfg(unix)]
pub use clamd::Clamd;
pub use defender::{Defender, sweep};

/// The antivirus found on this computer.
#[derive(Debug)]
pub enum Scanner {
    /// ClamAV's `clamd`, through its local socket.
    #[cfg(unix)]
    Clamav(Clamd),
    /// Microsoft Defender's command-line scanner.
    Defender(Defender),
}

/// What the antivirus said about a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing found.
    Clean,
    /// Marked as malicious, with the signature's name when the scanner
    /// gave one.
    Flagged(Option<String>),
    /// Defender's one answer for both "found something it did not remove"
    /// and "could not finish the scan": it does not tell the two apart.
    Doubtful,
    /// The file was not checked.
    Unchecked(Unchecked),
}

/// Why a file was not checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unchecked {
    /// Larger than the antivirus takes (ClamAV's `StreamMaxLength`).
    TooBig,
    /// The antivirus could not be reached, did not answer in time, or
    /// answered something else.
    Failed,
}

/// The antivirus on this computer, if one the app knows how to ask is
/// installed and running: ClamAV first, then Defender. `scratch` is a
/// folder of the app's own, used only by Defender (made, private, when it
/// is needed): ClamAV takes the file through its socket and needs none.
pub fn find(scratch: &Path) -> Option<Scanner> {
    #[cfg(unix)]
    if let Some(c) = Clamd::find() {
        return Some(Scanner::Clamav(c));
    }
    Defender::find(scratch).map(Scanner::Defender)
}

impl Scanner {
    /// The antivirus' name, as the window shows it.
    pub fn name(&self) -> &'static str {
        match self {
            #[cfg(unix)]
            Scanner::Clamav(_) => "ClamAV",
            Scanner::Defender(_) => "Microsoft Defender",
        }
    }

    /// Whether checking a file may send it off the computer (Defender's
    /// sample submission); ClamAV never does.
    pub fn may_send_away(&self) -> bool {
        match self {
            #[cfg(unix)]
            Scanner::Clamav(_) => false,
            Scanner::Defender(d) => d.may_send_away(),
        }
    }

    /// Asks the antivirus about `bytes`. Defender reads files, not
    /// streams, so it gets a copy in `scratch`, removed afterwards; give it
    /// a folder of the app's own (see [`sweep`]), not a shared one. ClamAV
    /// does not touch `scratch`.
    pub fn scan(&self, bytes: &[u8], scratch: &Path) -> Verdict {
        match self {
            #[cfg(unix)]
            Scanner::Clamav(c) => c.scan(bytes),
            Scanner::Defender(d) => d.scan(bytes, scratch),
        }
    }
}
