//! App settings: the single source of truth is `SettingsStore`; the frontend uses the
//! `get_settings` / `update_settings` commands.
//!
//! Startup order: `init` creates the store and manages it in Tauri State first; other subsystems
//! (global shortcuts, ...) read their initial values from it.

mod model;
mod store;

pub use model::*;
pub use store::SettingsStore;

use tauri::{AppHandle, Emitter, Manager};

use crate::core::Result;

/// Matches `TAURI_EVENT.SETTINGS_UPDATED` in the frontend's `src/constants/events.ts`.
pub const SETTINGS_UPDATED_EVENT: &str = "settings://updated";

pub fn init(app: &AppHandle) -> Result<Settings> {
    let store = SettingsStore::new(app)?;
    let initial = store.snapshot();
    app.manage(store);

    #[cfg(target_os = "windows")]
    crate::keyboard::set_shelf_letters(initial.shortcuts.shelf.letter_mask());

    Ok(initial)
}

/// Applies a whole new set of settings to the system (after a reset or a backup import):
/// launch at login, global shortcuts, tray, app menu, Dock / taskbar icon, the admin task, and
/// wakes the workers that read them. Failures are only logged; the saved settings stay.
pub fn apply_all(app: &AppHandle, settings: &Settings) {
    if let Err(err) = crate::autostart::set_enabled(app, settings.general.auto_start) {
        log::warn!("apply autostart failed: {err}");
    }

    if let Err(err) = crate::shortcut::apply(app, &settings.shortcuts) {
        log::warn!("apply shortcuts failed: {err}");
    }

    if let Err(err) = crate::tray::apply(app, settings) {
        log::warn!("apply tray failed: {err}");
    }

    #[cfg(target_os = "macos")]
    if let Err(err) = crate::menu::app_menu::apply(app, settings.appearance.language) {
        log::warn!("apply app menu failed: {err}");
    }

    if let Err(err) = crate::window::show_taskbar_icon(app, settings.general.dock_icon) {
        log::warn!("apply taskbar icon failed: {err}");
    }

    crate::admin::sync_scheduled_task(settings.general.run_as_admin);
    // The OCR switch (or the language it recognizes in) may have changed.
    crate::clipboard::ocr::wake(app);
    crate::update_notice::wake(app);
}

/// Broadcasts the latest settings snapshot to every frontend window.
pub fn emit_updated(app: &AppHandle, settings: &Settings) {
    #[cfg(target_os = "windows")]
    crate::keyboard::set_shelf_letters(settings.shortcuts.shelf.letter_mask());

    if let Err(err) = app.emit(SETTINGS_UPDATED_EVENT, settings) {
        log::warn!("emit settings updated event failed: {err}");
    }
}
