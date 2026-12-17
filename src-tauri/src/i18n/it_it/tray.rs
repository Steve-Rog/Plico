use crate::i18n::keys::TrayKey as Key;

/// Tray menu text, in Italian.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::StartPasteStack => "Avvia coda di incolla",
        Key::EndPasteStack => "Chiudi coda di incolla",
        Key::Preference => "Impostazioni",
        Key::StartListening => "Riprendi registrazione",
        Key::StopListening => "Sospendi registrazione",
        Key::Website => "Sito web",
        Key::OpenSourceAddress => "Codice sorgente",
        Key::Version => "Versione",
        Key::InstallUpdate => "Aggiorna a Plico",
        Key::Updating => "Aggiornamento di Plico…",
        Key::CheckUpdates => "Controlla aggiornamenti…",
        Key::CheckingUpdates => "Controllo aggiornamenti…",
        Key::Relaunch => "Riavvia",
        Key::Exit => "Esci",
    }
}
