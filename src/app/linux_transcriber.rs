use crate::app::interfaces::Transcriber;
use crate::app::packaged_model::{self, PayloadKind};
use anyhow::{Result, anyhow};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub struct WhisperTranscriber {
    ctx: WhisperContext,
}

impl WhisperTranscriber {
    pub fn new_from_packaged_or_file(fallback_model_path: &str) -> Result<Self> {
        let ctx = match packaged_model::load_from_current_executable() {
            Ok(payload) if payload.kind() == PayloadKind::RawModel => {
                WhisperContext::new_from_buffer_with_params(
                    payload.bytes(),
                    WhisperContextParameters::default(),
                )
                .map_err(|e| anyhow!("load packaged whisper model: {e}"))?
            }
            Err(_) => WhisperContext::new_with_params(
                fallback_model_path,
                WhisperContextParameters::default(),
            )
            .map_err(|e| anyhow!("load whisper model from file: {e}"))?,
            Ok(_) => WhisperContext::new_with_params(
                fallback_model_path,
                WhisperContextParameters::default(),
            )
            .map_err(|e| anyhow!("load whisper model from file: {e}"))?,
        };
        Ok(Self { ctx })
    }
}

impl Transcriber for WhisperTranscriber {
    fn transcribe(&mut self, pcm_f32_16khz_mono: &[f32]) -> Result<String> {
        let mut state = self
            .ctx
            .create_state()
            .map_err(|e| anyhow!("create state: {e}"))?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some("en"));
        params.set_n_threads(4);
        state
            .full(params, pcm_f32_16khz_mono)
            .map_err(|e| anyhow!("whisper full: {e}"))?;

        let mut out = String::new();
        let n = state.full_n_segments();
        for i in 0..n {
            let seg = state
                .get_segment(i)
                .ok_or_else(|| anyhow!("missing segment at index {i}"))?;
            out.push_str(&seg.to_string());
        }
        Ok(out)
    }
}
