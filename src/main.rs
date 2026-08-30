mod app;

use app::config::{AppConfig, TranscriptionBackend};
use app::history::HistoryStore;
use app::interfaces::{HotkeyEvent, HotkeySource, Transcriber};
use app::linux_audio::CpalInput;
use app::linux_hotkey::X11HotkeySource;
use app::linux_notify::notify;
use app::linux_paste::LinuxPasteEngine;
use app::linux_transcriber::WhisperTranscriber;
use app::orchestrator::ReleaseOutcome;
use app::packaged_model::{self, PayloadKind};
use app::parakeet_transcriber::ParakeetTranscriber;
use app::paths::bootstrap;
use app::runtime::Runtime;
use app::single_instance::acquire;
use app::tray::{TrayAction, spawn_tray};
use clap::Parser;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Parser)]
#[command(name = "speech-to-text")]
#[command(about = "Local tray speech-to-text daemon")]
struct Cli {
    #[arg(short = 'v', long = "verbose")]
    verbose: bool,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let paths = bootstrap()?;
    let _guard = acquire(&paths.lock_file)?;

    let config = AppConfig::load_or_create(&paths.config_file)?;
    let history = HistoryStore::load_or_create(&paths.history_file, config.history_limit)?;

    let (tray, tray_handle) = spawn_tray(&history, &config.hotkey)?;

    if cli.verbose {
        if let Ok(devices) = CpalInput::list_input_devices() {
            eprintln!("input devices:");
            for d in devices {
                eprintln!("  - {d}");
            }
        }
    }

    let audio = CpalInput::new(config.input_device_name.clone());
    let transcriber = build_transcriber(&config, &paths.state_dir);

    let mut runtime = if let Ok(transcriber) = transcriber {
        let paste = LinuxPasteEngine::new(config.paste_order.clone())?;
        Runtime::new(audio, transcriber, paste, history, config)
    } else {
        if let Ok(mut status) = tray.status.lock() {
            *status = "error".into();
        }
        notify("Speech-to-Text", "Model load failed; tray-only mode")?;
        loop {
            thread::sleep(Duration::from_millis(1000));
        }
    };

    let mut hotkey = match X11HotkeySource::new_alt_space() {
        Ok(h) => h,
        Err(_) => {
            if let Ok(mut status) = tray.status.lock() {
                *status = "error".into();
            }
            notify(
                "Speech-to-Text",
                "Hotkey unavailable; push-to-talk disabled",
            )?;
            loop {
                thread::sleep(Duration::from_millis(1000));
            }
        }
    };

    if cli.verbose {
        eprintln!("speech-to-text running");
    }

    let mut recording_since: Option<Instant> = None;
    let mut is_recording = false;
    let max_record = Duration::from_secs(runtime.config().max_recording_seconds);
    let mut next_tray_rebind = Instant::now() + Duration::from_secs(5);

