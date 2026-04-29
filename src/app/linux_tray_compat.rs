use std::process::Command;

pub fn maybe_start_snixembed_for_i3() {
    let looks_like_i3 = std::env::var("I3SOCK").is_ok()
        || std::env::var("DESKTOP_SESSION")
            .map(|v| v.to_lowercase().contains("i3"))
            .unwrap_or(false);
    if !looks_like_i3 {
        return;
    }

    if Command::new("snixembed").arg("--fork").spawn().is_err() {
        // Best-effort only; if unavailable, tray may not appear in XEmbed-only bars.
    }
}
