use crate::app::interfaces::PasteEngine;
use anyhow::Result;
use arboard::{Clipboard, LinuxClipboardKind, SetExtLinux};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use x11rb::protocol::xproto::ConnectionExt;

pub struct LinuxPasteEngine {
    clipboard: Clipboard,
    enigo: Enigo,
    paste_order: Vec<String>,
}

impl LinuxPasteEngine {
    pub fn new(paste_order: Vec<String>) -> Result<Self> {
        Ok(Self {
            clipboard: Clipboard::new()?,
            enigo: Enigo::new(&Settings::default())?,
            paste_order,
        })
    }

    fn send_combo(&mut self, combo: &str) -> Result<()> {
        match combo {
            "Ctrl+Shift+V" => {
                self.enigo.key(Key::Control, Direction::Press)?;
                self.enigo.key(Key::Shift, Direction::Press)?;
                self.enigo.key(Key::Unicode('v'), Direction::Click)?;
                self.enigo.key(Key::Shift, Direction::Release)?;
                self.enigo.key(Key::Control, Direction::Release)?;
            }
            "Ctrl+V" => {
                self.enigo.key(Key::Control, Direction::Press)?;
                self.enigo.key(Key::Unicode('v'), Direction::Click)?;
                self.enigo.key(Key::Control, Direction::Release)?;
            }
            "Shift+Insert" => {
                self.enigo.key(Key::Shift, Direction::Press)?;
                self.enigo.key(Key::Insert, Direction::Click)?;
                self.enigo.key(Key::Shift, Direction::Release)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn choose_single_combo(&self) -> String {
        if let Some(class) = focused_wm_class() {
            let c = class.to_lowercase();
            let terminal_like = [
                "alacritty",
                "kitty",
                "wezterm",
                "gnome-terminal",
                "konsole",
                "xterm",
                "st-256color",
                "terminator",
                "foot",
            ];
            if terminal_like.iter().any(|k| c.contains(k)) {
                return "Ctrl+Shift+V".to_string();
            }
        }
        if self.paste_order.iter().any(|c| c == "Ctrl+V") {
            return "Ctrl+V".to_string();
        }
        self.paste_order
            .first()
            .cloned()
            .unwrap_or_else(|| "Ctrl+V".to_string())
    }
}

impl PasteEngine for LinuxPasteEngine {
    fn copy_to_clipboards(&mut self, text: &str) -> Result<()> {
        self.clipboard.set_text(text.to_string())?;
        self.clipboard
            .set()
            .clipboard(LinuxClipboardKind::Primary)
            .text(text.to_string())?;
        Ok(())
    }

    fn paste_into_focused_window(&mut self) -> Result<bool> {
        let combo = self.choose_single_combo();
        self.send_combo(&combo)?;
        Ok(true)
    }
}

fn focused_wm_class() -> Option<String> {
    let (conn, _) = x11rb::connect(None).ok()?;
    let mut win = conn.get_input_focus().ok()?.reply().ok()?.focus;
    let atom = conn
        .intern_atom(false, b"WM_CLASS")
        .ok()?
        .reply()
        .ok()?
        .atom;
    for _ in 0..12 {
        let prop = conn
            .get_property(
                false,
                win,
                atom,
                x11rb::protocol::xproto::AtomEnum::STRING,
                0,
                u32::MAX,
            )
            .ok()?
            .reply()
            .ok()?;
        if !prop.value.is_empty() {
            let parts: Vec<&str> = prop
                .value
                .split(|b| *b == 0)
                .filter_map(|s| std::str::from_utf8(s).ok())
                .filter(|s| !s.is_empty())
                .collect();
            if !parts.is_empty() {
                return Some(parts.join(" "));
            }
        }

        let tree = conn.query_tree(win).ok()?.reply().ok()?;
        if tree.parent == win || tree.parent == 0 {
            break;
        }
        win = tree.parent;
    }
    None
}
