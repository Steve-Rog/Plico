//! The copy sound. macOS plays the system sound "Bottle" through `NSSound`, so no Apple audio is
//! copied into the app. Windows plays a short soft tick compiled into the binary
//! (`scripts/assets/generate-copy-sound.py`); TODO: pick a Windows sound with the user on the PC.
//!
//! rodio's `OutputStream` is `!Send` and must live until playback ends, so each Windows play gets
//! a short-lived thread: open stream → decode → play → released when the sink is empty. Clipboard
//! events are far rarer than the audio cost (opening a stream takes ~ms), so no resident worker.

#[cfg(not(target_os = "macos"))]
use std::io::Cursor;

#[cfg(not(target_os = "macos"))]
use rodio::{Decoder, OutputStream, Sink};
use tauri::{AppHandle, Manager};

use crate::settings::SettingsStore;

#[cfg(not(target_os = "macos"))]
const COPY_SOUND_BYTES: &[u8] = include_bytes!("../../assets/sounds/plico-copy.mp3");

/// macOS system sound played on copy (`/System/Library/Sounds/Bottle.aiff`).
#[cfg(target_os = "macos")]
const COPY_SYSTEM_SOUND: &str = "Bottle";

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

/// macOS: `NSSound` plays asynchronously, so no thread is needed. Stopping first lets quick
/// successive copies each be heard instead of being dropped while the last one still plays.
#[cfg(target_os = "macos")]
fn spawn_play() {
    use objc2_app_kit::NSSound;
    use objc2_foundation::NSString;

    // Callers run on tokio workers, which have no autorelease pool of their own.
    objc2::rc::autoreleasepool(|_| {
        let Some(sound) = NSSound::soundNamed(&NSString::from_str(COPY_SYSTEM_SOUND)) else {
            log::warn!("system sound {COPY_SYSTEM_SOUND} not found");
            return;
        };

        sound.stop();
        if !sound.play() {
            log::warn!("play copy sound failed: {COPY_SYSTEM_SOUND}");
        }
    });
}

#[cfg(not(target_os = "macos"))]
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

#[cfg(not(target_os = "macos"))]
fn play_blocking() -> Result<(), String> {
    let (_stream, handle) = OutputStream::try_default().map_err(|e| e.to_string())?;
    let sink = Sink::try_new(&handle).map_err(|e| e.to_string())?;
    let source = Decoder::new(Cursor::new(COPY_SOUND_BYTES)).map_err(|e| e.to_string())?;
    sink.append(source);
    sink.sleep_until_end();
    Ok(())
}
