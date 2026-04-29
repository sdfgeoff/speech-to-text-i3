use crate::app::interfaces::AudioInput;
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

pub struct CpalInput {
    stream: Option<cpal::Stream>,
    samples: Arc<Mutex<Vec<f32>>>,
    is_recording: bool,
}

impl CpalInput {
    pub fn new() -> Self {
        Self {
            stream: None,
            samples: Arc::new(Mutex::new(Vec::new())),
            is_recording: false,
        }
    }
}

impl AudioInput for CpalInput {
    fn start(&mut self) -> Result<()> {
        if self.is_recording {
            return Ok(());
        }

        self.samples.lock().map_err(|_| anyhow!("poison"))?.clear();
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or_else(|| anyhow!("no input device"))?;
        let config = device.default_input_config().context("default input config")?;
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
                        s.extend(data.iter().map(|v| (*v as f32 / u16::MAX as f32) * 2.0 - 1.0));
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
        let data = self.samples.lock().map_err(|_| anyhow!("poison"))?.clone();
        Ok(data)
    }
}
