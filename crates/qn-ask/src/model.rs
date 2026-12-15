//! The language models the user can download: where each file comes from,
//! what it must hash to, and how much memory it needs.
//!
//! Like the voice models, nothing ships with the app. The first-run
//! assistant measures the computer, suggests one model and downloads it
//! from a pinned commit; the file is checked against the SHA-256 written
//! here before it is ever loaded, and a file that fails is deleted.

use crate::{AskError, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const GIB: u64 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteFile {
    pub repo: &'static str,
    /// A commit, so the file behind the URL can never change.
    pub revision: &'static str,
    pub name: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

/// A model the assistant can offer. All are Apache-2.0: Qwen3 in the
/// official GGUF repositories of the Qwen team, Gemma 4 in those of
/// ggml-org, the llama.cpp team (Google's own repositories hold no GGUF).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LlmModel {
    pub id: &'static str,
    /// What the assistant calls it.
    pub label: &'static str,
    pub note: &'static str,
    /// Total memory (RAM) the computer should have for it to answer at a
    /// usable speed next to the rest of the system.
    pub min_ram: u64,
    #[serde(skip)]
    pub file: RemoteFile,
}

// Pinned on 2026-12-01 from the CI job "perguntas", which prints the
// commit and the checksum of each file before it downloads them.
pub const MINIMO: LlmModel = LlmModel {
    id: "qwen3-1.7b-q8_0",
    label: "Mínimo",
    note: "Qwen3 1.7B. Para computadores com pouca memória. Responde bem a perguntas diretas.",
    min_ram: 4 * GIB,
    file: RemoteFile {
        repo: "Qwen/Qwen3-1.7B-GGUF",
        revision: "90862c4b9d2787eaed51d12237eafdfe7c5f6077",
        name: "Qwen3-1.7B-Q8_0.gguf",
        sha256: "061b54daade076b5d3362dac252678d17da8c68f07560be70818cace6590cb1a",
        bytes: 1_834_426_016,
    },
};

// Pinned on 2026-12-15 from the "medicao" workflow (phase 20, part 1a),
// which prints the commit, its date and the checksum of each file. Both
// commits are from 2026-11-12, more than two weeks before they were
// pinned.
pub const GEMMA_E2B: LlmModel = LlmModel {
    id: "gemma-4-e2b-q4_0",
    label: "Leve",
    note: "Gemma 4 E2B. Para 8 GB de memória: no teste de 50 perguntas, citou a nota certa ou disse que não havia resposta em todas, três vezes mais rápido que o Qwen3 4B.",
    min_ram: 8 * GIB,
    file: RemoteFile {
        repo: "ggml-org/gemma-4-E2B-it-GGUF",
        revision: "2a8538c2e2d4687953a86c422c7c623cfd022880",
        name: "gemma-4-E2B-it-Q4_0.gguf",
        sha256: "8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52",
        bytes: 2_841_481_184,
    },
};

/// The suggestion for 8 GB until phase 20: it stays on offer for anyone
/// who already uses it.
pub const LEVE: LlmModel = LlmModel {
    id: "qwen3-4b-q4_k_m",
    label: "Qwen3 4B",
    note: "Qwen3 4B. A sugestão anterior para 8 GB; no teste, mais lento que o Leve e com um erro a mais.",
    min_ram: 8 * GIB,
    file: RemoteFile {
        repo: "Qwen/Qwen3-4B-GGUF",
        revision: "bc640142c66e1fdd12af0bd68f40445458f3869b",
        name: "Qwen3-4B-Q4_K_M.gguf",
        sha256: "7485fe6f11af29433bc51cab58009521f205840f5b4ae3a32fa7f92e8534fdf5",
        bytes: 2_497_280_256,
    },
};

/// The default from phase 20 on, for 16 GB or more: in the measurement it
/// cited the expected note, or said the notes hold no answer, for every
/// question, and was faster than the Qwen3-4B it replaces.
pub const GEMMA_E4B: LlmModel = LlmModel {
    id: "gemma-4-e4b-q4_0",
    label: "Padrão",
    note: "Gemma 4 E4B. O padrão para 16 GB ou mais: no teste de 50 perguntas, citou a nota certa ou disse que não havia resposta em todas.",
    min_ram: 16 * GIB,
    file: RemoteFile {
        repo: "ggml-org/gemma-4-E4B-it-GGUF",
        revision: "8903cb408c7df39cde2ed15fac397e6d7be92951",
        name: "gemma-4-E4B-it-Q4_0.gguf",
        sha256: "a555b900214b477d8880e7832e0b8925e139b0159640036b09fe472b6f2097f2",
        bytes: 4_590_807_392,
    },
};

pub const COMPLETO: LlmModel = LlmModel {
    id: "qwen3-8b-q4_k_m",
    label: "Completo",
    note: "Qwen3 8B. Para 16 GB ou mais: o maior e o mais pesado da lista.",
    min_ram: 16 * GIB,
    file: RemoteFile {
        repo: "Qwen/Qwen3-8B-GGUF",
        revision: "7c41481f57cb95916b40956ab2f0b139b296d974",
        name: "Qwen3-8B-Q4_K_M.gguf",
        sha256: "d98cdcbd03e17ce47681435b5150e34c1417f50b5c0019dd560e4882c5745785",
        bytes: 5_027_783_488,
    },
};

/// Every model on offer, from the least memory to the most; at the same
/// memory the suggested one comes first.
pub const MODELS: &[LlmModel] = &[MINIMO, GEMMA_E2B, LEVE, GEMMA_E4B, COMPLETO];

/// The one model suggested at each step of memory, from the least to the
/// most. Chosen by the phase 20 measurement (`.github/workflows/medicao.yml`):
/// Gemma 4 E2B and E4B both got all 50 questions right (the expected note
/// cited, or "not found" for the five whose answer is not in the notes),
/// against 49 for Qwen3-4B, and both were faster. The Qwen3 4B and 8B stay in [`MODELS`]
/// for whoever prefers them.
const SUGGESTED: &[LlmModel] = &[MINIMO, GEMMA_E2B, GEMMA_E4B];

/// The model with this id, if the app offers it.
pub fn find(id: &str) -> Option<&'static LlmModel> {
    MODELS.iter().find(|m| m.id == id)
}

