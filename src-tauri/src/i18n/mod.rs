//! User-visible text shown by the Rust side (tray, native menus, command errors).
//!
//! Only short text the user reads goes here; logs and internal error context stay in English in
//! the code.

#[cfg(target_os = "windows")]
pub mod admin;
#[cfg(target_os = "macos")]
pub mod app_menu;
pub mod clipboard_menu;
pub mod commands;
pub mod drag_ghost;
mod en_us;
mod it_it;
mod keys;
pub mod lan_send;
#[cfg(target_os = "macos")]
pub mod system_language;
pub mod tray;
pub mod update;
mod zh_cn;

use std::sync::OnceLock;

use tauri::{AppHandle, Manager};

use crate::settings::{Language, SettingsStore};

/// The app, so code without an `AppHandle` (backup and storage checks deep in a call chain) can
/// still answer in the user's language. Set once in setup.
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Remembers the app for [`text`]. Call once in setup.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// A command error text in the current language (the default language before [`init`]).
pub fn text(key: commands::Key) -> &'static str {
    let language = APP.get().map(current_language).unwrap_or_default();
    commands::label(language, key)
}

/// Name of the empty pinboard created on first launch so users see that pinboards exist.
pub fn default_pinboard_name(lang: Language) -> &'static str {
    match lang {
        Language::ItIT => "Appunti utili",
        Language::EnUS => "Useful snippets",
        Language::ZhCN => "常用片段",
    }
}

/// The system's preferred language tag (e.g. `it-IT`), for the first launch and a settings reset.
/// On macOS it is read from the global domain: Plico's own `AppleLanguages` (see
/// [`system_language`]) would otherwise echo Plico's previous choice back.
pub fn system_locale() -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Some(tag) = system_language::mac_language() {
        return Some(tag);
    }

    tauri_plugin_os::locale()
}

/// The language from the settings; the default language while settings are not loaded yet.
pub fn current_language(app: &AppHandle) -> Language {
    app.try_state::<SettingsStore>()
        .map(|s| s.snapshot().appearance.language)
        .unwrap_or_default()
}
