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
        Key::OpenTicket => "Apri ticket",
        Key::SendEmail => "Invia email",
        Key::RevealInFinder => "Mostra nel Finder",
        Key::RevealInExplorer => "Mostra in Esplora file",
        Key::ShowInHistory => "Mostra nella cronologia",
        Key::SendTo => "Invia a",
        Key::DeviceOffline => "— non in linea",
        Key::NoPairedDevices => "Nessun dispositivo abbinato",
        Key::AddDevice => "Aggiungi dispositivo…",
        Key::SendHintSensitive => {
            "Card riservata: sembra contenere una chiave, un token o un link di accesso."
        }
        Key::SendHintSensitiveOff => {
            "Per inviarla attiva \"Consenti contenuti sensibili\" in Preferenze → Dispositivi."
        }
        Key::SendHintProtected => {
            "Card protetta: viene da un gestore di password o da un'app esclusa."
        }
        Key::SendHintTooLarge => "Testo troppo lungo da inviare (massimo 256 KB)",
        Key::Favorite => "Aggiungi ai preferiti",
        Key::Unfavorite => "Rimuovi dai preferiti",
        Key::PinItem => "Fissa in cima",
        Key::UnpinItem => "Sblocca dalla cima",
        Key::MoveToGroup => "Raccolte",
        Key::PasteAs => "Incolla come",
        Key::FormatMarkdown => "Markdown",
        Key::FormatMarkdownLink => "Link Markdown",
        Key::FormatCodeBlock => "Blocco di codice",
        Key::FormatInlineCode => "Codice inline",
        Key::FormatRichText => "Testo formattato",
        Key::FormatJsonPretty => "JSON indentato",
        Key::FormatJsonCompact => "JSON compatto",
        Key::FormatColoredCode => "Codice colorato",
        Key::FormatSqlFormatted => "SQL formattato",
        Key::FormatXmlIndented => "XML indentato",
        Key::FormatWithoutPrompts => "Senza prompt e numeri di riga",
        Key::FormatCleanLink => "Link pulito",
        Key::FormatImageText => "Testo dell'immagine",
        Key::FormatSingleLine => "Testo su una riga",
        Key::FormatCleanText => "Testo pulito",
        Key::FormatUppercase => "MAIUSCOLO",
        Key::FormatLowercase => "minuscolo",
        Key::FormatCapitalized => "Iniziale maiuscola",
        Key::PasteAsMarkdown => "Incolla come Markdown",
        Key::PasteAsMarkdownLink => "Incolla come link Markdown",
        Key::PasteAsCodeBlock => "Incolla come blocco di codice",
        Key::PasteAsInlineCode => "Incolla come codice inline",
        Key::PasteAsRichText => "Incolla come testo formattato",
        Key::PasteAsJsonPretty => "Incolla come JSON indentato",
        Key::PasteAsJsonCompact => "Incolla come JSON compatto",
        Key::PasteAsColoredCode => "Incolla come codice colorato",
        Key::PasteAsSqlFormatted => "Incolla come SQL formattato",
        Key::PasteAsXmlIndented => "Incolla come XML indentato",
        Key::PasteAsWithoutPrompts => "Incolla senza prompt e numeri di riga",
        Key::PasteAsCleanLink => "Incolla come link pulito",
        Key::PasteAsImageText => "Incolla testo dell'immagine",
        Key::PasteAsSingleLine => "Incolla su una riga",
        Key::PasteAsCleanText => "Incolla come testo pulito",
        Key::PasteAsUppercase => "Incolla in MAIUSCOLO",
        Key::PasteAsLowercase => "Incolla in minuscolo",
        Key::PasteAsCapitalized => "Incolla con iniziale maiuscola",
        Key::AddNote => "Aggiungi titolo",
        Key::EditNote => "Modifica titolo",
        Key::EditImage => "Modifica immagine",
        Key::EditText => "Modifica testo",
        Key::AddToPasteStack => "Aggiungi alla coda di incolla",
        Key::Delete => "Elimina",
    }
}
