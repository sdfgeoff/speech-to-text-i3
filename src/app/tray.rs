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
        while rx.try_recv().is_ok() {}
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
    const SIZE: usize = 24;
    const SAMPLES: usize = 4;
    let mut data = vec![0u8; SIZE * SIZE * 4];

    // Supersample the rounded silhouette so it stays legible at tray sizes.
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut coverage = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    let head_y = py.clamp(6.0, 11.0);
                    let head = (px - 12.0).hypot(py - head_y) <= 3.5;
                    let arc_radius = (px - 12.0).hypot(py - 11.0);
                    let arc = py >= 11.0 && (5.5..=7.5).contains(&arc_radius);
                    let sides = (5.5..=7.5).contains(&px) || (16.5..=18.5).contains(&px);
                    let sides = sides && (9.0..=11.0).contains(&py);
                    let stem = (11.0..=13.0).contains(&px) && (17.0..=20.0).contains(&py);
                    let base = (px - px.clamp(8.5, 15.5)).hypot(py - 21.0) <= 1.0;
                    if head || arc || sides || stem || base {
                        coverage += 1;
                    }
                }
            }
            let idx = (y * SIZE + x) * 4;
            data[idx..idx + 3].copy_from_slice(&color[..3]);
            data[idx + 3] = (u32::from(color[3]) * coverage / (SAMPLES * SAMPLES) as u32) as u8;
        }
    }
    Icon::from_rgba(data, SIZE as u32, SIZE as u32).expect("valid icon")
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
