use crate::i18n::keys::AdminKey as Key;

/// "Run as administrator" text, in Italian.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::StaleTasksTitle => "Rimuovi le attività di Plico come amministratore",
        Key::StaleTasksBody => {
            "Sono rimaste attività che avviano Plico come amministratore senza chiedere conferma. Rimuovile da Impostazioni › Generali › Permessi."
        }
    }
}
