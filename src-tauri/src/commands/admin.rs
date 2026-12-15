use anyhow::Context;
use serde_json::json;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::admin::{self, AdminLaunchStatus};
use crate::core::{AppError, Result};
use crate::i18n::commands::Key as CommandKey;
use crate::settings::{Settings, SettingsStore};

#[tauri::command]
pub async fn get_run_as_admin_status(app: AppHandle) -> Result<AdminLaunchStatus> {
    let configured = app.state::<SettingsStore>().snapshot().general.run_as_admin;

    // Runs schtasks: off the async runtime.
    let status = tauri::async_runtime::spawn_blocking(move || admin::status(configured))
        .await
        .context("administrator launch status task failed")?;
    Ok(status)
}

/// Deletes the stale "Run as administrator" tasks after one UAC prompt, owned by the calling
/// window so it comes up in front. Nothing happens when none is stale.
#[tauri::command]
pub async fn remove_stale_admin_tasks(app: AppHandle, window: WebviewWindow) -> Result<()> {
    let configured = app.state::<SettingsStore>().snapshot().general.run_as_admin;
    let owner = window_handle(&window);

    tauri::async_runtime::spawn_blocking(move || {
        admin::remove_stale_scheduled_tasks(configured, owner)
    })
    .await
    .unwrap_or_else(|err| {
        log::warn!("administrator task removal did not finish: {err}");
        Err(AppError::user(CommandKey::AdminTasksRemoveFailed))
    })
}

/// The window's raw `HWND`, for the prompt's owner.
#[cfg(target_os = "windows")]
pub(super) fn window_handle(window: &WebviewWindow) -> Option<isize> {
    window.hwnd().ok().map(|hwnd| hwnd.0 as isize)
}

#[cfg(not(target_os = "windows"))]
pub(super) fn window_handle(window: &WebviewWindow) -> Option<isize> {
    let _ = window;
    None
}

#[tauri::command]
pub async fn set_run_as_admin(app: AppHandle, enabled: bool) -> Result<Settings> {
    let next = app.state::<SettingsStore>().update(json!({
        "general": {
            "runAsAdmin": enabled,
        },
    }))?;

    admin::sync_scheduled_task(enabled);
    crate::settings::emit_updated(&app, &next);

    Ok(next)
}

#[tauri::command]
pub async fn restart_as_admin(app: AppHandle) -> Result<()> {
    admin::launch_elevated_current_process()?;
    app.exit(0);

    Ok(())
}
