//! With the shelf window `focusable=false`, Tauri gets no `tauri://blur` on Windows,
//! so focus events cannot "hide on blur". A `WH_MOUSE_LL` low-level hook
//! watches global mouse presses instead: a press outside the shelf hides it.
//! macOS uses the NSPanel's `window_did_resign_key`, so this module is Windows only.

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "windows")]
pub use windows::{disable_outside_click_hide, enable_outside_click_hide};
