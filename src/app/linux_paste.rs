use crate::app::interfaces::PasteEngine;
use anyhow::Result;
use arboard::{Clipboard, LinuxClipboardKind, SetExtLinux};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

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
        let order = self.paste_order.clone();
        for combo in order {
            self.send_combo(&combo)?;
        }
        Ok(true)
    }
}
