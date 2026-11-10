use crate::i18n::keys::CommandKey as Key;

/// Restituisce in italiano le cause d'errore dei comandi Tauri mostrate all'utente.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::DragSourceFilesMissing => "I file trascinati non esistono più",
        Key::DragImageMissing => "Il file immagine non esiste più",
        Key::DragTextEmpty => "Il testo è vuoto",
        Key::ExternalUrlUnsupported => "Si possono aprire solo link che iniziano con http o https",
        Key::EditedTextEmpty => "Il testo non può essere vuoto",
        Key::LegacyMigrationFailed => {
            "Plico non è riuscito a importare i dati di EcoPaste. I dati originali non sono stati toccati: chiudi EcoPaste e riapri Plico per riprovare."
        }
    }
}
