#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Ready,
    Recording,
    Transcribing,
    Error,
}

#[derive(Debug, Clone)]
pub struct RuntimeState {
    mode: AppMode,
    hotkey_held: bool,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            mode: AppMode::Ready,
            hotkey_held: false,
        }
    }
}

impl RuntimeState {
    pub fn mode(&self) -> AppMode {
        self.mode
    }

    pub fn on_press(&mut self) -> bool {
        if self.hotkey_held || self.mode != AppMode::Ready {
            return false;
        }
        self.hotkey_held = true;
        self.mode = AppMode::Recording;
        true
    }

    pub fn on_release(&mut self) -> bool {
        if !self.hotkey_held || self.mode != AppMode::Recording {
            return false;
        }
        self.hotkey_held = false;
        self.mode = AppMode::Transcribing;
        true
    }

    pub fn mark_ready(&mut self) {
        self.mode = AppMode::Ready;
    }

    pub fn mark_error(&mut self) {
        self.mode = AppMode::Error;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_repeat_press_events() {
        let mut state = RuntimeState::default();

        assert!(state.on_press());
        assert_eq!(state.mode(), AppMode::Recording);

        assert!(!state.on_press());
        assert_eq!(state.mode(), AppMode::Recording);
    }

    #[test]
    fn transitions_press_to_release() {
        let mut state = RuntimeState::default();

        assert!(state.on_press());
        assert!(state.on_release());
        assert_eq!(state.mode(), AppMode::Transcribing);

        state.mark_ready();
        assert_eq!(state.mode(), AppMode::Ready);
    }
}
