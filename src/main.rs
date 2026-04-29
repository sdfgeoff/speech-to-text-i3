mod app;

use app::config::AppConfig;
use app::history::HistoryStore;
use app::interfaces::{HotkeyEvent, HotkeySource};
use app::linux_audio::CpalInput;
use app::linux_hotkey::X11HotkeySource;
use app::linux_notify::notify;
use app::linux_paste::LinuxPasteEngine;
use app::linux_transcriber::WhisperTranscriber;
use app::orchestrator::ReleaseOutcome;
use app::paths::bootstrap;
use app::runtime::Runtime;
use app::single_instance::acquire;
use app::tray::{spawn_tray, TrayAction};
use clap::Parser;
use std::thread;
use std::time::{Duration, Instant};

const STREAM_STEP_MS: u64 = 900;
const STREAM_WINDOW_MS: u64 = 0;
const STABLE_HOLDBACK_WORDS: usize = 6;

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
    let transcriber = WhisperTranscriber::new_from_packaged_or_file("models/ggml-medium.en-q5_0.bin");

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
            notify("Speech-to-Text", "Hotkey unavailable; push-to-talk disabled")?;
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
    let mut next_stream_tick: Option<Instant> = None;
    let mut prev_partial_words: Vec<String> = Vec::new();
    let mut emitted_stable_words: Vec<String> = Vec::new();
    let max_record = Duration::from_secs(runtime.config().max_recording_seconds);
    let stream_step = Duration::from_millis(STREAM_STEP_MS.max(200));

    loop {
        match tray_handle.poll(&tray) {
            TrayAction::Quit => break Ok(()),
            TrayAction::ToggleRecord => {
                if !is_recording {
                    if runtime.on_press()? {
                        is_recording = true;
                        recording_since = Some(Instant::now());
                        next_stream_tick = Some(Instant::now() + stream_step);
                        prev_partial_words.clear();
                        emitted_stable_words.clear();
                        if let Ok(mut status) = tray.status.lock() {
                            *status = "recording".into();
                        }
                        tray_handle.set_recording(true);
                        let _ = notify("Speech-to-Text", "Recording...");
                    }
                } else {
                    recording_since = None;
                    next_stream_tick = None;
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
                        ReleaseOutcome::Finalized { transcript } => {
                            let final_words = words(&transcript);
                            let remaining = remaining_words(&emitted_stable_words, &final_words);
                            let remaining_text = if remaining.is_empty() {
                                String::new()
                            } else {
                                format!("{} ", remaining.join(" "))
                            };
                            runtime.copy_full_transcript(&transcript)?;
                            let pasted = runtime.paste_chunk(&remaining_text)?;
                            if pasted {
                                let _ = notify("Speech-to-Text", "Pasted");
                            } else {
                                let _ = notify("Speech-to-Text", "Copied (paste failed)");
                            }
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
                        next_stream_tick = Some(Instant::now() + stream_step);
                        prev_partial_words.clear();
                        emitted_stable_words.clear();
                        if let Ok(mut status) = tray.status.lock() {
                            *status = "recording".into();
                        }
                        tray_handle.set_recording(true);
                        let _ = notify("Speech-to-Text", "Recording...");
                    }
                }
                HotkeyEvent::Released => {
                    recording_since = None;
                    next_stream_tick = None;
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
                        ReleaseOutcome::Finalized { transcript } => {
                            let final_words = words(&transcript);
                            let remaining = remaining_words(&emitted_stable_words, &final_words);
                            let remaining_text = if remaining.is_empty() {
                                String::new()
                            } else {
                                format!("{} ", remaining.join(" "))
                            };
                            runtime.copy_full_transcript(&transcript)?;
                            let pasted = runtime.paste_chunk(&remaining_text)?;
                            if pasted {
                                let _ = notify("Speech-to-Text", "Pasted");
                            } else {
                                let _ = notify("Speech-to-Text", "Copied (paste failed)");
                            }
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
                next_stream_tick = None;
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
                    ReleaseOutcome::Finalized { transcript } => {
                        let final_words = words(&transcript);
                        let remaining = remaining_words(&emitted_stable_words, &final_words);
                        let remaining_text = if remaining.is_empty() {
                            String::new()
                        } else {
                            format!("{} ", remaining.join(" "))
                        };
                        runtime.copy_full_transcript(&transcript)?;
                        let pasted = runtime.paste_chunk(&remaining_text)?;
                        if pasted {
                            let _ = notify("Speech-to-Text", "Pasted");
                        } else {
                            let _ = notify("Speech-to-Text", "Copied (paste failed)");
                        }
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

        if is_recording {
            if let Some(tick_at) = next_stream_tick {
                if Instant::now() >= tick_at {
                    if let Ok(Some(partial)) = runtime.stream_partial(STREAM_WINDOW_MS) {
                        let curr = words(&partial);
                        if !prev_partial_words.is_empty() {
                            let stable_prev_len =
                                prev_partial_words.len().saturating_sub(STABLE_HOLDBACK_WORDS);
                            let stable_prev = &prev_partial_words[..stable_prev_len];
                            let new_words = remaining_words(&emitted_stable_words, stable_prev);
                            if cli.verbose {
                                eprintln!(
                                    "[stream-debug] prev_words={} curr_words={} emitted_words={} stable_prev_words={} new_words={}",
                                    prev_partial_words.len(),
                                    curr.len(),
                                    emitted_stable_words.len(),
                                    stable_prev.len(),
                                    new_words.len()
                                );
                                eprintln!("[stream-debug] prev='{}'", prev_partial_words.join(" "));
                                eprintln!("[stream-debug] curr='{}'", curr.join(" "));
                                eprintln!(
                                    "[stream-debug] stable_prev='{}'",
                                    stable_prev.join(" ")
                                );
                                eprintln!(
                                    "[stream-debug] emitted='{}'",
                                    emitted_stable_words.join(" ")
                                );
                                eprintln!("[stream-debug] new='{}'", new_words.join(" "));
                            }
                            if !new_words.is_empty() {
                                let chunk = format!("{} ", new_words.join(" "));
                                let _ = runtime.paste_chunk(&chunk);
                                emitted_stable_words.extend(new_words);
                                if cli.verbose {
                                    eprintln!("[stream-debug] pasted_chunk='{}'", chunk);
                                }
                            }
                        }
                        prev_partial_words = curr;
                        if cli.verbose {
                            eprintln!("[stream] {partial}");
                        }
                    }
                    next_stream_tick = Some(Instant::now() + stream_step);
                }
            }
        }

        thread::sleep(Duration::from_millis(10));
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(|s| s.to_string()).collect()
}

fn remaining_words<'a>(already_emitted: &'a [String], latest: &'a [String]) -> Vec<String> {
    let lcp = already_emitted
        .iter()
        .zip(latest.iter())
        .take_while(|(a, b)| a == b)
        .count();
    latest.iter().skip(lcp).cloned().collect()
}
