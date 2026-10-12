use crate::app::interfaces::Transcriber;
use anyhow::{Result, anyhow};
use phonon::engine::{self, DeviceArg, Engine, Precision};
use phonon::text;
use std::path::{Path, PathBuf};
use std::sync::Once;

const CHUNK_SECS: f32 = 30.0;
static INIT_THREADS: Once = Once::new();

pub struct PhononTranscriber {
    engine: Engine,
    verbose: bool,
}

impl PhononTranscriber {
    pub fn new(model_path: &Path, verbose: bool) -> Result<Self> {
        INIT_THREADS.call_once(|| {
            let _ = engine::init_threads(None);
        });

        let model_path = resolve_model_path(model_path)?;
        if verbose {
            eprintln!("[phonon] loading model from {}", model_path.display());
        }

        let engine = Engine::load(Some(model_path), DeviceArg::Cpu, Some(Precision::F32))
            .map_err(|e| anyhow!("load Phonon-2 model: {e}"))?;
        Ok(Self { engine, verbose })
    }
}

impl Transcriber for PhononTranscriber {
    fn transcribe(&mut self, pcm_f32_16khz_mono: &[f32]) -> Result<String> {
        if self.verbose {
            let stats = SampleStats::from(pcm_f32_16khz_mono);
            eprintln!(
                "[phonon] input samples={} duration={:.2}s peak={:.5} rms={:.5}",
                pcm_f32_16khz_mono.len(),
                pcm_f32_16khz_mono.len() as f32 / 16_000.0,
                stats.peak,
                stats.rms
            );
        }

        let words = self
            .engine
            .transcribe(pcm_f32_16khz_mono, CHUNK_SECS)
            .map_err(|e| anyhow!("Phonon-2 transcribe: {e}"))?;
        let transcript = text::join(&words).trim().to_string();

        if self.verbose {
            eprintln!(
                "[phonon] output words={} chars={} text={:?}",
                words.len(),
                transcript.chars().count(),
                transcript
            );
        }

        Ok(transcript)
    }
}

fn resolve_model_path(path: &Path) -> Result<PathBuf> {
    if path.is_dir() {
        let archive = path.join("phonon-2.bps.tar.zst");
        if archive.exists() {
            return Ok(archive);
        }

        if path.join("model.fermion").exists() && path.join("config.json").exists() {
            return Ok(path.to_path_buf());
        }
    }

    if path.exists() {
        return Ok(path.to_path_buf());
    }

    Err(anyhow!("Phonon-2 model not found at {}", path.display()))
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
    #[ignore = "loads the full Phonon-2 model; intended for local regression checks"]
    fn transcribes_this_is_a_test_fixture() -> Result<()> {
        let samples = read_wav_mono_f32("tests/fixtures/this-is-a-test.wav")?;
        let mut transcriber = PhononTranscriber::new(Path::new("models/phonon"), true)?;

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