/// The largest suggested model this much memory runs comfortably, or the
/// smallest when even that is tight (the assistant then warns that it
/// will be slow).
pub fn recommend(ram_bytes: u64) -> &'static LlmModel {
    SUGGESTED
        .iter()
        .rev()
        .find(|m| m.fits(ram_bytes))
        .unwrap_or(&SUGGESTED[0])
}

impl LlmModel {
    /// Whether a computer with this much memory runs the model at a usable
    /// speed. A computer sold with 16 GB reports less than 16 GiB (the
    /// firmware and an integrated graphics chip keep part of it), so up to
    /// an eighth below [`LlmModel::min_ram`] still counts: a 16 GB laptop
    /// that shows 14 GiB gets the model made for 16 GB.
    pub fn fits(&self, ram_bytes: u64) -> bool {
        ram_bytes >= self.min_ram - self.min_ram / 8
    }

    /// Whether the model's file is in `dir` with its expected size.
    pub fn is_installed(&self, dir: &Path) -> bool {
        self.file.is_installed(dir)
    }

    /// Where the model's file is, or would be, in `dir`.
    pub fn path(&self, dir: &Path) -> std::path::PathBuf {
        dir.join(self.file.name)
    }
}

impl RemoteFile {
    /// Where the file is downloaded from: its repository at a fixed revision on Hugging Face.
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.name
        )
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
            return Err(AskError::NotInstalled);
        }
        let got = sha256_file(&path)?;
        if got != self.sha256 {
            return Err(AskError::Checksum {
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
pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Downloads `file` into `dir` unless it is already there and intact.
/// `progress` gets (bytes done, bytes total); returning `false` from
/// `keep_going` stops the download and removes the partial file.
#[cfg(feature = "baixar")]
pub fn download(
    file: &RemoteFile,
    dir: &Path,
    progress: impl FnMut(u64, u64),
    keep_going: impl Fn() -> bool,
) -> Result<()> {
    download_with(file, dir, progress, &keep_going, |place| {
        if keep_going() {
            place()
        } else {
            Err(AskError::Cancelled)
        }
    })
}

/// [`download`], with the last step (putting the checked file in place)
/// run through `commit`. `commit` gets that step and decides whether it
/// still may run, so a caller that cancels under its own lock can make
/// the two exclude each other: either the cancel comes first and nothing
/// is placed, or the file is in place and the download has finished.
/// Like a cashier who either rings up the sale or hears "stop" first,
/// never both.
#[cfg(feature = "baixar")]
pub fn download_with(
    file: &RemoteFile,
    dir: &Path,
    mut progress: impl FnMut(u64, u64),
    keep_going: impl Fn() -> bool,
    commit: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(file.name);
    if file.is_installed(dir) && sha256_file(&path)? == file.sha256 {
        progress(file.bytes, file.bytes);
        return Ok(());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_response(Some(STALL_LIMIT))
        // Each read of the socket gives up after the same silence, so the
        // reading thread ends on its own even when nobody waits for it
        // any more (after Cancel), instead of sitting on a dead socket.
        .timeout_per_read(Some(STALL_LIMIT))
        .build()
        .into();
    let part = dir.join(format!("{}.part", file.name));
    // Removes the half-written file on every early return (network cut,
    // full disk, wrong checksum, cancel); disarmed only once renamed.
    let guard = PartGuard(Some(part));
    let resp = agent
        .get(&file.url())
        .call()
        .map_err(|e| AskError::Download(e.to_string()))?;
    let body = resp.into_body().into_reader();
    receive(
        read_in_background(body),
        file,
        dir,
        guard,
        progress,
        keep_going,
        commit,
    )
}

/// Writes what arrives on `chunks` to the partial file, checks it, and
/// places it through `commit`.
#[cfg(feature = "baixar")]
fn receive(
    chunks: std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>,
    file: &RemoteFile,
    dir: &Path,
    guard: PartGuard,
    mut progress: impl FnMut(u64, u64),
    keep_going: impl Fn() -> bool,
    commit: impl FnOnce(&mut dyn FnMut() -> Result<()>) -> Result<()>,
) -> Result<()> {
    use std::io::Write;
    let path = dir.join(file.name);
    let part = dir.join(format!("{}.part", file.name));
    let mut out = File::create(&part)?;
    let mut h = Sha256::new();
    let mut done = 0u64;
    let mut last_byte = std::time::Instant::now();
    loop {
        if !keep_going() {
            return Err(AskError::Cancelled);
        }
        let chunk = match chunks.recv_timeout(std::time::Duration::from_millis(250)) {
            // A Cancel pressed while the read failed is still a cancel.
            Ok(Err(_)) if !keep_going() => return Err(AskError::Cancelled),
            Ok(chunk) => chunk?,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if last_byte.elapsed() > STALL_LIMIT {
                    return Err(AskError::Download("a conexão parou de mandar dados".into()));
                }
                continue;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        last_byte = std::time::Instant::now();
        h.update(&chunk);
        out.write_all(&chunk)?;
        done += chunk.len() as u64;
        progress(done.min(file.bytes), file.bytes);
    }
    // The body may end in the same instant Cancel is pressed: the cancel
    // wins, and nothing is renamed into place.
    if !keep_going() {
        return Err(AskError::Cancelled);
    }
    out.sync_all()?;
    drop(out);
    let got = hex(&h.finalize());
    if got != file.sha256 {
        return Err(AskError::Checksum {
            file: file.name.into(),
            got,
        });
    }
    // A cancel during the sync above still wins: `commit` asks again,
    // and only its yes puts the file in place.
    commit(&mut || std::fs::rename(&part, &path).map_err(AskError::from))?;
    guard.disarm();
    Ok(())
}

/// How long a download may go without a byte (or without its headers)
/// before it is given up: generous for a slow line, short enough that a
/// dead connection does not hold the "baixando" state for good.
#[cfg(any(feature = "baixar", feature = "consulta"))]
pub(crate) const STALL_LIMIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Reads `body` on its own thread, so the download loop can notice Cancel
/// (or a stalled connection) while a read is still blocked. The thread
/// ends at the end of the body, on an error (a read silent for
/// [`STALL_LIMIT`] is one), or when nobody listens. The list of retracted
/// articles (`retraction_fetch`) is read the same way.
#[cfg(any(feature = "baixar", feature = "consulta"))]
pub(crate) fn read_in_background(
    mut body: impl Read + Send + 'static,
) -> std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>> {
    let (tx, rx) = std::sync::mpsc::sync_channel(4);
    std::thread::spawn(move || {
        loop {
            let mut buf = vec![0u8; 1 << 16];
            match body.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => {
                    buf.truncate(n);
                    if tx.send(Ok(buf)).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            }
        }
    });
    rx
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

    fn is_hex(s: &str, len: usize) -> bool {
        s.len() == len
            && s.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && s.chars().any(|c| c != '0')
    }

    #[test]
    fn every_model_is_pinned_to_a_commit_a_checksum_and_a_size() {
        for m in MODELS {
            let f = &m.file;
            assert!(
                is_hex(f.revision, 40),
                "{}: revision {:?}",
                f.name,
                f.revision
            );
            assert!(is_hex(f.sha256, 64), "{}: sha256 {:?}", f.name, f.sha256);
            assert!(f.bytes > 0, "{}: size", f.name);
            assert!(f.url().contains(f.revision));
        }
    }

    #[test]
    fn ids_are_unique_and_models_grow_with_memory() {
        let mut ids: Vec<_> = MODELS.iter().map(|m| m.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), MODELS.len());
        assert!(MODELS.windows(2).all(|w| w[0].min_ram <= w[1].min_ram));
        // One suggestion per step of memory, each one on offer.
        assert!(SUGGESTED.windows(2).all(|w| w[0].min_ram < w[1].min_ram));
        assert!(SUGGESTED.iter().all(|s| find(s.id) == Some(s)));
        assert!(find(LEVE.id).is_some() && find("nenhum").is_none());
    }

    #[test]
    fn the_suggestion_follows_the_memory() {
        assert_eq!(recommend(2 * GIB).id, MINIMO.id);
        assert_eq!(recommend(4 * GIB).id, MINIMO.id);
        assert_eq!(recommend(8 * GIB).id, GEMMA_E2B.id);
        assert_eq!(recommend(12 * GIB).id, GEMMA_E2B.id);
        assert_eq!(recommend(16 * GIB).id, GEMMA_E4B.id);
        // What machines sold with 8 and 16 GB report.
        assert_eq!(recommend(7 * GIB + GIB / 2).id, GEMMA_E2B.id);
        assert_eq!(recommend(15 * GIB + GIB / 2).id, GEMMA_E4B.id);
        assert_eq!(recommend(14 * GIB).id, GEMMA_E4B.id);
        assert_eq!(recommend(14 * GIB - 1).id, GEMMA_E2B.id);
        assert_eq!(recommend(32 * GIB).id, GEMMA_E4B.id);
        // The Qwen3 models are chosen by hand, never suggested.
        assert!(
            [LEVE.id, COMPLETO.id]
                .iter()
                .all(|id| (0..=64).all(|g| recommend(g * GIB).id != *id))
        );
    }

    #[test]
    fn a_missing_or_altered_file_fails_verification() {
        let dir = tempfile::tempdir().unwrap();
        let f = RemoteFile {
            repo: "r",
            revision: "x",
            name: "a.gguf",
            // sha256("abc")
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            bytes: 3,
        };
        assert!(matches!(f.verify(dir.path()), Err(AskError::NotInstalled)));
        std::fs::write(dir.path().join("a.gguf"), b"abc").unwrap();
        assert!(f.is_installed(dir.path()));
        f.verify(dir.path()).unwrap();
        std::fs::write(dir.path().join("a.gguf"), b"abd").unwrap();
        assert!(matches!(
            f.verify(dir.path()),
            Err(AskError::Checksum { .. })
        ));
    }

    #[cfg(feature = "baixar")]
    #[test]
    fn a_stuck_read_does_not_hold_the_download_loop() {
        struct Stuck;
        impl Read for Stuck {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                std::thread::sleep(std::time::Duration::from_secs(30));
                Ok(0)
            }
        }
        let rx = read_in_background(Stuck);
        assert!(matches!(
            rx.recv_timeout(std::time::Duration::from_millis(100)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        let rx = read_in_background(&b"abc"[..]);
        assert_eq!(rx.recv().unwrap().unwrap(), b"abc");
        assert!(rx.recv().is_err());
    }

    #[cfg(feature = "baixar")]
    fn abc() -> RemoteFile {
        RemoteFile {
            repo: "r",
            revision: "x",
            name: "a.gguf",
            // sha256("abc")
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            bytes: 3,
        }
    }

    #[cfg(feature = "baixar")]
    #[test]
    fn a_cancel_that_wins_at_the_last_step_places_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let f = abc();
        let guard = PartGuard(Some(dir.path().join("a.gguf.part")));
        let r = receive(
            read_in_background(&b"abc"[..]),
            &f,
            dir.path(),
            guard,
            |_, _| {},
            || true,
            // The cancel came during the sync: the step is refused.
            |_place| Err(AskError::Cancelled),
        );
        assert!(matches!(r, Err(AskError::Cancelled)));
        assert!(!dir.path().join("a.gguf").exists());
        assert!(!dir.path().join("a.gguf.part").exists());

        let guard = PartGuard(Some(dir.path().join("a.gguf.part")));
        receive(
            read_in_background(&b"abc"[..]),
            &f,
            dir.path(),
            guard,
            |_, _| {},
            || true,
            |place| place(),
        )
        .unwrap();
        f.verify(dir.path()).unwrap();
        assert!(!dir.path().join("a.gguf.part").exists());
    }

    #[cfg(feature = "baixar")]
    #[test]
    fn part_guard_removes_the_file_unless_disarmed() {
        let tmp = tempfile::tempdir().unwrap();
        let dropped = tmp.path().join("a.part");
        std::fs::write(&dropped, b"x").unwrap();
        drop(PartGuard(Some(dropped.clone())));
        assert!(!dropped.exists());
        let kept = tmp.path().join("b.part");
        std::fs::write(&kept, b"x").unwrap();
        PartGuard(Some(kept.clone())).disarm();
        assert!(kept.exists());
    }
}
