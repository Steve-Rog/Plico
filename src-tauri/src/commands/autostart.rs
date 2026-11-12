use tauri::AppHandle;

use crate::autostart;
use crate::core::Result;

#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> Result<()> {
    autostart::set_enabled(&app, enabled)
}
