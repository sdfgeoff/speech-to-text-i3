# speech-to-text

Local Linux tray speech-to-text daemon for i3/X11.

## Features
- Tray app with status icon and menu (`Recent` submenu, `Clear history`, `Quit`).
- Push-to-talk via global X11 hotkey (`Alt+Space` default).
- Local Whisper transcription (`ggml-base.en`) embedded in binary via `include_bytes!`.
- Clipboard copy + paste attempt into focused window.
- Persistent transcript history (last 10 by default).

## Paths
- Config: `~/.config/speech-to-text/config.toml`
- State/history/lock: `~/.local/state/speech-to-text/`

Config and state directories/files are auto-created on first launch.

## Build
```bash
cargo build --release
```

## Run
```bash
./target/release/speech_to_text_tray
```

Verbose run:
```bash
./target/release/speech_to_text_tray -v
```

## i3
Default hotkey is `Alt+Space` and is grabbed directly by the app on X11.
If it conflicts with existing i3 bindings, remove/rebind the conflicting i3 mapping.

## Model Artifact
`models/ggml-base.en.bin` is tracked via Git LFS.
