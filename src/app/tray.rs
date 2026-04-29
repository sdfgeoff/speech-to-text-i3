use crate::app::history::HistoryStore;
use anyhow::Result;
use arboard::{Clipboard, LinuxClipboardKind, SetExtLinux};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tray::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

#[derive(Clone)]
pub struct SharedTrayState {
    pub status: Arc<Mutex<String>>,
    pub history: Arc<Mutex<Vec<String>>>,
}

pub struct TrayHandle {
    icon: Arc<Mutex<tray::TrayIcon>>,
    last_right_click: Arc<Mutex<Option<Instant>>>,
    hotkey: String,
    recording: Arc<Mutex<bool>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    None,
    Quit,
    ToggleRecord,
}

impl TrayHandle {
    pub fn poll(&self, state: &SharedTrayState) -> TrayAction {
        let rx = TrayIconEvent::receiver();
        let Ok(event) = rx.try_recv() else {
            return TrayAction::None;
        };
        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Down,
                ..
            } => TrayAction::ToggleRecord,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => TrayAction::None,
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Down,
                ..
            } => {
                if self.should_ignore_right_click() {
                    return TrayAction::None;
                }
                self.drain_pending_click_events();
                pick_and_copy_history(state);
                TrayAction::None
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                ..
            } => TrayAction::None,
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => TrayAction::Quit,
            _ => TrayAction::None,
        }
    }

    fn should_ignore_right_click(&self) -> bool {
        let mut last = match self.last_right_click.lock() {
            Ok(v) => v,
            Err(_) => return false,
        };
        let now = Instant::now();
        if let Some(prev) = *last {
            if now.duration_since(prev) < Duration::from_millis(300) {
                *last = Some(now);
                return true;
            }
        }
        *last = Some(now);
        false
    }

    fn drain_pending_click_events(&self) {
        let rx = TrayIconEvent::receiver();
        while rx.try_recv().is_ok() {
        }
    }

    pub fn set_recording(&self, recording: bool) {
        if let Ok(mut r) = self.recording.lock() {
            *r = recording;
        }
        let icon = if recording {
            build_mic_icon([46, 204, 113, 255])
        } else {
            build_mic_icon([230, 230, 230, 255])
        };
        if let Ok(icon_handle) = self.icon.lock() {
            let _ = icon_handle.set_icon(Some(icon));
        }
    }

    pub fn reregister(&self) {
        let recording = self.recording.lock().map(|r| *r).unwrap_or(false);
        let color = if recording {
            [46, 204, 113, 255]
        } else {
            [230, 230, 230, 255]
        };
        match TrayIconBuilder::new()
            .with_tooltip(format!("speech-to-text (hotkey: {})", self.hotkey))
            .with_icon(build_mic_icon(color))
            .build()
        {
            Ok(new_icon) => {
                if let Ok(mut icon_handle) = self.icon.lock() {
                    *icon_handle = new_icon;
                }
                eprintln!("[tray] re-registered tray icon");
            }
            Err(err) => {
                eprintln!("[tray] re-register failed: {err}");
            }
        }
    }
}

pub fn spawn_tray(history: &HistoryStore, hotkey: &str) -> Result<(SharedTrayState, TrayHandle)> {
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

    let mut icon_result = None;
    for attempt in 1..=20 {
        match TrayIconBuilder::new()
            .with_tooltip(format!("speech-to-text (hotkey: {hotkey})"))
            .with_icon(build_mic_icon([230, 230, 230, 255]))
            .build()
        {
            Ok(icon) => {
                eprintln!("[tray] initialized on attempt {attempt}");
                icon_result = Some(icon);
                break;
            }
            Err(err) => {
                eprintln!("[tray] init attempt {attempt} failed: {err}");
                thread::sleep(Duration::from_millis(500));
            }
        }
    }
    let icon = icon_result.ok_or_else(|| anyhow::anyhow!("failed to create tray icon"))?;

    Ok((
        state,
        TrayHandle {
            icon: Arc::new(Mutex::new(icon)),
            last_right_click: Arc::new(Mutex::new(None)),
            hotkey: hotkey.to_string(),
            recording: Arc::new(Mutex::new(false)),
        },
    ))
}

fn build_mic_icon(color: [u8; 4]) -> Icon {
    let mut data = vec![0u8; 16 * 16 * 4];
    let fg = color;

    // Mic head
    for y in 2..9 {
        for x in 5..11 {
            if (x == 5 || x == 10) && (y == 2 || y == 8) {
                continue;
            }
            set_px(&mut data, x, y, fg);
        }
    }
    // Stem
    for y in 9..12 {
        set_px(&mut data, 7, y, fg);
        set_px(&mut data, 8, y, fg);
    }
    // Base
    for x in 5..11 {
        set_px(&mut data, x, 13, fg);
    }
    Icon::from_rgba(data, 16, 16).expect("valid icon")
}

fn set_px(buf: &mut [u8], x: usize, y: usize, rgba: [u8; 4]) {
    let idx = (y * 16 + x) * 4;
    if idx + 3 < buf.len() {
        buf[idx..idx + 4].copy_from_slice(&rgba);
    }
}

fn pick_and_copy_history(state: &SharedTrayState) {
    let history = match state.history.lock() {
        Ok(h) => h.clone(),
        Err(_) => return,
    };
    if history.is_empty() {
        return;
    }

    if let Some(selected) = pick_with_dmenu(&history) {
        let _ = copy_to_clipboards(&selected);
    }
}

fn pick_with_dmenu(items: &[String]) -> Option<String> {
    let mut child = Command::new("dmenu")
        .arg("-i")
        .arg("-l")
        .arg("10")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;

    {
        let stdin = child.stdin.as_mut()?;
        for item in items {
            let one_line = item.replace('\n', " ");
            let _ = writeln!(stdin, "{one_line}");
        }
    }

    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if chosen.is_empty() {
        None
    } else {
        Some(chosen)
    }
}

fn copy_to_clipboards(text: &str) -> Result<()> {
    let mut clipboard = Clipboard::new()?;
    clipboard.set_text(text.to_string())?;
    clipboard
        .set()
        .clipboard(LinuxClipboardKind::Primary)
        .text(text.to_string())?;
    Ok(())
}
