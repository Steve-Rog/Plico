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
    Ok(initial)
}

/// Broadcasts the latest settings snapshot to every frontend window.
pub fn emit_updated(app: &AppHandle, settings: &Settings) {
    if let Err(err) = app.emit(SETTINGS_UPDATED_EVENT, settings) {
        log::warn!("emit settings updated event failed: {err}");
    }
}