    loop {
        match tray_handle.poll(&tray) {
            TrayAction::Quit => break Ok(()),
            TrayAction::ToggleRecord => {
                if !is_recording {
                    if runtime.on_press()? {
                        is_recording = true;
                        recording_since = Some(Instant::now());
                        if let Ok(mut status) = tray.status.lock() {
                            *status = "recording".into();
                        }
                        tray_handle.set_recording(true);
                        let _ = notify("Speech-to-Text", "Recording...");
                    }
                } else {
                    recording_since = None;
                    is_recording = false;
                    if let Ok(mut status) = tray.status.lock() {
                        *status = "transcribing".into();
                    }
                    tray_handle.set_recording(false);
                    let _ = notify("Speech-to-Text", "Transcribing...");
                    match runtime.on_release()? {
                        ReleaseOutcome::Ignored => {}
                        ReleaseOutcome::NoSpeechDetected => {
                            let _ = notify("Speech-to-Text", "No speech detected");
                        }
                        ReleaseOutcome::Pasted => {
                            let _ = notify("Speech-to-Text", "Pasted");
                        }
                        ReleaseOutcome::CopiedOnly => {
                            let _ = notify("Speech-to-Text", "Copied (paste failed)");
                        }
                    }

                    if let Ok(mut h) = tray.history.lock() {
                        *h = runtime
                            .history()
                            .entries()
                            .iter()
                            .map(|e| e.text.clone())
                            .collect();
                    }
                    runtime.history().save(&paths.history_file)?;
                    if let Ok(mut status) = tray.status.lock() {
                        *status = "ready".into();
                    }
                }
            }
            TrayAction::None => {}
        }

        if let Some(event) = hotkey.poll_event() {
            match event {
                HotkeyEvent::Pressed => {
                    if runtime.on_press()? {
                        is_recording = true;
                        recording_since = Some(Instant::now());
                        if let Ok(mut status) = tray.status.lock() {
                            *status = "recording".into();
                        }
                        tray_handle.set_recording(true);
                        let _ = notify("Speech-to-Text", "Recording...");
                    }
                }
                HotkeyEvent::Released => {
                    recording_since = None;
                    is_recording = false;
                    if let Ok(mut status) = tray.status.lock() {
                        *status = "transcribing".into();
                    }
                    tray_handle.set_recording(false);
                    let _ = notify("Speech-to-Text", "Transcribing...");
                    match runtime.on_release()? {
                        ReleaseOutcome::Ignored => {}
                        ReleaseOutcome::NoSpeechDetected => {
                            let _ = notify("Speech-to-Text", "No speech detected");
                        }
                        ReleaseOutcome::Pasted => {
                            let _ = notify("Speech-to-Text", "Pasted");
                        }
                        ReleaseOutcome::CopiedOnly => {
                            let _ = notify("Speech-to-Text", "Copied (paste failed)");
                        }
                    }

                    if let Ok(mut h) = tray.history.lock() {
                        *h = runtime
                            .history()
                            .entries()
                            .iter()
                            .map(|e| e.text.clone())
                            .collect();
                    }
                    runtime.history().save(&paths.history_file)?;
                    if let Ok(mut status) = tray.status.lock() {
                        *status = "ready".into();
                    }
                }
            }
        }

        if let Some(started) = recording_since {
            if started.elapsed() >= max_record {
                recording_since = None;
                is_recording = false;
                if let Ok(mut status) = tray.status.lock() {
                    *status = "transcribing".into();
                }
                tray_handle.set_recording(false);
                let _ = notify("Speech-to-Text", "Recording limit reached; transcribing...");
                match runtime.on_release()? {
                    ReleaseOutcome::Ignored => {}
                    ReleaseOutcome::NoSpeechDetected => {
                        let _ = notify("Speech-to-Text", "No speech detected");
                    }
                    ReleaseOutcome::Pasted => {
                        let _ = notify("Speech-to-Text", "Pasted");
                    }
                    ReleaseOutcome::CopiedOnly => {
                        let _ = notify("Speech-to-Text", "Copied (paste failed)");
                    }
                }
                if let Ok(mut h) = tray.history.lock() {
                    *h = runtime
                        .history()
                        .entries()
                        .iter()
                        .map(|e| e.text.clone())
                        .collect();
                }
                runtime.history().save(&paths.history_file)?;
                if let Ok(mut status) = tray.status.lock() {
                    *status = "ready".into();
                }
            }
        }

        if Instant::now() >= next_tray_rebind {
            tray_handle.reregister();
            next_tray_rebind = Instant::now() + Duration::from_secs(30);
        }

        thread::sleep(Duration::from_millis(10));
    }
}

fn build_transcriber(config: &AppConfig, state_dir: &Path) -> anyhow::Result<Box<dyn Transcriber>> {
    if let Ok(payload) = packaged_model::load_from_current_executable() {
        if payload.kind() == PayloadKind::DirectoryArchive {
            let model_dir = payload.extract_directory(state_dir)?;
            return Ok(Box::new(ParakeetTranscriber::new(&model_dir)?));
        }
    }

    match config.backend {
        TranscriptionBackend::Whisper => Ok(Box::new(
            WhisperTranscriber::new_from_packaged_or_file("models/ggml-small.en.bin")?,
        )),
        TranscriptionBackend::Parakeet => {
            let model_dir = resolve_parakeet_model_dir(config)?;
            Ok(Box::new(ParakeetTranscriber::new(&model_dir)?))
        }
    }
}

fn resolve_parakeet_model_dir(config: &AppConfig) -> anyhow::Result<PathBuf> {
    if let Some(path) = &config.parakeet_model_dir {
        return Ok(PathBuf::from(path));
    }

    Ok(PathBuf::from("models/parakeet"))
}
