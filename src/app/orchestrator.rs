use crate::app::history::{HistoryEntry, HistoryStore};
use crate::app::interfaces::{AudioInput, PasteEngine, Transcriber};
use crate::app::state::{AppMode, RuntimeState};
use anyhow::Result;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Orchestrator<A, T, P>
where
    A: AudioInput,
    T: Transcriber,
    P: PasteEngine,
{
    state: RuntimeState,
    audio: A,
    transcriber: T,
    paste: P,
    history: HistoryStore,
}

impl<A, T, P> Orchestrator<A, T, P>
where
    A: AudioInput,
    T: Transcriber,
    P: PasteEngine,
{
    pub fn new(audio: A, transcriber: T, paste: P, history: HistoryStore) -> Self {
        Self {
            state: RuntimeState::default(),
            audio,
            transcriber,
            paste,
            history,
        }
    }

    pub fn on_hotkey_pressed(&mut self) -> Result<bool> {
        if !self.state.on_press() {
            return Ok(false);
        }
        self.audio.start()?;
        Ok(true)
    }

    pub fn on_hotkey_released(&mut self) -> Result<ReleaseOutcome> {
        if !self.state.on_release() {
            return Ok(ReleaseOutcome::Ignored);
        }

        let pcm = self.audio.stop()?;
        if pcm.is_empty() {
            self.state.mark_ready();
            return Ok(ReleaseOutcome::NoSpeechDetected);
        }
        let transcript = self.transcriber.transcribe(&pcm)?;

        if transcript.is_empty() {
            self.state.mark_ready();
            return Ok(ReleaseOutcome::NoSpeechDetected);
        }

        self.history.push(HistoryEntry {
            text: transcript.clone(),
            created_unix_ms: now_unix_ms(),
        });

        self.state.mark_ready();
        Ok(ReleaseOutcome::Finalized { transcript })
    }

    pub fn stream_partial(&mut self, window_ms: u64) -> Result<Option<String>> {
        if self.state.mode() != AppMode::Recording {
            return Ok(None);
        }
        let pcm = self.audio.snapshot()?;
        if pcm.is_empty() {
            return Ok(None);
        }

        let max_samples = if window_ms == 0 {
            0
        } else {
            ((window_ms as f32 / 1000.0) * 16_000.0) as usize
        };
        let slice = if pcm.len() > max_samples && max_samples > 0 {
            &pcm[pcm.len() - max_samples..]
        } else {
            &pcm
        };
        if slice.len() < 8_000 {
            return Ok(None);
        }

        let transcript = self.transcriber.transcribe(slice)?;
        if transcript.is_empty() {
            Ok(None)
        } else {
            Ok(Some(transcript))
        }
    }

    pub fn history(&self) -> &HistoryStore {
        &self.history
    }

    pub fn history_mut(&mut self) -> &mut HistoryStore {
        &mut self.history
    }

    pub fn copy_full_transcript(&mut self, transcript: &str) -> Result<()> {
        self.paste.copy_to_clipboards(transcript)
    }

    pub fn paste_chunk(&mut self, chunk: &str) -> Result<bool> {
        if chunk.trim().is_empty() {
            return Ok(false);
        }
        self.paste.copy_to_clipboards(chunk)?;
        self.paste.paste_into_focused_window()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseOutcome {
    Ignored,
    NoSpeechDetected,
    Finalized { transcript: String },
}

fn now_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeAudio {
        started: bool,
        data: Vec<f32>,
    }

    impl AudioInput for FakeAudio {
        fn start(&mut self) -> Result<()> {
            self.started = true;
            Ok(())
        }

        fn snapshot(&self) -> Result<Vec<f32>> {
            Ok(self.data.clone())
        }

        fn stop(&mut self) -> Result<Vec<f32>> {
            Ok(self.data.clone())
        }
    }

    struct FakeTranscriber {
        text: String,
    }

    impl Transcriber for FakeTranscriber {
        fn transcribe(&mut self, _pcm_f32_16khz_mono: &[f32]) -> Result<String> {
            Ok(self.text.clone())
        }
    }

    struct FakePaste {
        pasted: bool,
        copied: Vec<String>,
    }

    impl PasteEngine for FakePaste {
        fn copy_to_clipboards(&mut self, text: &str) -> Result<()> {
            self.copied.push(text.to_string());
            Ok(())
        }

        fn paste_into_focused_window(&mut self) -> Result<bool> {
            Ok(self.pasted)
        }
    }

    fn build_history() -> HistoryStore {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("history.json");
        HistoryStore::load_or_create(&path, 10).expect("history")
    }

    #[test]
    fn release_flow_pasted() {
        let mut orch = Orchestrator::new(
            FakeAudio {
                started: false,
                data: vec![0.1],
            },
            FakeTranscriber {
                text: "hello".into(),
            },
            FakePaste {
                pasted: true,
                copied: vec![],
            },
            build_history(),
        );

        assert!(orch.on_hotkey_pressed().expect("press"));
        assert_eq!(
            orch.on_hotkey_released().expect("release"),
            ReleaseOutcome::Finalized {
                transcript: "hello".into()
            }
        );
        assert_eq!(orch.history().entries().len(), 1);
    }

    #[test]
    fn no_speech_does_not_copy_or_store() {
        let mut orch = Orchestrator::new(
            FakeAudio {
                started: false,
                data: vec![0.1],
            },
            FakeTranscriber {
                text: String::new(),
            },
            FakePaste {
                pasted: true,
                copied: vec![],
            },
            build_history(),
        );

        assert!(orch.on_hotkey_pressed().expect("press"));
        assert_eq!(
            orch.on_hotkey_released().expect("release"),
            ReleaseOutcome::NoSpeechDetected
        );
        assert_eq!(orch.history().entries().len(), 0);
    }

    #[test]
    fn empty_pcm_is_treated_as_no_speech() {
        struct PanicTranscriber;
        impl Transcriber for PanicTranscriber {
            fn transcribe(&mut self, _pcm_f32_16khz_mono: &[f32]) -> Result<String> {
                panic!("transcriber must not be called for empty PCM");
            }
        }

        let mut orch = Orchestrator::new(
            FakeAudio {
                started: false,
                data: vec![],
            },
            PanicTranscriber,
            FakePaste {
                pasted: true,
                copied: vec![],
            },
            build_history(),
        );

        assert!(orch.on_hotkey_pressed().expect("press"));
        assert_eq!(
            orch.on_hotkey_released().expect("release"),
            ReleaseOutcome::NoSpeechDetected
        );
        assert_eq!(orch.history().entries().len(), 0);
    }
}
