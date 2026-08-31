use crate::app::interfaces::Transcriber;
use anyhow::{Result, anyhow};
use parakeet_rs::{ParakeetTDT, TimestampMode, Transcriber as ParakeetRsTranscriber};
use std::path::Path;

pub struct ParakeetTranscriber {
    model: ParakeetTDT,
    verbose: bool,
}

impl ParakeetTranscriber {
    pub fn new(model_dir: &Path, verbose: bool) -> Result<Self> {
        let model_dir = model_dir
            .to_str()
            .ok_or_else(|| anyhow!("parakeet model path is not valid utf-8"))?;
        if verbose {
            eprintln!("[parakeet-tdt] loading model from {model_dir}");
        }
        let model = ParakeetTDT::from_pretrained(model_dir, None)
            .map_err(|e| anyhow!("load parakeet TDT model: {e}"))?;
        Ok(Self { model, verbose })
    }
}

impl Transcriber for ParakeetTranscriber {
    fn transcribe(&mut self, pcm_f32_16khz_mono: &[f32]) -> Result<String> {
        if self.verbose {
            let stats = SampleStats::from(pcm_f32_16khz_mono);
            eprintln!(
                "[parakeet-tdt] input samples={} duration={:.2}s peak={:.5} rms={:.5}",
                pcm_f32_16khz_mono.len(),
                pcm_f32_16khz_mono.len() as f32 / 16_000.0,
                stats.peak,
                stats.rms
            );
        }
        let result = self
            .model
            .transcribe_samples(
                pcm_f32_16khz_mono.to_vec(),
                16_000,
                1,
                Some(TimestampMode::Sentences),
            )
            .map_err(|e| anyhow!("parakeet TDT transcribe: {e}"))?;
        let text = result.text.trim().to_string();
        if self.verbose {
            eprintln!(
                "[parakeet-tdt] output chars={} text={:?}",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::linux_audio::{downmix_to_mono, resample_linear};
    use anyhow::{Context, bail};

    #[test]
    #[ignore = "loads the full Parakeet model; intended for local regression checks"]
    fn transcribes_this_is_a_test_fixture() -> Result<()> {
        let samples = read_wav_mono_f32("tests/fixtures/this-is-a-test.wav")?;
        let mut transcriber = ParakeetTranscriber::new(Path::new("models/parakeet"), true)?;

        let text = transcriber.transcribe(&samples)?;
        let normalized = text.to_lowercase();

        assert!(
            normalized.contains("this") && normalized.contains("test"),
            "unexpected transcript: {text:?}"
        );
        Ok(())
    }

    fn read_wav_mono_f32(path: &str) -> Result<Vec<f32>> {
        let mut reader = hound::WavReader::open(path).with_context(|| format!("open {path}"))?;
        let spec = reader.spec();
        let channels = spec.channels.max(1) as usize;
        let interleaved = match (spec.sample_format, spec.bits_per_sample) {
            (hound::SampleFormat::Float, 32) => reader
                .samples::<f32>()
                .collect::<std::result::Result<Vec<_>, _>>()?,
            (hound::SampleFormat::Int, 16) => reader
                .samples::<i16>()
                .map(|s| s.map(|v| v as f32 / i16::MAX as f32))
                .collect::<std::result::Result<Vec<_>, _>>()?,
            other => bail!("unsupported fixture WAV format: {other:?}"),
        };

        let mono = downmix_to_mono(&interleaved, channels as u16);
        Ok(resample_linear(&mono, spec.sample_rate, 16_000))
    }
}
