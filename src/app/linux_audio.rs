use crate::app::interfaces::AudioInput;
use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

const TARGET_SAMPLE_RATE: u32 = 16_000;

pub struct CpalInput {
    stream: Option<cpal::Stream>,
    samples: Arc<Mutex<Vec<f32>>>,
    is_recording: bool,
    input_sample_rate: u32,
    input_channels: u16,
    preferred_device_name: Option<String>,
    verbose: bool,
}

impl CpalInput {
    pub fn new_with_verbose(preferred_device_name: Option<String>, verbose: bool) -> Self {
        Self {
            stream: None,
            samples: Arc::new(Mutex::new(Vec::new())),
            is_recording: false,
            input_sample_rate: TARGET_SAMPLE_RATE,
            input_channels: 1,
            preferred_device_name,
            verbose,
        }
    }

    pub fn list_input_devices() -> Result<Vec<String>> {
        let host = cpal::default_host();
        let mut out = vec![];
        for device in host.input_devices().context("enumerate input devices")? {
            out.push(device.name().unwrap_or_else(|_| "<unknown>".to_string()));
        }
        Ok(out)
    }

    fn select_input_device(&self, host: &cpal::Host) -> Result<cpal::Device> {
        if let Some(wanted) = &self.preferred_device_name {
            let wanted_l = wanted.to_lowercase();
            for device in host.input_devices().context("enumerate input devices")? {
                let name = device.name().unwrap_or_default();
                if name.to_lowercase().contains(&wanted_l) {
                    return Ok(device);
                }
            }
            return Err(anyhow!("input device not found matching '{wanted}'"));
        }

        host.default_input_device()
            .ok_or_else(|| anyhow!("no default input device"))
    }
}

impl AudioInput for CpalInput {
    fn start(&mut self) -> Result<()> {
        if self.is_recording {
            return Ok(());
        }

        self.samples.lock().map_err(|_| anyhow!("poison"))?.clear();
        let host = cpal::default_host();
        let device = self.select_input_device(&host)?;
        let config = device
            .default_input_config()
            .context("default input config")?;
        self.input_sample_rate = config.sample_rate().0;
        self.input_channels = config.channels();
        if self.verbose {
            let device_name = device.name().unwrap_or_else(|_| "<unknown>".to_string());
            eprintln!(
                "[audio] recording from '{device_name}' format={:?} sample_rate={} channels={}",
                config.sample_format(),
                self.input_sample_rate,
                self.input_channels
            );
        }

        let samples = self.samples.clone();
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(
                &config.clone().into(),
                move |data: &[f32], _| {
                    if let Ok(mut s) = samples.lock() {
                        s.extend_from_slice(data);
                    }
                },
                move |err| eprintln!("audio stream error: {err}"),
                None,
            )?,
            cpal::SampleFormat::I16 => device.build_input_stream(
                &config.clone().into(),
                move |data: &[i16], _| {
                    if let Ok(mut s) = samples.lock() {
                        s.extend(data.iter().map(|v| *v as f32 / i16::MAX as f32));
                    }
                },
                move |err| eprintln!("audio stream error: {err}"),
                None,
            )?,
            cpal::SampleFormat::U16 => device.build_input_stream(
                &config.clone().into(),
                move |data: &[u16], _| {
                    if let Ok(mut s) = samples.lock() {
                        s.extend(
                            data.iter()
                                .map(|v| (*v as f32 / u16::MAX as f32) * 2.0 - 1.0),
                        );
                    }
                },
                move |err| eprintln!("audio stream error: {err}"),
                None,
            )?,
            other => return Err(anyhow!("unsupported sample format: {other:?}")),
        };

        stream.play()?;
        self.stream = Some(stream);
        self.is_recording = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<Vec<f32>> {
        self.is_recording = false;
        self.stream.take();
        let interleaved = self.samples.lock().map_err(|_| anyhow!("poison"))?.clone();
        if interleaved.is_empty() {
            return Ok(vec![]);
        }

        let mono = downmix_to_mono(&interleaved, self.input_channels);
        let pcm16k = resample_linear(&mono, self.input_sample_rate, TARGET_SAMPLE_RATE);
        if self.verbose {
            let stats = SampleStats::from(&pcm16k);
            eprintln!(
                "[audio] captured input_samples={} mono_samples={} pcm16k_samples={} duration={:.2}s peak={:.5} rms={:.5}",
                interleaved.len(),
                mono.len(),
                pcm16k.len(),
                pcm16k.len() as f32 / TARGET_SAMPLE_RATE as f32,
                stats.peak,
                stats.rms
            );
        }
        Ok(pcm16k)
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

pub(crate) fn downmix_to_mono(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    if ch == 1 {
        return interleaved.to_vec();
    }

    let mut out = Vec::with_capacity(interleaved.len() / ch);
    for frame in interleaved.chunks(ch) {
        let sum: f32 = frame.iter().copied().sum();
        out.push(sum / frame.len() as f32);
    }
    out
}

pub(crate) fn resample_linear(input: &[f32], in_rate: u32, out_rate: u32) -> Vec<f32> {
    if input.is_empty() || in_rate == 0 || out_rate == 0 {
        return vec![];
    }
    if in_rate == out_rate {
        return input.to_vec();
    }

    let ratio = in_rate as f64 / out_rate as f64;
    let out_len = ((input.len() as f64) * (out_rate as f64) / (in_rate as f64)).round() as usize;
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = (i as f64) * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;

        let a = input.get(idx).copied().unwrap_or(0.0);
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_stereo_to_mono() {
        let stereo = vec![1.0, -1.0, 0.5, 0.5];
        let mono = downmix_to_mono(&stereo, 2);
        assert_eq!(mono, vec![0.0, 0.5]);
    }

    #[test]
    fn resample_48k_to_16k_keeps_non_empty() {
        let input = vec![0.0; 48_000];
        let out = resample_linear(&input, 48_000, 16_000);
        assert!(!out.is_empty());
        assert!((out.len() as i64 - 16_000).abs() <= 1);
    }
}
