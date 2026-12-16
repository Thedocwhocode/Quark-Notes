//! The Whisper models and the voice detector: where each file comes from,
//! what it must hash to, and where it lives on this computer.
//!
//! Nothing is shipped with the app. The user picks a size once; the app
//! downloads that file from a pinned commit, checks its SHA-256 against the
//! value written here and only then moves it into place. A file that fails
//! the check is deleted, never loaded.

use crate::{Result, VoiceError};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// Where a file is published. Either way its SHA-256 is pinned here, so
/// what arrives is checked before it is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// A Hugging Face repository at a commit: the file behind the URL can
    /// never change.
    HuggingFace,
    /// A file attached to a GitHub release, by its tag. A tag can be moved,
    /// so here the pinned checksum alone guards the file: one replaced
    /// upstream fails the check and is never loaded.
    GitHubRelease,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    pub host: Host,
    pub repo: &'static str,
    /// A commit on Hugging Face; the release's tag on GitHub.
    pub revision: &'static str,
    pub name: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

/// A Whisper model the user can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct WhisperModel {
    pub id: &'static str,
    /// What the settings dialog calls it.
    pub label: &'static str,
    pub note: &'static str,
    #[serde(skip)]
    pub file: RemoteFile,
}

/// All whisper.cpp models are MIT licensed, like the Whisper weights.
const WHISPER_REPO: &str = "ggerganov/whisper.cpp";
// Pinned on 2026-11-30 from the CI job "voz", which prints the commit and the checksums.
const WHISPER_REV: &str = "5359861c739e955e79d9a303bcbc70fb988958b1";

pub const BASE: WhisperModel = WhisperModel {
    id: "base-q5_1",
    label: "Leve",
    note: "Para computadores modestos. Erra mais nomes próprios.",
    file: RemoteFile {
        host: Host::HuggingFace,
        repo: WHISPER_REPO,
        revision: WHISPER_REV,
        name: "ggml-base-q5_1.bin",
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        bytes: 59_707_625,
    },
};

pub const SMALL: WhisperModel = WhisperModel {
    id: "small-q5_1",
    label: "Equilibrado",
    note: "O padrão: bom português num notebook comum.",
    file: RemoteFile {
        host: Host::HuggingFace,
        repo: WHISPER_REPO,
        revision: WHISPER_REV,
        name: "ggml-small-q5_1.bin",
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        bytes: 190_085_487,
    },
};

pub const TURBO: WhisperModel = WhisperModel {
    id: "large-v3-turbo-q5_0",
    label: "Preciso",
    note: "Para máquinas fortes. Mais lento sem placa de vídeo.",
    file: RemoteFile {
        host: Host::HuggingFace,
        repo: WHISPER_REPO,
        revision: WHISPER_REV,
        name: "ggml-large-v3-turbo-q5_0.bin",
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        bytes: 574_041_195,
    },
};

pub const MODELS: &[WhisperModel] = &[BASE, SMALL, TURBO];
pub const DEFAULT: &str = SMALL.id;

/// Silero voice activity detection (MIT), in whisper.cpp's format. It
/// tells Whisper where nobody is talking, so it does not invent words
/// there. Tiny, and always downloaded with the model.
pub const VAD: RemoteFile = RemoteFile {
    host: Host::HuggingFace,
    repo: "ggml-org/whisper-vad",
    revision: "9ffd54a1e1ee413ddf265af9913beaf518d1639b",
    name: "ggml-silero-v5.1.2.bin",
    sha256: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
    bytes: 885_098,
};

/// CAM++ (3D-Speaker, Alibaba DAMO, Apache-2.0) in the ONNX form the
/// sherpa-onnx project (Apache-2.0) publishes. It turns a stretch of
/// speech into a voiceprint of 192 numbers, so the voices in a meeting's
/// system sound can be told apart (phase 20, deliverable 6b). Downloaded
/// only when the person asks for it in "Voz", and read by the pure-Rust
/// `tract` engine: no other program comes with it.
pub const VOICES: RemoteFile = RemoteFile {
    host: Host::GitHubRelease,
    repo: "k2-fsa/sherpa-onnx",
    // The release's own (misspelt) tag.
    revision: "speaker-recongition-models",
    name: "3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
    sha256: "53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b",
    bytes: 28_281_165,
};

/// The model with this id, if the app offers it.
pub fn find(id: &str) -> Option<&'static WhisperModel> {
    MODELS.iter().find(|m| m.id == id)
}

impl WhisperModel {
    /// The files this model needs: its weights and the voice detector.
    pub fn files(&self) -> [&RemoteFile; 2] {
        [&self.file, &VAD]
    }

    /// How much the model downloads: its weights and the voice detector together.
    pub fn bytes(&self) -> u64 {
        self.file.bytes + VAD.bytes
    }

    /// Whether every file the model needs is in `dir` with its expected size.
    pub fn is_installed(&self, dir: &Path) -> bool {
        self.files().iter().all(|f| f.is_installed(dir))
    }
}

impl RemoteFile {
    /// Where the file is downloaded from: its Hugging Face repository at a
    /// fixed commit, or the GitHub release that carries it.
    pub fn url(&self) -> String {
        match self.host {
            Host::HuggingFace => format!(
                "https://huggingface.co/{}/resolve/{}/{}",
                self.repo, self.revision, self.name
            ),
            Host::GitHubRelease => format!(
                "https://github.com/{}/releases/download/{}/{}",
                self.repo, self.revision, self.name
            ),
        }
    }

