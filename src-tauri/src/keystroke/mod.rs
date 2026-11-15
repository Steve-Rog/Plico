//! Simulated system paste.
//!
//! Writing to the clipboard is done by `clipboard::write`; this module only simulates the keys,
//! together with the watcher's `WritebackGuard`, which suppresses the loop from our own writeback.
//!
//! - macOS: ⌘V (CGEvent)
//! - Windows: Ctrl+V (SendInput); see `windows.rs` for why not Shift+Insert.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use macos::modifiers_held;
#[cfg(target_os = "macos")]
pub use macos::simulate_paste;
#[cfg(target_os = "windows")]
pub use windows::mask_alt_menu;
#[cfg(target_os = "windows")]
use windows::modifiers_held;
#[cfg(target_os = "windows")]
pub use windows::simulate_paste;

const MODIFIER_POLL: Duration = Duration::from_millis(10);

/// Waits until the user lets go of ⌘ ⌥ ⇧ ⌃ / Ctrl Alt Shift Win, at most `timeout`, so a paste
/// started from a global shortcut reaches the target app as a plain ⌘V / Ctrl+V and not, say,
/// ⌥⇧⌘V (paste and match style) or Ctrl+Alt+V (AltGr+V). Returns whether they were released.
///
/// On Windows an Alt shortcut also leaves the target app with an Alt press whose other key the
/// hotkey ate; its release would open the app's menu bar and send the paste there, so a neutral
/// key is injected first ([`windows::mask_alt_menu`]).
pub async fn wait_modifiers_released(timeout: Duration) -> bool {
    mask_alt_menu();

    let started = Instant::now();
    while modifiers_held() {
        if started.elapsed() >= timeout {
            return false;
        }

        tokio::time::sleep(MODIFIER_POLL).await;
    }

    true
}

/// macOS has no menu bar opened by a lone modifier: nothing to mask.
#[cfg(not(target_os = "windows"))]
pub fn mask_alt_menu() {}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn modifiers_held() -> bool {
    false
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn simulate_paste() -> crate::core::error::Result<()> {
    Err(anyhow::anyhow!("simulate_paste not implemented on this platform").into())
}
