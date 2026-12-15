//! The model files: where they come from, what they must hash to, and
//! where they live on this computer.
//!
//! The model is not shipped with the app (about 490 MB). The user asks for
//! it once; the app downloads each file from a pinned revision, checks its
//! SHA-256 against the value written here, and only then moves it into
//! place. A file that fails the check is deleted, never loaded.

use crate::{Result, SemanticError};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct ModelFile {
    pub name: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct ModelSpec {
    /// Stored beside every vector; change it whenever the files change.
    pub id: &'static str,
    pub repo: &'static str,
    /// A commit, so the files behind the URL can never change.
    pub revision: &'static str,
    pub license: &'static str,
    pub dim: usize,
    pub files: &'static [ModelFile],
}

/// intfloat/multilingual-e5-small: 384 dimensions, about 100 languages
/// including Portuguese, Spanish, English and Chinese. MIT licensed.
pub const E5_SMALL: ModelSpec = ModelSpec {
    id: "multilingual-e5-small@614241f622f5",
    repo: "intfloat/multilingual-e5-small",
    revision: "614241f622f53c4eeff9890bdc4f31cfecc418b3",
    license: "MIT",
    dim: 384,
    files: &[
        ModelFile {
            name: "config.json",
            sha256: "69137736cab8b8903a07fe8afaafdda25aac55415a12a55d1bffa9f581abf959",
            bytes: 655,
        },
        ModelFile {
            name: "tokenizer.json",
            sha256: "0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39",
            bytes: 17082730,
        },
        ModelFile {
            name: "model.safetensors",
            sha256: "1a55775f53449dac10a2bcbc312469fac40b96d53198c407081a831f81c98477",
            bytes: 470641600,
        },
    ],
};

/// EmbeddingGemma 2 (Google, Apache-2.0) in llama.cpp's GGUF format,
/// quantized to 8 bits: 768 dimensions, text in more than a hundred
/// languages. It runs in the same llama-server as "Pergunte às notas", in
/// embedding mode; candle has no code for it. The path test of phase 20
/// (deliverable 2a) found every question of its battery in four languages
/// and the 8-bit vectors at 0.9997 of the full-precision ones.
pub const EMBEDDING_GEMMA_2: ModelSpec = ModelSpec {
    id: "embeddinggemma-2-q8_0@6ea3e3a309d1",
    repo: "ggml-org/embeddinggemma-2-GGUF",
    revision: "6ea3e3a309d12a4779cfda98b8c19800d2d5da71",
    license: "Apache-2.0",
    dim: 768,
    files: &[ModelFile {
        name: "embeddinggemma-2-Q8_0.gguf",
        sha256: "2188ac1deca4b77dffefd603c2776a9d76d9d74ec01841392982ebb840b09135",
        bytes: 309855456,
    }],
};

/// EmbeddingGemma 2's projector: the encoder that reads images into the
/// same space as the text (phase 20, deliverable 3c). It comes from the
/// same commit as the text model and is optional: about 555 MB more on
/// disk and 0.6 GB more memory while the server runs, so the person asks
/// for it apart. Its vectors are stored under their own model id, so a
/// projector changed later re-indexes the images and leaves the text alone.
/// The multimodal path test of phase 20 (deliverable 3a, run 49592578117)
/// put the right image among the first three for 15 of 16 questions.
pub const EMBEDDING_GEMMA_2_IMAGES: ModelSpec = ModelSpec {
    id: "embeddinggemma-2-q8_0@6ea3e3a309d1+mmproj-q8_0",
    repo: EMBEDDING_GEMMA_2.repo,
    revision: EMBEDDING_GEMMA_2.revision,
    license: EMBEDDING_GEMMA_2.license,
    dim: EMBEDDING_GEMMA_2.dim,
    files: &[ModelFile {
        name: "mmproj-embeddinggemma-2-Q8_0.gguf",
        sha256: "0531309472a6bc6f4b146c3736eee7795ec9db1903c25490d3c937490cef6dd8",
        bytes: 554821056,
    }],
};

impl ModelSpec {
    /// Where one of the model's files is downloaded from: its repository at a fixed
    /// revision on Hugging Face.
    pub fn url(&self, file: &ModelFile) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, file.name
        )
    }

    /// Total download size.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum()
    }

    /// Whether every file is present with its expected size. Quick enough
    /// to call on every start; [`ModelSpec::verify`] reads every byte.
    pub fn is_installed(&self, dir: &Path) -> bool {
        self.files.iter().all(|f| {
            std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.is_file() && m.len() == f.bytes)
        })
    }

    /// Checks every file against its pinned SHA-256.
    pub fn verify(&self, dir: &Path) -> Result<()> {
        for f in self.files {
            let path = dir.join(f.name);
            if !path.is_file() {
                return Err(SemanticError::NotInstalled);
            }
            let got = sha256_file(&path)?;
            if got != f.sha256 {
                return Err(SemanticError::Checksum {
                    file: f.name.into(),
                    got,
                });
            }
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
pub fn download(spec: &ModelSpec, dir: &Path, mut progress: impl FnMut(u64, u64)) -> Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let total = spec.bytes();
    let mut done = 0u64;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .build()
        .into();
    for f in spec.files {
        let path = dir.join(f.name);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == f.bytes)
            && sha256_file(&path)? == f.sha256
        {
            done += f.bytes;
            progress(done, total);
            continue;
        }
        let part = dir.join(format!("{}.part", f.name));
        let resp = agent
            .get(&spec.url(f))
            .call()
            .map_err(|e| SemanticError::Download(e.to_string()))?;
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
            let _ = std::fs::remove_file(&part);
            return Err(SemanticError::Checksum {
                file: f.name.into(),
                got,
            });
        }
        std::fs::rename(&part, &path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_point_at_the_pinned_revision() {
        let f = &E5_SMALL.files[2];
        assert_eq!(
            E5_SMALL.url(f),
            format!(
                "https://huggingface.co/intfloat/multilingual-e5-small/resolve/{}/model.safetensors",
                E5_SMALL.revision
            )
        );
    }

    #[test]
    fn the_projector_comes_from_the_text_models_commit_under_its_own_id() {
        let (text, images) = (EMBEDDING_GEMMA_2, EMBEDDING_GEMMA_2_IMAGES);
        assert_eq!((images.repo, images.revision), (text.repo, text.revision));
        assert_eq!(images.dim, text.dim, "one space for text and images");
        assert_ne!(images.id, text.id, "image vectors are stored apart");
        assert!(images.id.starts_with(text.id));
        assert_ne!(
            images.files[0].name, text.files[0].name,
            "one folder, two files"
        );
    }

    #[test]
    fn a_missing_or_altered_file_fails_verification() {
        let dir = tempfile::tempdir().unwrap();
        let spec = ModelSpec {
            id: "t",
            repo: "r",
            revision: "x",
            license: "MIT",
            dim: 2,
            files: &[ModelFile {
                name: "a.bin",
                // sha256("abc")
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                bytes: 3,
            }],
        };
        assert!(matches!(
            spec.verify(dir.path()),
            Err(SemanticError::NotInstalled)
        ));
        std::fs::write(dir.path().join("a.bin"), b"abc").unwrap();
        assert!(spec.is_installed(dir.path()));
        spec.verify(dir.path()).unwrap();
        std::fs::write(dir.path().join("a.bin"), b"abd").unwrap();
        assert!(matches!(
            spec.verify(dir.path()),
            Err(SemanticError::Checksum { .. })
        ));
    }
}
