# Speech-to-Text Tray App Spec (v1)

## Goal
Build a Linux desktop speech-to-text application as a **single Rust binary** that:
- Runs from the system tray/taskbar.
- Uses push-to-talk hotkey.
- Transcribes locally with a bundled Whisper model.
- Copies transcript to clipboard and attempts paste into focused window.
- Keeps recent transcript history for re-copy via tray menu.

## Platform and Environment
- Primary target: current user system.
- Desktop/session target for v1: **i3 on X11**.
- Wayland support is explicitly out of scope for v1.

## Model and Inference
- Fully local inference, no network dependency.
- Default model family: Whisper via Rust bindings to `whisper.cpp`.
- Optional backend: Parakeet via `parakeet-rs`, loaded from a model directory.
- Rust package direction: `whisper-rs` for v1.
- Model selection: **`ggml-small.en`**.
- Language: English-only.
- Model shipping requirement: single-file runtime artifact with model appended to executable payload (no external runtime model file).
- Directory-model shipping requirement: append a directory archive to the executable and extract it under XDG state on first run.
- Model artifact policy: committed in repo using **Git LFS**.
- Model load strategy: eager load at startup.
- Failure mode: if model fails to load, app still runs tray-only with obvious error icon and recording disabled.

## Input, Hotkey, and Recording
- Hotkey mechanism: app-managed global hotkey using X11 grab (not i3 command signaling).
- Default hotkey: `Alt+Space`.
- Configurable in config file.
- If hotkey is unavailable/conflicts: app starts with tray warning and push-to-talk disabled.
- Push-to-talk behavior:
  - Key press starts recording.
  - Key release stops recording and triggers transcription.
  - Auto-repeat events must not cause duplicate transitions.
  - Prefer protocol-level repeat handling + defensive held-state guard.
- Max recording safeguard: 5 minutes.
  - On auto-stop, still transcribe and alert user.
- Triggering mode: release-to-transcribe final output on stop/release.

## Audio Capture
- Backend: `cpal`.
- Input device selection: default microphone only in v1.
- Architecture must keep audio input abstracted for future swap/extension.

## Clipboard and Paste
- Always copy transcript to clipboard after transcription attempt (on non-empty transcript).
- Clipboard selections to set: both `CLIPBOARD` and `PRIMARY`.
- Paste strategy for v1: clipboard paste simulation with this order:
  1. `Ctrl+Shift+V`
  2. `Ctrl+V`
  3. `Shift+Insert`
- If paste fails: keep copied text and notify user that manual paste is needed.
- If transcript is empty/low-signal: preserve existing clipboard and notify “No speech detected”.
- Output text policy: raw Whisper output (no normalization/post-editing).
- Paste mechanism must be abstracted behind strategy interface for future simulated typing support.

## Tray UI and Notifications
- Tray menu style: compact root menu with `Recent >` submenu.
- History item action: copy-only (no immediate paste).
- Additional menu actions: clear history, quit.
- Icon style:
  - Monochrome symbolic by default.
  - Recording state: green circle.
  - Error state: red warning triangle.
- Notifications:
  - Enabled by default.
  - `Recording…` on start.
  - `Transcribing…` on stop.
  - Final status notification for success/failure/copy-only cases.
  - Configurable via config file (not env vars).

## History and Persistence
- Keep last **10** transcriptions.
- Persist across restarts.
- Plain-text persistence acceptable.
- Provide menu action to clear history.
- Storage paths follow XDG conventions:
  - Config: `~/.config/speech-to-text/config.toml`
  - State: `~/.local/state/speech-to-text/`
- On first launch:
  - Auto-create config and state directories.
  - Auto-write default `config.toml` if missing.

## Configuration and CLI
- Config location: `~/.config/speech-to-text/config.toml`.
- Config contains defaults and user-overrides (hotkey, notifications, history size, paste behavior, etc.).
- Config reload policy: restart required in v1.
- Logging:
  - Quiet by default.
  - Verbose mode via `-v` CLI flag for current run only.

## Process and Runtime Behavior
- Single-instance app required.
- Single-instance mechanism choice: lockfile + PID check in state directory.
- Distro target for docs/testing: current system (Arch).
- Runtime dependency stance: accept normal desktop components (X11/DBus/audio stack), avoid unusual extra requirements.
- Linking/build approach: default Rust behavior (dynamic linking as per toolchain defaults).

## Architecture Decisions
- Build modular boundaries with pragmatic abstraction, not over-engineering.
- Keep well-defined interfaces for core boundaries and test against interfaces.
- Explicit abstraction layers requested for:
  - audio input
  - model inference
  - paste mechanism
- DI guidance:
  - Use constructor/interface injection at important side-effect boundaries.
  - Be pragmatic; not hard-and-fast everywhere.

## Testing Strategy
- Emphasis on automated tests for CI/CD.
- Avoid monkeypatching-heavy tests and excessive mocks.
- Prefer interface-driven testing with clean boundaries and deterministic components.

## Git and Delivery Workflow
- Initialize git in this directory.
- Use small, incremental commits by subsystem.

## Agreed Initial Build Sequence
1. Initialize git + project scaffold.
2. Define core traits/config/state/history with tests.
3. Wire tray + hotkey + notification skeleton.
4. Add audio capture + whisper transcription + clipboard/paste pipeline.
5. Finalize icons/menu/history actions and manual validation notes.
