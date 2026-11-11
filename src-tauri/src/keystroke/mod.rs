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

#[cfg(target_os = "macos")]
pub use macos::simulate_paste;
#[cfg(target_os = "windows")]
pub use windows::simulate_paste;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn simulate_paste() -> crate::core::error::Result<()> {
    Err(anyhow::anyhow!("simulate_paste not implemented on this platform").into())
}
