//! Tray panel commands: the capture pause, the panel's size and the actions of its buttons.

use tauri::AppHandle;

use crate::clipboard::pause::{self, PauseLength, PauseStatus};
use crate::core::Result;
use crate::tray::{self, TrayAction};
use crate::window;

#[tauri::command]
pub async fn get_capture_pause(app: AppHandle) -> PauseStatus {
    pause::status(&app)
}

/// Pauses capture for `length`, or resumes it with `None`.
#[tauri::command]
pub async fn set_capture_pause(app: AppHandle, length: Option<PauseLength>) -> Result<()> {
    match length {
        Some(length) => pause::pause(&app, length),
        None => pause::resume(&app),
    }
    Ok(())
}

/// The height of the panel's content, logical px; the first one shows a panel just built.
#[tauri::command]
pub async fn set_tray_panel_height(app: AppHandle, height: f64) -> Result<()> {
    window::tray_panel::set_content_height(&app, height)
}

/// Runs what the tray menu's entry of the same name runs.
#[tauri::command]
pub async fn run_tray_action(app: AppHandle, action: TrayAction) -> Result<()> {
    tray::run_panel_action(&app, action)
}
