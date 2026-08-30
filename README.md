# speech-to-text

Local Linux tray speech-to-text daemon for i3/X11.

## Features
- Native XEmbed tray icon (compatible with i3bar tray).
- Left-click tray icon toggles recording (start/stop).
- Right-click tray icon opens `dmenu` chooser of recent transcripts and copies selected item.
- Double-left-click tray icon quits app.
- Push-to-talk via global X11 hotkey (`Alt+Space` default).
- Local transcription, with Whisper (`ggml-small.en`) as the default backend.
- Optional Parakeet backend using a packaged model directory extracted from the executable on first run.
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

Package a Parakeet model directory instead:
```bash
make package-parakeet
```

This expects `models/parakeet/` to contain the files required by `parakeet-rs`, including `model.onnx`, `model.onnx_data`, `config.json`, `preprocessor_config.json`, `tokenizer.json`, and `tokenizer_config.json`.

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

## Model Artifact
`models/ggml-small.en.bin` is tracked via Git LFS and appended to the release binary by `scripts/package-single-file.sh`.

The package script also accepts a model directory. Directory payloads are appended to the executable as a custom archive and extracted on first run to `~/.local/state/speech-to-text/models/`.

## Backend Selection
Default config uses Whisper:
```toml
backend = "whisper"
```

To use a bundled or local Parakeet model directory:
```toml
backend = "parakeet"
parakeet_model_dir = "models/parakeet"
```

For a packaged Parakeet binary, the bundled directory payload is preferred over `parakeet_model_dir`.
