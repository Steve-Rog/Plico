use crate::i18n::lan_send::{OutcomeText, THIS_KIND};
use crate::lan::SendResult;

/// Why a LAN send did not deliver, in Italian.
pub fn problem(result: SendResult, device: &str, this_device: &str) -> Option<OutcomeText> {
    let text = match result {
        SendResult::Delivered => return None,
        SendResult::Offline => OutcomeText::new(
            format!("{device} non è raggiungibile"),
            "Controlla che sia acceso, con Plico aperto e sulla stessa rete.",
        ),
        SendResult::ReceiveOff => OutcomeText::new(
            format!("{device} non riceve da questo {THIS_KIND}"),
            format!("Su {device} attiva \"Ricevi\" per {this_device} in Preferenze → Dispositivi."),
        ),
        SendResult::Refused => OutcomeText::new(
            format!("{device} ha rifiutato il testo"),
            "È vuoto o troppo lungo per quel dispositivo.",
        ),
        SendResult::RefusedSensitive => OutcomeText::new(
            format!("{device} non accetta contenuti sensibili"),
            format!("Su {device} attiva \"Consenti contenuti sensibili\" in Preferenze → Dispositivi. Serve anche \"Salva contenuti sensibili\"."),
        ),
        SendResult::Busy => OutcomeText::new(format!("{device} è occupato"), "Riprova tra poco."),
        SendResult::Sensitive => OutcomeText::new(
            "Card riservata",
            "Per inviarla attiva \"Consenti contenuti sensibili\" in Preferenze → Dispositivi.",
        ),
        SendResult::Protected => OutcomeText::new(
            "Card protetta",
            "Viene da un gestore di password o da un'app esclusa: Plico non la invia.",
        ),
        SendResult::TooLarge => OutcomeText::new(
            "Testo troppo lungo da inviare",
            "Il massimo è 256 KB.",
        ),
        SendResult::Incompatible => OutcomeText::new(
            "Versioni di Plico non compatibili",
            format!("Aggiorna Plico su questo {THIS_KIND} e su {device}."),
        ),
        SendResult::Unconfirmed => OutcomeText::new(
            "Consegna non confermata",
            format!("{device} potrebbe averla ricevuta: controlla la sua cronologia prima di inviare di nuovo."),
        ),
        SendResult::NotPaired => OutcomeText::new(
            format!("{device} non riconosce questo {THIS_KIND}"),
            "Abbinali di nuovo.",
        ),
        SendResult::Failed => OutcomeText::new(
            "Invio non riuscito",
            format!("Il testo non è arrivato a {device}."),
        ),
        SendResult::Cancelled => OutcomeText::new(
            "Invio annullato",
            format!("La condivisione si è spenta o {device} non è più abbinato."),
        ),
    };

    Some(text)
}
