//! Item context menu (Rust side): native muda on macOS ([`clipboard_item::native`]),
//! a custom webview window on Windows ([`context_window`], because muda's `TrackPopupMenu`
//! takes the foreground focus).

#[cfg(target_os = "macos")]
pub mod app_menu;
pub mod clipboard_item;

#[cfg(target_os = "macos")]
mod macos_placement;

#[cfg(target_os = "windows")]
pub mod context_window;
