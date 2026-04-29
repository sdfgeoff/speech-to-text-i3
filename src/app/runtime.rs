use crate::app::config::AppConfig;
use crate::app::history::HistoryStore;
use crate::app::interfaces::{AudioInput, PasteEngine, Transcriber};
use crate::app::orchestrator::{Orchestrator, ReleaseOutcome};
use anyhow::Result;

pub struct Runtime<A, T, P>
where
    A: AudioInput,
    T: Transcriber,
    P: PasteEngine,
{
    orchestrator: Orchestrator<A, T, P>,
    config: AppConfig,
}

impl<A, T, P> Runtime<A, T, P>
where
    A: AudioInput,
    T: Transcriber,
    P: PasteEngine,
{
    pub fn new(audio: A, transcriber: T, paste: P, history: HistoryStore, config: AppConfig) -> Self {
        Self {
            orchestrator: Orchestrator::new(audio, transcriber, paste, history),
            config,
        }
    }

    pub fn on_press(&mut self) -> Result<bool> {
        self.orchestrator.on_hotkey_pressed()
    }

    pub fn on_release(&mut self) -> Result<ReleaseOutcome> {
        self.orchestrator.on_hotkey_released()
    }

    pub fn stream_partial(&mut self, window_ms: u64) -> Result<Option<String>> {
        self.orchestrator.stream_partial(window_ms)
    }

    pub fn history(&self) -> &HistoryStore {
        self.orchestrator.history()
    }

    pub fn history_mut(&mut self) -> &mut HistoryStore {
        self.orchestrator.history_mut()
    }

    pub fn copy_full_transcript(&mut self, transcript: &str) -> Result<()> {
        self.orchestrator.copy_full_transcript(transcript)
    }

    pub fn paste_chunk(&mut self, chunk: &str) -> Result<bool> {
        self.orchestrator.paste_chunk(chunk)
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }
}
