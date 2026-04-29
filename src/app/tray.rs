use crate::app::history::HistoryStore;
use arboard::{Clipboard, LinuxClipboardKind, SetExtLinux};
use ksni::{
    menu::{StandardItem, SubMenu},
    MenuItem, Tray, TrayService,
};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct SharedTrayState {
    pub status: Arc<Mutex<String>>,
    pub history: Arc<Mutex<Vec<String>>>,
}

pub struct AppTray {
    pub state: SharedTrayState,
}

impl Tray for AppTray {
    fn title(&self) -> String {
        "Speech-to-Text".into()
    }

    fn icon_name(&self) -> String {
        let status = self.state.status.lock().ok().map(|s| s.clone()).unwrap_or_default();
        match status.as_str() {
            "recording" => "media-record".into(),
            "error" => "dialog-warning".into(),
            _ => "audio-input-microphone".into(),
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let history = self
            .state
            .history
            .lock()
            .ok()
            .map(|h| h.clone())
            .unwrap_or_default();

        let mut recent_items = vec![];
        for entry in history.into_iter().take(10) {
            let text = entry.clone();
            recent_items.push(
                StandardItem {
                    label: entry,
                    enabled: true,
                    activate: Box::new(move |_| {
                        if let Ok(mut clipboard) = Clipboard::new() {
                            let _ = clipboard.set_text(text.clone());
                            let _ = clipboard
                                .set()
                                .clipboard(LinuxClipboardKind::Primary)
                                .text(text.clone());
                        }
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        let state_for_clear = self.state.clone();
        let mut items = vec![SubMenu {
            label: "Recent".into(),
            submenu: recent_items,
            ..Default::default()
        }
        .into()];
        items.push(StandardItem {
            label: "Clear history".into(),
            enabled: true,
            activate: Box::new(move |_| {
                if let Ok(mut h) = state_for_clear.history.lock() {
                    h.clear();
                }
            }),
            ..Default::default()
        }
        .into());
        items.push(StandardItem {
            label: "Quit".into(),
            enabled: true,
            activate: Box::new(|_| std::process::exit(0)),
            ..Default::default()
        }
        .into());
        items
    }
}

pub fn spawn_tray(history: &HistoryStore) -> SharedTrayState {
    let state = SharedTrayState {
        status: Arc::new(Mutex::new("ready".into())),
        history: Arc::new(Mutex::new(
            history
                .entries()
                .iter()
                .map(|e| e.text.clone())
                .collect::<Vec<_>>(),
        )),
    };

    let service = TrayService::new(AppTray { state: state.clone() });
    service.spawn();
    state
}
