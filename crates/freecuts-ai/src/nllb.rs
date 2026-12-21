//! NLLB-200 ONNX translation pipeline (#92).
//!
//! Runs the Xenova / HF `nllb-200-distilled-600m` ONNX export locally:
//! `encoder_model.onnx` + `decoder_model.onnx` (no KV cache - short caption
//! lines make the full-recompute loop cheap enough) plus the HF
//! `tokenizer.json`.
//!
//! NLLB encodes the source language as a leading token (`hin_Deva`) and the
//! target language as the first decoder token (`eng_Latn`), so both must be
//! resolvable by the tokenizer.

use crate::error::AiError;
use crate::onnx::{OnnxSession, TensorData};
use std::path::{Path, PathBuf};
use tokenizers::{DecodeOptions, EncodeOptions, Tokenizer};

/// One loaded NLLB encoder/decoder pair.
pub struct NllbSession {
    encoder: OnnxSession,
    decoder: OnnxSession,
    tokenizer: Tokenizer,
    eos_token_id: u32,
    max_new_tokens: usize,
}

impl NllbSession {
    /// Loads `encoder_model.onnx`, `decoder_model.onnx` and `tokenizer.json`
    /// from a model directory.
    pub fn from_model_dir(dir: &Path) -> Result<Self, AiError> {
        let tokenizer_path = dir.join("tokenizer.json");
        let tokenizer = tokenizers::from_file(&tokenizer_path).map_err(|e| {
            AiError::InvalidInput { msg: format!("cannot load {}: {e}", tokenizer_path.display()) }
        })?;
        // Prefer the int8-quantized exports: the fp32 pair is ~3.5 GB of
        // weights and does not fit a phone's memory budget.
        let encoder_path = pick(
            dir,
            &["encoder_model_quantized.onnx", "encoder_model_int8.onnx", "encoder_model.onnx"],
        )?;
        let decoder_path = pick(
            dir,
            &["decoder_model_quantized.onnx", "decoder_model_int8.onnx", "decoder_model.onnx"],
        )?;
        let encoder = OnnxSession::from_file(&encoder_path)?;
        let decoder = OnnxSession::from_file(&decoder_path)?;
        let eos_token_id = tokenizer
            .token_to_id("</s>")
            .ok_or_else(|| AiError::InvalidInput { msg: "tokenizer has no </s>".into() })?;
        Ok(NllbSession { encoder, decoder, tokenizer, eos_token_id, max_new_tokens: 128 })
    }

    /// Caps the number of decoded tokens per line.
    pub fn with_max_new_tokens(mut self, max_new_tokens: usize) -> Self {
        self.max_new_tokens = max_new_tokens.max(1);
        self
    }

