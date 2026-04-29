# speech-to-text

Local Linux tray speech-to-text daemon for i3/X11.

## Features
- Native XEmbed tray icon (compatible with i3bar tray).
- Left-click tray icon toggles recording (start/stop).
- Right-click tray icon opens `dmenu` chooser of recent transcripts and copies selected item.
- Double-left-click tray icon quits app.
- Push-to-talk via global X11 hotkey (`Alt+Space` default).
- Streaming partial transcription while recording (configurable in `config.toml`).
- Local Whisper transcription (`ggml-medium.en-q5_0`) packaged into a single executable artifact post-build.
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

## Package Single File
Create one distributable executable that contains both the app and model:
```bash
scripts/package-single-file.sh
```
Output:
- `target/release/speech_to_text_tray.single`

Run packaged binary:
```bash
./target/release/speech_to_text_tray.single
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
Tray icon uses native XEmbed so it is compatible with i3bar directly.

## Audio Device Selection
By default, the system default input device is used.
To force a specific input, set `input_device_name` in `~/.config/speech-to-text/config.toml` to a substring of the desired device name.
Run with `-v` to print detected input device names.

## Streaming Config
Streaming partial transcription is controlled in `~/.config/speech-to-text/config.toml`:
- `streaming_enabled` (default `true`)
- `streaming_step_ms` (default `900`)
- `streaming_window_ms` (default `6000`)

## Model Artifact
`models/ggml-medium.en-q5_0.bin` is tracked via Git LFS and appended to the release binary by `scripts/package-single-file.sh`.
