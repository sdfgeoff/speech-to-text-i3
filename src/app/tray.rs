use crate::app::history::HistoryStore;
use anyhow::Result;
use arboard::{Clipboard, LinuxClipboardKind, SetExtLinux};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tray::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

#[derive(Clone)]
pub struct SharedTrayState {
    pub status: Arc<Mutex<String>>,
    pub history: Arc<Mutex<Vec<String>>>,
}

pub struct TrayHandle {
    _icon: tray::TrayIcon,
    last_right_click: Arc<Mutex<Option<Instant>>>,
    verbose: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    None,
    Quit,
}

impl TrayHandle {
    pub fn poll(&self, state: &SharedTrayState) -> TrayAction {
        let rx = TrayIconEvent::receiver();
        let Ok(event) = rx.try_recv() else {
            return TrayAction::None;
        };
        if self.verbose {
            eprintln!("[tray] event: {:?}", event);
        }

        match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } => {
                if self.verbose {
                    eprintln!("[tray] left click -> copy latest");
                }
                copy_latest(state);
                TrayAction::None
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Down,
                ..
            } => {
                if self.should_ignore_right_click() {
                    if self.verbose {
                        eprintln!("[tray] right click ignored by debounce");
                    }
                    return TrayAction::None;
                }
                let drained = self.drain_pending_click_events();
                if self.verbose {
                    eprintln!("[tray] right click accepted, drained {} queued events, launching dmenu", drained);
                }
                pick_and_copy_history(state);
                TrayAction::None
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                ..
            } => {
                if self.verbose {
                    eprintln!("[tray] right click up ignored");
                }
                TrayAction::None
            }
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                if self.verbose {
                    eprintln!("[tray] double left click -> quit");
                }
                TrayAction::Quit
            }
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

    fn drain_pending_click_events(&self) -> usize {
        let rx = TrayIconEvent::receiver();
        let mut n = 0usize;
        while rx.try_recv().is_ok() {
            n += 1;
        }
        n
    }
}

pub fn spawn_tray(history: &HistoryStore, verbose: bool) -> Result<(SharedTrayState, TrayHandle)> {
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

    let icon = TrayIconBuilder::new()
        .with_tooltip("speech-to-text")
        .with_icon(build_square_icon([220, 220, 220, 255]))
        .build()?;

    Ok((
        state,
        TrayHandle {
            _icon: icon,
            last_right_click: Arc::new(Mutex::new(None)),
            verbose,
        },
    ))
}

fn build_square_icon(rgba: [u8; 4]) -> Icon {
    let mut data = vec![0u8; 16 * 16 * 4];
    for px in data.chunks_exact_mut(4) {
        px.copy_from_slice(&rgba);
    }
    Icon::from_rgba(data, 16, 16).expect("valid icon")
}

fn copy_latest(state: &SharedTrayState) {
    let history = match state.history.lock() {
        Ok(h) => h,
        Err(_) => return,
    };
    if let Some(first) = history.first() {
        let _ = copy_to_clipboards(first);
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
