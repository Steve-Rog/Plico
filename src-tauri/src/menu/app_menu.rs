//! The macOS menu bar, in the app's language.
//!
//! Tauri's default menu has English titles (File, Edit, View, Window, Help). Plico shows the menu
//! bar only while one of its windows is in front (Preferences, onboarding), so it keeps what those
//! need: the app menu (About, Settings, Services, Hide, Quit), Edit (⌘C / ⌘V / ⌘Z in text fields go
//! through it) and Window.

use tauri::menu::{
    AboutMetadata, Menu, MenuBuilder, MenuItem, PredefinedMenuItem, SubmenuBuilder,
    WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Wry};

use crate::core::Result;
use crate::i18n::app_menu::{label, Key};
use crate::settings::Language;
use crate::window::{self, PREFERENCE_WINDOW_LABEL};

/// Menu id of "Settings…" in the app menu.
const SETTINGS_ID: &str = "app-menu::settings";

fn build(app: &AppHandle, lang: Language) -> tauri::Result<Menu<Wry>> {
    let text = |key: Key| Some(label(lang, key));

    let about = AboutMetadata {
        name: Some(app.package_info().name.clone()),
        version: Some(app.package_info().version.to_string()),
        ..Default::default()
    };
    let app_menu = SubmenuBuilder::new(app, "Plico")
        .item(&PredefinedMenuItem::about(
            app,
            text(Key::About),
            Some(about),
        )?)
        .separator()
        .item(&MenuItem::with_id(
            app,
            SETTINGS_ID,
            label(lang, Key::Settings),
            true,
            Some("CmdOrCtrl+,"),
        )?)
        .separator()
        .item(&PredefinedMenuItem::services(app, text(Key::Services))?)
        .separator()
        .item(&PredefinedMenuItem::hide(app, text(Key::Hide))?)
        .item(&PredefinedMenuItem::hide_others(
            app,
            text(Key::HideOthers),
        )?)
        .item(&PredefinedMenuItem::show_all(app, text(Key::ShowAll))?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, text(Key::Quit))?)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, label(lang, Key::Edit))
        .item(&PredefinedMenuItem::undo(app, text(Key::Undo))?)
        .item(&PredefinedMenuItem::redo(app, text(Key::Redo))?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, text(Key::Cut))?)
        .item(&PredefinedMenuItem::copy(app, text(Key::Copy))?)
        .item(&PredefinedMenuItem::paste(app, text(Key::Paste))?)
        .item(&PredefinedMenuItem::select_all(app, text(Key::SelectAll))?)
        .build()?;

    // The id makes Tauri set it as AppKit's Windows menu once the menu bar is installed; AppKit
    // then adds its own items (tiling, the window list), localized through `Info.plist`.
    let window_menu = SubmenuBuilder::with_id(app, WINDOW_SUBMENU_ID, label(lang, Key::Window))
        .item(&PredefinedMenuItem::minimize(app, text(Key::Minimize))?)
        .item(&PredefinedMenuItem::maximize(app, text(Key::Zoom))?)
        .separator()
        .item(&PredefinedMenuItem::close_window(
            app,
            text(Key::CloseWindow),
        )?)
        .build()?;

    MenuBuilder::new(app)
        .item(&app_menu)
        .item(&edit_menu)
        .item(&window_menu)
        .build()
}

/// Sets the menu bar for `lang` and keeps macOS's own text in the same language from the next
/// launch; called at startup and when the language changes.
pub fn apply(app: &AppHandle, lang: Language) -> Result<()> {
    crate::i18n::system_language::sync(lang);

    let menu = build(app, lang).map_err(|err| anyhow::anyhow!("build app menu: {err}"))?;
    app.set_menu(menu)
        .map_err(|err| anyhow::anyhow!("set app menu: {err}"))?;
    Ok(())
}

/// Handles a click on an app-menu item; returns false for ids of other menus.
pub fn handle_event(app: &AppHandle, menu_id: &str) -> bool {
    if menu_id != SETTINGS_ID {
        return false;
    }

    if let Err(err) = window::show_window(app, PREFERENCE_WINDOW_LABEL) {
        log::warn!("open preferences from the app menu failed: {err}");
    }
    true
}