    /// Present with its expected size. Quick enough for every start;
    /// [`RemoteFile::verify`] reads every byte.
    pub fn is_installed(&self, dir: &Path) -> bool {
        std::fs::metadata(dir.join(self.name)).is_ok_and(|m| m.is_file() && m.len() == self.bytes)
    }

    /// Checks the file in `dir` byte by byte against its SHA-256; `NotInstalled` when
    /// it is missing, `Checksum` when it differs.
    pub fn verify(&self, dir: &Path) -> Result<()> {
        let path = dir.join(self.name);
        if !path.is_file() {
            return Err(VoiceError::NotInstalled);
        }
        let got = sha256_file(&path)?;
        if got != self.sha256 {
            return Err(VoiceError::Checksum {
                file: self.name.into(),
                got,
            });
        }
        Ok(())
    }
}

/// The SHA-256 of a file, in lower-case hex, read in 64 KiB pieces.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut r = BufReader::new(File::open(path)?);
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// Bytes as lower-case hex.
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Downloads the files that are missing or wrong into `dir`. `progress` is
/// called with (bytes done, bytes total) as the download moves.
#[cfg(feature = "baixar")]
pub fn download(
    files: &[&RemoteFile],
    dir: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let total: u64 = files.iter().map(|f| f.bytes).sum();
    let mut done = 0u64;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .build()
        .into();
    for f in files {
        let path = dir.join(f.name);
        if f.is_installed(dir) && sha256_file(&path)? == f.sha256 {
            done += f.bytes;
            progress(done, total);
            continue;
        }
        let part = dir.join(format!("{}.part", f.name));
        // Removes the half-written file on every early return (network cut,
        // full disk, wrong checksum); disarmed only once it is renamed.
        let guard = PartGuard(Some(part.clone()));
        let resp = agent
            .get(&f.url())
            .call()
            .map_err(|e| VoiceError::Download(e.to_string()))?;
        let mut body = resp.into_body().into_reader();
        let mut out = File::create(&part)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = body.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            done += n as u64;
            progress(done.min(total), total);
        }
        out.sync_all()?;
        drop(out);
        let got = hex(&h.finalize());
        if got != f.sha256 {
            return Err(VoiceError::Checksum {
                file: f.name.into(),
                got,
            });
        }
        std::fs::rename(&part, &path)?;
        guard.disarm();
    }
    Ok(())
}

/// Deletes a temporary download file when dropped, unless disarmed.
#[cfg(feature = "baixar")]
struct PartGuard(Option<std::path::PathBuf>);

#[cfg(feature = "baixar")]
impl PartGuard {
    /// Keeps the file: the guard no longer deletes it when dropped.
    fn disarm(mut self) {
        self.0 = None;
    }
}

#[cfg(feature = "baixar")]
impl Drop for PartGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "baixar")]
    #[test]
    fn part_guard_removes_the_file_unless_disarmed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let dropped = dir.join("a.part");
        std::fs::write(&dropped, b"x").unwrap();
        drop(PartGuard(Some(dropped.clone())));
        assert!(!dropped.exists());
        let kept = dir.join("b.part");
        std::fs::write(&kept, b"x").unwrap();
        PartGuard(Some(kept.clone())).disarm();
        assert!(kept.exists());
    }

    fn is_hex(s: &str, len: usize) -> bool {
        s.len() == len
            && s.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    }

    #[test]
    fn every_file_is_pinned_to_a_commit_a_checksum_and_a_size() {
        for f in MODELS.iter().map(|m| &m.file).chain([&VAD]) {
            assert_eq!(f.host, Host::HuggingFace, "{}", f.name);
            assert!(
                is_hex(f.revision, 40),
                "{}: revision {:?}",
                f.name,
                f.revision
            );
            assert!(is_hex(f.sha256, 64), "{}: sha256 {:?}", f.name, f.sha256);
            assert!(f.bytes > 0, "{}: size", f.name);
        }
    }

    #[test]
    fn the_voiceprint_model_comes_from_its_release_with_a_pinned_checksum() {
        assert_eq!(VOICES.host, Host::GitHubRelease);
        assert_eq!(
            VOICES.url(),
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx"
        );
        assert!(is_hex(VOICES.sha256, 64));
        assert_eq!(VOICES.bytes, 28_281_165);
    }

    #[test]
    fn the_default_is_a_listed_model_and_ids_are_unique() {
        assert!(find(DEFAULT).is_some());
        let mut ids: Vec<_> = MODELS.iter().map(|m| m.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), MODELS.len());
        assert!(find("nenhum").is_none());
    }

    #[test]
    fn urls_point_at_the_pinned_revision() {
        assert_eq!(
            SMALL.file.url(),
            format!(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/{WHISPER_REV}/ggml-small-q5_1.bin"
            )
        );
    }

    #[test]
    fn a_missing_or_altered_file_fails_verification() {
        let dir = tempfile::tempdir().unwrap();
        let f = RemoteFile {
            host: Host::HuggingFace,
            repo: "r",
            revision: "x",
            name: "a.bin",
            // sha256("abc")
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            bytes: 3,
        };
        assert!(matches!(
            f.verify(dir.path()),
            Err(VoiceError::NotInstalled)
        ));
        std::fs::write(dir.path().join("a.bin"), b"abc").unwrap();
        assert!(f.is_installed(dir.path()));
        f.verify(dir.path()).unwrap();
        std::fs::write(dir.path().join("a.bin"), b"abd").unwrap();
        assert!(matches!(
            f.verify(dir.path()),
            Err(VoiceError::Checksum { .. })
        ));
    }
}
