//! The copy sound (a short soft tick, made by `scripts/assets/generate-copy-sound.py`). The audio
//! is compiled into the binary with `include_bytes!`: a ~1 KB mp3 is simpler than a resource path
//! plus file IO at runtime.
//!
//! rodio's `OutputStream` is `!Send` and must live until playback ends, so each play gets
//! a short-lived thread: open stream → decode → play → released when the sink is empty. Clipboard
//! events are far rarer than the audio cost (opening a stream takes ~ms), so no resident worker.

use std::io::Cursor;

use rodio::{Decoder, OutputStream, Sink};
use tauri::{AppHandle, Manager};

use crate::settings::SettingsStore;

const COPY_SOUND_BYTES: &[u8] = include_bytes!("../../assets/sounds/plico-copy.mp3");

/// Plays the sound once, asynchronously, when `feedback.copy_sound` is on.
/// A failure is only a warning: the sound must never block storing the copy.
pub fn maybe_play_copy(app: &AppHandle) {
    let enabled = app
        .try_state::<SettingsStore>()
        .map(|s| s.snapshot().clipboard.feedback.copy_sound)
        .unwrap_or(false);
    if !enabled {
        return;
    }
    spawn_play();
}

/// Plays the copy sound once, asynchronously, for the preview button in Preferences.
pub fn play_copy_sound() {
    spawn_play();
}

fn spawn_play() {
    std::thread::Builder::new()
        .name("copy-sound".into())
        .spawn(|| {
            if let Err(err) = play_blocking() {
                log::warn!("play copy sound failed: {err}");
            }
        })
        .ok();
}

fn play_blocking() -> Result<(), String> {
    let (_stream, handle) = OutputStream::try_default().map_err(|e| e.to_string())?;
    let sink = Sink::try_new(&handle).map_err(|e| e.to_string())?;
    let source = Decoder::new(Cursor::new(COPY_SOUND_BYTES)).map_err(|e| e.to_string())?;
    sink.append(source);
    sink.sleep_until_end();
    Ok(())
}
