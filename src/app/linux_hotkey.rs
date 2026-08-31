use crate::app::interfaces::{HotkeyEvent, HotkeySource};
use anyhow::{Context, Result, anyhow};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xkb::{BoolCtrl, ConnectionExt as XkbConnectionExt, PerClientFlag};
use x11rb::protocol::xproto::{ConnectionExt, EventMask, GrabMode, KeyButMask, ModMask};
use x11rb::rust_connection::RustConnection;

pub struct X11HotkeySource {
    conn: RustConnection,
    keycode: u8,
}

impl X11HotkeySource {
    pub fn new_alt_space() -> Result<Self> {
        let (conn, screen_num) = x11rb::connect(None)?;
        let setup = conn.setup();
        let screen = &setup.roots[screen_num];
        let root = screen.root;

        let keycode =
            keycode_for_keysym(&conn, 0x20).ok_or_else(|| anyhow!("space keycode not found"))?;

        let _ = enable_detectable_auto_repeat(&conn);

        conn.change_window_attributes(
            root,
            &x11rb::protocol::xproto::ChangeWindowAttributesAux::new()
                .event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE),
        )?;

        let mods = [
            ModMask::M1,
            ModMask::M1 | ModMask::LOCK,
            ModMask::M1 | ModMask::M2,
            ModMask::M1 | ModMask::M2 | ModMask::LOCK,
        ];
        for m in mods {
            conn.grab_key(false, root, m, keycode, GrabMode::ASYNC, GrabMode::ASYNC)
                .with_context(|| "grab Alt+Space")?;
        }
        conn.flush()?;

        Ok(Self { conn, keycode })
    }
}

impl HotkeySource for X11HotkeySource {
    fn poll_event(&mut self) -> Option<HotkeyEvent> {
        let event = self.conn.poll_for_event().ok()??;
        match event {
            Event::KeyPress(e)
                if e.detail == self.keycode && e.state.contains(KeyButMask::MOD1) =>
            {
                Some(HotkeyEvent::Pressed)
            }
            Event::KeyRelease(e) if e.detail == self.keycode => {
                if keycode_is_currently_down(&self.conn, self.keycode).unwrap_or(false) {
                    None
                } else {
                    Some(HotkeyEvent::Released)
                }
            }
            _ => None,
        }
    }
}

fn keycode_for_keysym(conn: &RustConnection, target: u32) -> Option<u8> {
    let setup = conn.setup();
    let first = setup.min_keycode;
    let count = setup.max_keycode - setup.min_keycode + 1;
    let reply = conn.get_keyboard_mapping(first, count).ok()?.reply().ok()?;
    let per = reply.keysyms_per_keycode as usize;
    for (idx, chunk) in reply.keysyms.chunks(per).enumerate() {
        if chunk.contains(&target) {
            return Some(first + idx as u8);
        }
    }
    None
}

fn enable_detectable_auto_repeat(conn: &RustConnection) -> Result<()> {
    let reply = conn.xkb_use_extension(1, 0)?.reply()?;
    if !reply.supported {
        return Ok(());
    }

    conn.xkb_per_client_flags(
        256,
        PerClientFlag::DETECTABLE_AUTO_REPEAT,
        PerClientFlag::DETECTABLE_AUTO_REPEAT,
        BoolCtrl::default(),
        BoolCtrl::default(),
        BoolCtrl::default(),
    )?
    .reply()?;
    Ok(())
}

fn keycode_is_currently_down(conn: &RustConnection, keycode: u8) -> Option<bool> {
    let map = conn.query_keymap().ok()?.reply().ok()?.keys;
    let byte = (keycode / 8) as usize;
    let bit = keycode % 8;
    map.get(byte).map(|b| (b & (1 << bit)) != 0)
}
