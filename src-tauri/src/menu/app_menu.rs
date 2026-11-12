//! The macOS menu bar, in the app's language.
//!
//! Tauri's default menu has English titles (File, Edit, View, Window, Help). Plico shows the menu
//! bar only while one of its windows is in front (Preferences, onboarding), so it keeps what those
//! need: the app menu, Edit (⌘C / ⌘V / ⌘Z in text fields go through it) and Window.

use tauri::menu::{Menu, MenuBuilder, PredefinedMenuItem, SubmenuBuilder, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Wry};

use crate::core::Result;
use crate::i18n::app_menu::{label, Key};
use crate::settings::Language;

fn build(app: &AppHandle, lang: Language) -> tauri::Result<Menu<Wry>> {
    let text = |key: Key| Some(label(lang, key));

    let app_menu = SubmenuBuilder::new(app, "Plico")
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

/// Sets the menu bar for `lang`; called at startup and when the language changes.
pub fn apply(app: &AppHandle, lang: Language) -> Result<()> {
    let menu = build(app, lang).map_err(|err| anyhow::anyhow!("build app menu: {err}"))?;
    app.set_menu(menu)
        .map_err(|err| anyhow::anyhow!("set app menu: {err}"))?;
    Ok(())
}
