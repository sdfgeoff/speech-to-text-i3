use crate::app::history::{HistoryEntry, HistoryStore};
use crate::app::interfaces::{AudioInput, PasteEngine, Transcriber};
use crate::app::state::RuntimeState;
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
        let mut transcript = self.transcriber.transcribe(&pcm)?;

        if transcript.is_empty() {
            self.state.mark_ready();
            return Ok(ReleaseOutcome::NoSpeechDetected);
        }
        ensure_trailing_space(&mut transcript);

        self.paste.copy_to_clipboards(&transcript)?;
        let pasted = self.paste.paste_into_focused_window()?;

        self.history.push(HistoryEntry {
            text: transcript,
            created_unix_ms: now_unix_ms(),
        });

        self.state.mark_ready();
        if pasted {
            Ok(ReleaseOutcome::Pasted)
        } else {
            Ok(ReleaseOutcome::CopiedOnly)
        }
    }

    pub fn history(&self) -> &HistoryStore {
        &self.history
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseOutcome {
    Ignored,
    NoSpeechDetected,
    Pasted,
    CopiedOnly,
}

fn now_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn ensure_trailing_space(text: &mut String) {
    if !text.ends_with(char::is_whitespace) {
        text.push(' ');
    }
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
            ReleaseOutcome::Pasted
        );
        assert_eq!(orch.history().entries().len(), 1);
        assert_eq!(orch.history().entries()[0].text, "hello ");
    }

    #[test]
    fn release_flow_does_not_duplicate_existing_separator() {
        let mut orch = Orchestrator::new(
            FakeAudio {
                started: false,
                data: vec![0.1],
            },
            FakeTranscriber {
                text: "hello ".into(),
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
            ReleaseOutcome::Pasted
        );
        assert_eq!(orch.history().entries()[0].text, "hello ");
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
