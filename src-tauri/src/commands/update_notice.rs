use tauri::AppHandle;

use crate::core::{AppError, Result};
use crate::update_notice::{self, AvailableUpdate, UpdateProgress};

/// The newer release found by the daily check, if any.
#[tauri::command]
pub async fn get_available_update(app: AppHandle) -> Result<Option<AvailableUpdate>> {
    Ok(update_notice::available(&app))
}

/// Checks for a newer release now ("Check for updates" in Preferences): the update, or `None`
/// when Plico is up to date. Fails only when the feed could not be reached.
#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Result<Option<AvailableUpdate>> {
    update_notice::check_now(&app).await.map_err(|key| {
        let lang = crate::i18n::current_language(&app);
        AppError::Clipboard(crate::i18n::update::label(lang, key).to_owned())
    })
}

/// Opens the release page of the update found by the check. Takes no URL: only the one Rust
/// validated against this repository's releases is ever opened.
#[tauri::command]
pub async fn open_available_update(app: AppHandle) -> Result<()> {
    update_notice::open_release_page(&app).map_err(|err| {
        log::warn!("open the update's release page failed: {err:#}");
        AppError::from(err)
    })
}

/// Downloads, verifies and installs the update found by the check, then restarts Plico. Returns
/// only when it failed (or another install is already running). Progress: `update://progress`.
#[tauri::command]
pub async fn install_available_update(app: AppHandle) -> Result<()> {
    update_notice::install(&app).await.map_err(|failure| {
        log::warn!("update install failed: {}", failure.cause);
        let lang = crate::i18n::current_language(&app);
        AppError::Clipboard(crate::i18n::update::label(lang, failure.text).to_owned())
    })
}

/// The progress of a running install (`None` when none runs), for a window that opens mid-install.
#[tauri::command]
pub async fn get_update_progress(app: AppHandle) -> Result<Option<UpdateProgress>> {
    Ok(update_notice::progress(&app))
}
