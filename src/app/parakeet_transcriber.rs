use crate::app::interfaces::Transcriber;
use anyhow::{Result, anyhow};
use parakeet_rs::{Parakeet, Transcriber as ParakeetRsTranscriber};
use std::path::Path;

pub struct ParakeetTranscriber {
    model: Parakeet,
    verbose: bool,
}

impl ParakeetTranscriber {
    pub fn new(model_dir: &Path, verbose: bool) -> Result<Self> {
        let model_dir = model_dir
            .to_str()
            .ok_or_else(|| anyhow!("parakeet model path is not valid utf-8"))?;
        if verbose {
            eprintln!("[parakeet] loading model from {model_dir}");
        }
        let model = Parakeet::from_pretrained(model_dir, None)
            .map_err(|e| anyhow!("load parakeet model: {e}"))?;
        Ok(Self { model, verbose })
    }
}

impl Transcriber for ParakeetTranscriber {
    fn transcribe(&mut self, pcm_f32_16khz_mono: &[f32]) -> Result<String> {
        if self.verbose {
            let stats = SampleStats::from(pcm_f32_16khz_mono);
            eprintln!(
                "[parakeet] input samples={} duration={:.2}s peak={:.5} rms={:.5}",
                pcm_f32_16khz_mono.len(),
                pcm_f32_16khz_mono.len() as f32 / 16_000.0,
                stats.peak,
                stats.rms
            );
        }
        let result = self
            .model
            .transcribe_samples(pcm_f32_16khz_mono.to_vec(), 16_000, 1, None)
            .map_err(|e| anyhow!("parakeet transcribe: {e}"))?;
        let text = result.text.trim().to_string();
        if self.verbose {
            eprintln!(
                "[parakeet] output chars={} text={:?}",
                text.chars().count(),
                text
            );
        }
        Ok(text)
    }
}

struct SampleStats {
    peak: f32,
    rms: f32,
}

impl SampleStats {
    fn from(samples: &[f32]) -> Self {
        if samples.is_empty() {
            return Self {
                peak: 0.0,
                rms: 0.0,
            };
        }

        let mut peak = 0.0f32;
        let mut sum_squares = 0.0f64;
        for sample in samples {
            let abs = sample.abs();
            peak = peak.max(abs);
            sum_squares += f64::from(*sample) * f64::from(*sample);
        }

        Self {
            peak,
            rms: (sum_squares / samples.len() as f64).sqrt() as f32,
        }
    }
}
