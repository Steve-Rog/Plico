//! With the shelf window focusable=false, its WebView gets no keyboard events on Windows,
//! so an OS low-level hook catches the navigation keys and emits them to the frontend.
//! The opposite of `keystroke/` (which injects keys to paste): this module catches keys coming in.
//! On macOS the NSPanel receives keyboard events itself, so this module is Windows only.

pub const NAV_EVENT: &str = "keyboard://nav";

mod dead_keys;
mod windows;
pub use windows::{
    disable_navigation_keys, enable_navigation_keys, set_search_typing, set_shelf_letters,
};
