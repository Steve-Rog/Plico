//! `#[tauri::command]` entry points (thin layer): validate arguments and call into `clipboard` /
//! `db`, no business logic.

mod admin;
mod autostart;
mod backup;
mod clipboard;
mod context_menu;
mod drag;
mod groups;
mod lan;
mod link;
mod onboarding;
mod paste_stack;
mod pinboard_rules;
mod settings;
mod storage;
mod tray_panel;
mod update_notice;
mod window;

// Glob re-export: `#[tauri::command]` generates hidden helpers (`__cmd__*`) next to each function
// and `generate_handler!` needs them, so `*` brings them along instead of naming each re-export.
pub use admin::*;
pub use autostart::*;
pub use backup::*;
pub use clipboard::*;
pub use context_menu::*;
pub use drag::*;
pub use groups::*;
pub(crate) use lan::*;
pub use link::*;
pub use onboarding::*;
pub use paste_stack::*;
pub use pinboard_rules::*;
pub use settings::*;
pub use storage::*;
pub use tray_panel::*;
pub use update_notice::*;
pub use window::*;
