use crate::i18n::keys::AppMenuKey as Key;

/// Returns the macOS menu bar items in English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::About => "About Plico",
        Key::Settings => "Settings…",
        Key::Services => "Services",
        Key::Edit => "Edit",
        Key::Window => "Window",
        Key::Hide => "Hide Plico",
        Key::HideOthers => "Hide Others",
        Key::ShowAll => "Show All",
        Key::Quit => "Quit Plico",
        Key::Undo => "Undo",
        Key::Redo => "Redo",
        Key::Cut => "Cut",
        Key::Copy => "Copy",
        Key::Paste => "Paste",
        Key::SelectAll => "Select All",
        Key::Minimize => "Minimize",
        Key::Zoom => "Zoom",
        Key::CloseWindow => "Close",
    }
}