    /// Translates one line from `source_lang` to `target_lang`
    /// (FLORES-200 codes such as `eng_Latn` or `hin_Deva`).
    pub fn translate(
        &mut self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        cancel: &crate::job::CancelToken,
    ) -> Result<String, AiError> {
        cancel.check("nllb_translate")?;
        let src_lang_id = self.lang_token(source_lang)?;
        let tgt_lang_id = self.lang_token(target_lang)?;

        let encodings = self
            .tokenizer
            .encode(text, &EncodeOptions::no_specials())
            .wait()
            .map_err(|e| AiError::InvalidInput { msg: format!("tokenize failed: {e}") })?;
        let token_ids = encodings[0].ids();
        let mut source_ids: Vec<u32> = Vec::with_capacity(token_ids.len() + 2);
        source_ids.push(src_lang_id);
        source_ids.extend_from_slice(token_ids);
        source_ids.push(self.eos_token_id);

        // --- Encoder ---
        let seq_len = source_ids.len();
        let input_ids: Vec<i64> = source_ids.iter().map(|&id| id as i64).collect();
        let attention_mask: Vec<i64> = vec![1; seq_len];
        let enc_out = self.encoder.run(
            &[
                ("input_ids", vec![1, seq_len], TensorData::I64(input_ids.clone())),
                ("attention_mask", vec![1, seq_len], TensorData::I64(attention_mask.clone())),
            ],
            &["last_hidden_state"],
        )?;
        let hidden = &enc_out[0].1;
        let hidden_dim = hidden.len() / seq_len;

        // --- Greedy decode ---
        let mut decoder_ids: Vec<u32> = vec![self.eos_token_id, tgt_lang_id];
        let mut generated: Vec<u32> = Vec::new();
        for _ in 0..self.max_new_tokens {
            cancel.check("nllb_translate")?;
            let dec_len = decoder_ids.len();
            let dec_i64: Vec<i64> = decoder_ids.iter().map(|&id| id as i64).collect();
            let out = self.decoder.run(
                &[
                    ("input_ids", vec![1, dec_len], TensorData::I64(dec_i64)),
                    (
                        "encoder_attention_mask",
                        vec![1, seq_len],
                        TensorData::I64(attention_mask.clone()),
                    ),
                    (
                        "encoder_hidden_states",
                        vec![1, seq_len, hidden_dim],
                        TensorData::F32(hidden.clone()),
                    ),
                ],
                &["logits"],
            )?;
            let logits = &out[0].1;
            let vocab = logits.len() / dec_len;
            let last = &logits[(dec_len - 1) * vocab..dec_len * vocab];
            let next = argmax(last);
            if next == self.eos_token_id {
                break;
            }
            generated.push(next);
            decoder_ids.push(next);
        }
        let text = self
            .tokenizer
            .decode(&generated, &DecodeOptions::default())
            .map_err(|e| AiError::InvalidInput { msg: format!("detokenize failed: {e}") })?;
        Ok(text.trim().to_string())
    }

    fn lang_token(&self, lang: &str) -> Result<u32, AiError> {
        self.tokenizer.token_to_id(lang).ok_or_else(|| AiError::InvalidInput {
            msg: format!("language code '{lang}' is not a token of this NLLB tokenizer"),
        })
    }
}

/// Returns the first existing file among `candidates` in `dir`.
fn pick(dir: &Path, candidates: &[&str]) -> Result<PathBuf, AiError> {
    for name in candidates {
        let path = dir.join(name);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(AiError::ModelNotInstalled {
        model_id: dir.display().to_string(),
        hint: format!("expected one of {candidates:?}"),
    })
}

fn argmax(values: &[f32]) -> u32 {
    let mut best = 0usize;
    let mut best_v = f32::NEG_INFINITY;
    for (i, &v) in values.iter().enumerate() {
        if v > best_v {
            best_v = v;
            best = i;
        }
    }
    best as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::CancelToken;

    fn model_dir() -> Option<PathBuf> {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/nllb-200-distilled-600m");
        dir.join("tokenizer.json").is_file().then_some(dir)
    }

    #[test]
    fn tokenizer_resolves_flores_language_tokens() {
        let Some(dir) = model_dir() else { return };
        let tokenizer = tokenizers::from_file(dir.join("tokenizer.json")).unwrap();
        assert!(tokenizer.token_to_id("eng_Latn").is_some());
        assert!(tokenizer.token_to_id("hin_Deva").is_some());
        assert!(tokenizer.token_to_id("</s>").is_some());
    }

    #[test]
    fn nllb_translates_english_to_hindi() {
        let Some(dir) = model_dir() else { return };
        let mut session = NllbSession::from_model_dir(&dir).unwrap().with_max_new_tokens(12);
        let cancel = CancelToken::new();
        let out =
            session.translate("Hello, how are you?", "eng_Latn", "hin_Deva", &cancel).unwrap();
        eprintln!("translated: {out}");
        assert!(!out.trim().is_empty(), "translation must not be empty");
        assert!(!out.contains('\u{fffd}'), "no replacement characters");
    }
}
