use crate::i18n::keys::AppMenuKey as Key;

/// Returns the macOS menu bar items in Italian.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::About => "Informazioni su Plico",
        Key::Settings => "Impostazioni…",
        Key::Services => "Servizi",
        Key::Edit => "Modifica",
        Key::Window => "Finestra",
        Key::Hide => "Nascondi Plico",
        Key::HideOthers => "Nascondi altre",
        Key::ShowAll => "Mostra tutte",
        Key::Quit => "Esci da Plico",
        Key::Undo => "Annulla",
        Key::Redo => "Ripeti",
        Key::Cut => "Taglia",
        Key::Copy => "Copia",
        Key::Paste => "Incolla",
        Key::SelectAll => "Seleziona tutto",
        Key::Minimize => "Contrai",
        Key::Zoom => "Ingrandisci",
        Key::CloseWindow => "Chiudi",
    }
}
