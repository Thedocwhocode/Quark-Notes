//! multilingual-e5-small, run in pure Rust with candle.
//!
//! The model reads a passage as tokens, gives each token a 384-number
//! vector that depends on its neighbours, and the passage's vector is the
//! mean of its tokens' vectors, scaled to length 1. e5 was trained with
//! "query: " in front of questions and "passage: " in front of documents;
//! leaving them out lowers its accuracy, so they are added here.

use crate::embed::Embedder;
use crate::model::ModelSpec;
use crate::{Result, SemanticError};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use std::path::Path;
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};

/// Passages encoded per forward pass: big enough to use the CPU's vector
/// units, small enough to keep memory flat.
const BATCH: usize = 16;

pub struct E5Embedder {
    model: BertModel,
    tokenizer: Tokenizer,
    device: Device,
    id: String,
    dim: usize,
}

/// Any error from the model or tokenizer as a [`SemanticError::Model`].
fn model_err(e: impl std::fmt::Display) -> SemanticError {
    SemanticError::Model(e.to_string())
}

impl E5Embedder {
    /// Loads the files in `dir`, which must already have passed
    /// [`ModelSpec::verify`] (the desktop checks once after download).
    pub fn load(spec: &ModelSpec, dir: &Path) -> Result<Self> {
        if !spec.is_installed(dir) {
            return Err(SemanticError::NotInstalled);
        }
        let config: Config =
            serde_json::from_slice(&std::fs::read(dir.join("config.json"))?).map_err(model_err)?;
        let mut tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(model_err)?;
        tokenizer
            .with_truncation(Some(TruncationParams {
                max_length: 512,
                ..Default::default()
            }))
            .map_err(model_err)?;
        let pad_id = tokenizer.token_to_id("<pad>").unwrap_or(1);
        tokenizer.with_padding(Some(PaddingParams {
            strategy: PaddingStrategy::BatchLongest,
            pad_id,
            pad_token: "<pad>".into(),
            ..Default::default()
        }));
        let device = Device::Cpu;
        // Read into memory rather than memory-mapped: mapping needs unsafe,
        // which this workspace forbids.
        let weights = std::fs::read(dir.join("model.safetensors"))?;
        let vb = VarBuilder::from_buffered_safetensors(weights, DType::F32, &device)
            .map_err(model_err)?;
        let model = BertModel::load(vb, &config).map_err(model_err)?;
        Ok(Self {
            model,
            tokenizer,
            device,
            id: spec.id.to_owned(),
            dim: spec.dim,
        })
    }

    /// The texts as vectors, in batches: the model's output averaged over the real
    /// tokens (padding left out) and normalized to length 1.
    fn encode(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        let mut out = Vec::with_capacity(texts.len());
        for batch in texts.chunks(BATCH) {
            let enc = self
                .tokenizer
                .encode_batch(batch.to_vec(), true)
                .map_err(model_err)?;
            let ids = enc
                .iter()
                .map(|e| Tensor::new(e.get_ids(), &self.device))
                .collect::<candle_core::Result<Vec<_>>>()
                .map_err(model_err)?;
            let mask = enc
                .iter()
                .map(|e| Tensor::new(e.get_attention_mask(), &self.device))
                .collect::<candle_core::Result<Vec<_>>>()
                .map_err(model_err)?;
            let ids = Tensor::stack(&ids, 0).map_err(model_err)?;
            let mask = Tensor::stack(&mask, 0).map_err(model_err)?;
            let types = ids.zeros_like().map_err(model_err)?;
            let pooled = (|| -> candle_core::Result<Vec<Vec<f32>>> {
                let hidden = self.model.forward(&ids, &types, Some(&mask))?;
                let m = mask.to_dtype(DType::F32)?.unsqueeze(2)?;
                let sum = hidden.broadcast_mul(&m)?.sum(1)?;
                let count = m.sum(1)?;
                let mean = sum.broadcast_div(&count)?;
                let norm = mean.sqr()?.sum_keepdim(1)?.sqrt()?;
                mean.broadcast_div(&norm)?.to_vec2::<f32>()
            })()
            .map_err(model_err)?;
            out.extend(pooled);
        }
        Ok(out)
    }
}

impl Embedder for E5Embedder {
    fn model_id(&self) -> &str {
        &self.id
    }

    fn dim(&self) -> usize {
        self.dim
    }

    fn embed_passages(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        self.encode(texts.iter().map(|t| format!("passage: {t}")).collect())
    }

    fn embed_query(&self, query: &str) -> Result<Vec<f32>> {
        self.encode(vec![format!("query: {query}")])?
            .pop()
            .ok_or_else(|| model_err("empty output"))
    }
}
