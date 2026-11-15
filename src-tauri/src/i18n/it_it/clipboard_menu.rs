use crate::i18n::keys::ClipboardMenuKey as Key;

/// Clipboard item context menu text, in Italian.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::Paste => "Incolla",
        Key::PasteAsPlainText => "Incolla come testo semplice",
        Key::PasteAsPath => "Incolla come percorso",
        Key::Copy => "Copia",
        Key::CopyText => "Copia testo",
        Key::SaveImage => "Salva immagine",
        Key::OpenLink => "Apri link",
        Key::SendEmail => "Invia email",
        Key::RevealInFinder => "Mostra nel Finder",
        Key::RevealInExplorer => "Mostra in Esplora file",
        Key::Favorite => "Aggiungi ai preferiti",
        Key::Unfavorite => "Rimuovi dai preferiti",
        Key::PinItem => "Fissa in cima",
        Key::UnpinItem => "Sblocca dalla cima",
        Key::MoveToGroup => "Raccolte",
        Key::AddNote => "Aggiungi titolo",
        Key::EditNote => "Modifica titolo",
        Key::EditText => "Modifica testo",
        Key::AddToPasteStack => "Aggiungi alla coda di incolla",
        Key::Delete => "Elimina",
    }
}
