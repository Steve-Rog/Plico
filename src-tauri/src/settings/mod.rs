//! App settings: the single source of truth is `SettingsStore`; the frontend uses the
//! `get_settings` / `update_settings` commands.
//!
//! Startup order: `init` creates the store and manages it in Tauri State first; other subsystems
//! (global shortcuts, ...) read their initial values from it.

mod model;
mod store;

pub use model::*;
pub use store::SettingsStore;

use tauri::{AppHandle, Manager};

use crate::core::Result;

pub fn init(app: &AppHandle) -> Result<Settings> {
    let store = SettingsStore::new(app)?;
    let initial = store.snapshot();
    app.manage(store);
    Ok(initial)
}
