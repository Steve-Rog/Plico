use crate::i18n::keys::UpdateKey as Key;

/// Self-update text, in Italian.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::AvailableTitle => "Plico {version} è disponibile",
        Key::AvailableBody => "Scegli “Aggiorna e riavvia”, o fai clic per vedere le novità.",
        Key::AvailableBodyPlain => "Aggiornalo dal menu di Plico o dalle Impostazioni.",
        Key::InstallButton => "Aggiorna e riavvia",
        Key::FailedTitle => "Aggiornamento di Plico non riuscito",
        Key::FailedBody => "Si apre la pagina della versione: puoi installarla a mano.",
        Key::RejectedBody => "La firma non corrisponde: l'aggiornamento è stato scartato.",
        Key::DownloadFailed => "Download interrotto: controlla la connessione",
        Key::SignatureInvalid => "La firma dell'aggiornamento non è valida",
        Key::InstallFailed => "Installazione interrotta",
        Key::NoUpdate => "Nessun aggiornamento disponibile",
        Key::UpToDateTitle => "Plico è aggiornato",
        Key::UpToDateBody => "Hai già l'ultima versione ({version}).",
        Key::CheckFailedTitle => "Controllo aggiornamenti non riuscito",
        Key::CheckFailed => "Impossibile contattare GitHub: controlla la connessione",
    }
}
