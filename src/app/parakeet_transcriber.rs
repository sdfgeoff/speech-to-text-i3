use crate::app::interfaces::Transcriber;
use anyhow::{Result, anyhow};
use parakeet_rs::{Parakeet, Transcriber as ParakeetRsTranscriber};
use std::path::Path;

pub struct ParakeetTranscriber {
    model: Parakeet,
}

impl ParakeetTranscriber {
    pub fn new(model_dir: &Path) -> Result<Self> {
        let model_dir = model_dir
            .to_str()
            .ok_or_else(|| anyhow!("parakeet model path is not valid utf-8"))?;
        let model = Parakeet::from_pretrained(model_dir, None)
            .map_err(|e| anyhow!("load parakeet model: {e}"))?;
        Ok(Self { model })
    }
}

impl Transcriber for ParakeetTranscriber {
    fn transcribe(&mut self, pcm_f32_16khz_mono: &[f32]) -> Result<String> {
        let result = self
            .model
            .transcribe_samples(pcm_f32_16khz_mono.to_vec(), 16_000, 1, None)
            .map_err(|e| anyhow!("parakeet transcribe: {e}"))?;
        Ok(result.text.trim().to_string())
    }
}
