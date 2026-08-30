use anyhow::Result;

pub trait AudioInput {
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<Vec<f32>>;
}

pub trait Transcriber {
    fn transcribe(&mut self, pcm_f32_16khz_mono: &[f32]) -> Result<String>;
}

impl<T: Transcriber + ?Sized> Transcriber for Box<T> {
    fn transcribe(&mut self, pcm_f32_16khz_mono: &[f32]) -> Result<String> {
        self.as_mut().transcribe(pcm_f32_16khz_mono)
    }
}

pub trait PasteEngine {
    fn copy_to_clipboards(&mut self, text: &str) -> Result<()>;
    fn paste_into_focused_window(&mut self) -> Result<bool>;
}

pub trait HotkeySource {
    fn poll_event(&mut self) -> Option<HotkeyEvent>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    Pressed,
    Released,
}
