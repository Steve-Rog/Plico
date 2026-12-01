use tauri::AppHandle;

use crate::core::{AppError, Result};
use crate::update_notice::{self, AvailableUpdate};

/// The newer release found by the daily check, if any.
#[tauri::command]
pub async fn get_available_update(app: AppHandle) -> Result<Option<AvailableUpdate>> {
    Ok(update_notice::available(&app))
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
