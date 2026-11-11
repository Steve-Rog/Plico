//! Item context menu (Rust side): native muda on macOS ([`clipboard_item::native`]),
//! a custom webview window on Windows ([`context_window`], because muda's `TrackPopupMenu`
//! takes the foreground focus).

pub mod clipboard_item;

#[cfg(target_os = "windows")]
pub mod context_window;
