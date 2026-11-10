use crate::i18n::keys::TrayKey as Key;

/// Restituisce le voci del menu nell'area di notifica in italiano.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::Preference => "Impostazioni",
        Key::StartListening => "Riprendi registrazione",
        Key::StopListening => "Sospendi registrazione",
        Key::OpenSourceAddress => "Codice sorgente",
        Key::CheckForUpdates => "Controlla aggiornamenti",
        Key::Version => "Versione",
        Key::Relaunch => "Riavvia",
        Key::Exit => "Esci",
    }
}
