use tauri::{AppHandle, Manager};

use crate::core::Result;
use crate::settings::{Settings, SettingsStore};
use crate::{admin, autostart, shortcut, tray, window};

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<Settings> {
    Ok(app.state::<SettingsStore>().snapshot())
}

/// Unregisters the global shortcuts for now, so old bindings do not fire while a new one is
/// recorded.
#[tauri::command]
pub async fn suspend_global_shortcuts(app: AppHandle) -> Result<()> {
    shortcut::suspend(&app)
}

/// Registers the global shortcuts again from the current settings; when recording ends, is
/// cancelled or loses focus.
#[tauri::command]
pub async fn resume_global_shortcuts(app: AppHandle) -> Result<()> {
    shortcut::resume(&app)
}

/// Deep-merges a JSON patch into the settings and returns the full merged snapshot.
/// A change under `shortcuts` registers the global shortcuts again;
/// a change of `general.trayIcon`, `general.checkUpdates` or `appearance.language` rebuilds /
/// shows / hides the tray.
#[tauri::command]
pub async fn update_settings(app: AppHandle, patch: serde_json::Value) -> Result<Settings> {
    let patch_obj = patch.as_object();
    let touches_shortcuts = patch_obj
        .map(|m| m.contains_key("shortcuts"))
        .unwrap_or(false);
    let touches_tray = patch_obj
        .map(|m| {
            m.get("general")
                .and_then(|v| v.as_object())
                // `checkUpdates` shows or hides "Check for updates" in the menu.
                .is_some_and(|g| g.contains_key("trayIcon") || g.contains_key("checkUpdates"))
                || m.get("appearance")
                    .and_then(|v| v.as_object())
                    .is_some_and(|a| a.contains_key("language"))
        })
        .unwrap_or(false);
    let touches_run_as_admin = patch_obj
        .map(|m| {
            m.get("general")
                .and_then(|v| v.as_object())
                .is_some_and(|g| g.contains_key("runAsAdmin"))
        })
        .unwrap_or(false);

    let next = app.state::<SettingsStore>().update(patch)?;

    if touches_shortcuts {
        if let Err(err) = shortcut::apply(&app, &next.shortcuts) {
            log::warn!("re-apply shortcuts after settings update failed: {err}");
        }
    }

    if touches_tray {
        if let Err(err) = tray::apply(&app, &next) {
            log::warn!("re-apply tray after settings update failed: {err}");
        }
    }

    #[cfg(target_os = "macos")]
    if touches_tray {
        if let Err(err) = crate::menu::app_menu::apply(&app, next.appearance.language) {
            log::warn!("re-apply app menu after settings update failed: {err}");
        }
    }

    if touches_run_as_admin {
        admin::sync_scheduled_task(next.general.run_as_admin);
    }

    // The OCR switch (or the language it recognizes in) may have changed.
    crate::clipboard::ocr::wake(&app);
    crate::update_notice::wake(&app);
    crate::settings::emit_updated(&app, &next);

    Ok(next)
}

/// Whether macOS's own text (menus, open panels) is still in another language than Plico's, so
/// a restart would align it. Always false on Windows.
#[tauri::command]
pub async fn system_language_needs_restart(app: AppHandle) -> Result<bool> {
    #[cfg(target_os = "macos")]
    {
        let lang = app.state::<SettingsStore>().snapshot().appearance.language;
        Ok(crate::i18n::system_language::needs_restart(lang))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Ok(false)
    }
}

/// Restarts Plico from Preferences (e.g. to apply a language change to macOS's own text); the
/// new instance opens Preferences again.
#[tauri::command]
pub async fn restart_app(app: AppHandle) -> Result<()> {
    window::mark_preferences_for_reopen(&app);
    app.request_restart();
    Ok(())
}

/// Resets every setting to its default; history and resource files are kept.
#[tauri::command]
pub async fn reset_settings(app: AppHandle) -> Result<Settings> {
    let next = app.state::<SettingsStore>().reset()?;

    apply_reset_side_effects(&app, &next);
    // The OCR switch (or the language it recognizes in) may have changed.
    crate::clipboard::ocr::wake(&app);
    crate::update_notice::wake(&app);
    crate::settings::emit_updated(&app, &next);

    Ok(next)
}

/// After a reset, applies the defaults' system side effects; failures are only logged, the saved
/// settings are not rolled back.
fn apply_reset_side_effects(app: &AppHandle, settings: &Settings) {
    if let Err(err) = autostart::set_enabled(app, settings.general.auto_start) {
        log::warn!("reset autostart failed: {err}");
    }

    if let Err(err) = shortcut::apply(app, &settings.shortcuts) {
        log::warn!("reset shortcuts failed: {err}");
    }

    if let Err(err) = tray::apply(app, settings) {
        log::warn!("reset tray failed: {err}");
    }

    #[cfg(target_os = "macos")]
    if let Err(err) = crate::menu::app_menu::apply(app, settings.appearance.language) {
        log::warn!("reset app menu failed: {err}");
    }

    if let Err(err) = window::show_taskbar_icon(app, settings.general.dock_icon) {
        log::warn!("reset taskbar icon failed: {err}");
    }

    admin::sync_scheduled_task(settings.general.run_as_admin);
}
