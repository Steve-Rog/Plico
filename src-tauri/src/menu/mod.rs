//! Item context menu (Rust side): native muda on macOS ([`clipboard_item::native`]),
//! a custom webview window on Windows ([`context_window`], because muda's `TrackPopupMenu`
//! takes the foreground focus).

#[cfg(target_os = "macos")]
pub mod app_menu;
pub mod clipboard_item;
mod send_to;

#[cfg(target_os = "macos")]
mod macos_placement;

#[cfg(target_os = "windows")]
pub mod context_window;

/// Off Windows the item menu is native (muda), so the webview menu commands have nothing to do:
/// no payload is pending and there is no window to show or hide.
#[cfg(not(target_os = "windows"))]
pub mod context_window {
    use tauri::AppHandle;

    use crate::commands::{ContextMenuShowPayload, ShowContextSubmenuInput};
    use crate::core::Result;

    pub fn context_menu_payload() -> Option<ContextMenuShowPayload> {
        None
    }

    pub fn context_submenu_payload() -> Option<ShowContextSubmenuInput> {
        None
    }

    pub fn show_submenu(_app: &AppHandle, _input: ShowContextSubmenuInput) -> Result<()> {
        Ok(())
    }

    pub fn hide_submenu(_app: &AppHandle) {}

    pub fn hide(_app: &AppHandle) {}
}

/// The user's keys of the editable ⌘ / Ctrl actions, for the menu accelerators.
pub(crate) fn shelf_shortcuts(app: &tauri::AppHandle) -> crate::settings::ShelfShortcuts {
    use tauri::Manager;

    app.try_state::<crate::settings::SettingsStore>()
        .map(|store| store.snapshot().shortcuts.shelf)
        .unwrap_or_default()
}
