use crate::i18n::keys::CommandKey as Key;

/// User-facing causes of Tauri command errors, in Italian.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::DragSourceFilesMissing => "I file trascinati non esistono più",
        Key::PasteFilesMissing => "I file copiati non esistono più: sono stati spostati o eliminati",
        Key::DragImageMissing => "Il file immagine non esiste più",
        Key::DragTextEmpty => "Il testo è vuoto",
        Key::ExternalUrlUnsupported => "Si possono aprire solo link che iniziano con http o https",
        Key::TicketAddressInvalid => "L'indirizzo dei ticket nelle impostazioni non è un indirizzo web",
        Key::EditSensitiveMasked => {
            "Questo elemento è sensibile e mascherato: disattiva il mascheramento dei dati sensibili nelle impostazioni per modificarlo"
        }
        Key::PreviewSensitiveMasked => {
            "Questo elemento è sensibile e mascherato: il formato non può essere mostrato in anteprima"
        }
        Key::EditImageMissing => "L'immagine non è più disponibile",
        Key::EditImagePrepareFailed => "Impossibile preparare una copia dell'immagine",
        Key::EditImageLaunchFailed => "Impossibile aprire l'editor di immagini",
        Key::EditedTextEmpty => "Il testo non può essere vuoto",
        Key::RecognizedTextMissing => "Nessun testo trovato in questa immagine",
        Key::PasteAsTooLarge => "Il testo è troppo grande per essere convertito",
        Key::PasteAsTooComplex => "Il contenuto è troppo complesso per essere convertito",
        Key::PasteAsFailed => "Non è stato possibile convertire questo elemento",
        Key::PasteAsUnavailable => "Questo formato non è disponibile per questo elemento",
        Key::PasteAsKeysHeld => "Rilascia i tasti modificatori per incollare",
        Key::LegacyMigrationFailed => {
            "Plico non è riuscito a importare i dati di EcoPaste. I dati originali non sono stati toccati: chiudi EcoPaste e riapri Plico per riprovare."
        }
        Key::DatabaseOpenFailed => {
            "Plico non riesce ad aprire il database della cronologia e si chiude. I tuoi dati non sono stati cancellati e restano in questa cartella:"
        }
        Key::BackupPasswordRequired => "Inserisci la password del backup",
        Key::BackupPasswordTooShort => "La password del backup deve avere almeno 8 caratteri",
        Key::BackupPlainWithPassword => "Un backup non cifrato non usa password",
        Key::BackupPickSaveLocation => "Scegli dove salvare il backup",
        Key::BackupWrongExtension => "Il file di backup deve terminare con .plicobak",
        Key::BackupPickFile => "Scegli un file di backup .plicobak o .ecopastebak",
        Key::BackupNotValid => "Non è un file di backup di Plico valido",
        Key::BackupTooLarge => "Il backup è troppo grande da importare",
        Key::BackupExportTooLarge => "La cronologia è troppo grande per un solo backup",
        Key::BackupNoSpace => "Spazio su disco insufficiente per importare il backup",
        Key::BackupHeaderInvalid => "L'intestazione del file di backup non è valida",
        Key::BackupEncryptionUnsupported => "Questo tipo di cifratura del backup non è supportato",
        Key::BackupWrongPassword => "Password errata o file di backup danneggiato",
        Key::BackupMissingManifest => "Nel backup manca il file manifest.json",
        Key::BackupMissingDatabase => "Nel backup manca il database della cronologia",
        Key::BackupMissingSettings => "Nel backup manca il file delle impostazioni",
        Key::BackupVersionUnsupported => "Questa versione del formato di backup non è supportata",
        Key::PinboardNameEmpty => "Il nome della raccolta non può essere vuoto",
        Key::PinboardRuleInvalidApp => "Scegli un’app di origine valida",
        Key::AppPickedLauncher => {
            "Questo file avvia o aggiorna un’altra app: scegli l’exe dell’app nella cartella app-<versione> accanto"
        }
        Key::PinboardRuleMissing => "La regola automatica non esiste più",
        Key::PinboardRuleDuplicate => "Esiste già una regola automatica per questa app, questo tipo e questa raccolta",
        Key::PinboardRuleMissingGroup => "La raccolta di destinazione non esiste più",
        Key::PasteStackAddCount => "Puoi aggiungere da 1 a 500 elementi alla volta alla coda di incolla",
        Key::PasteStackSystemShortcut => "Taglia, copia e incolla del sistema non possono essere scorciatoie della coda di incolla",
        Key::ShelfShortcutInvalid => "Il tasto di una scorciatoia della barra deve essere una lettera",
        Key::ShelfShortcutReserved => "Questa lettera è riservata e non può essere assegnata",
        Key::ShelfShortcutTaken => "Questa lettera è già usata da un'altra scorciatoia della barra",
        Key::PinboardNameTooLong => "Il nome della raccolta può avere al massimo 32 caratteri",
        Key::SvgPickFile => "Scegli un file SVG",
        Key::SvgReadFailed => "Impossibile leggere il file SVG",
        Key::SvgNotUtf8 => "Il file SVG deve essere testo UTF-8",
        Key::SvgTooLarge => "L'icona SVG non può superare 256 KB",
        Key::SvgInvalid => "Scegli un'icona SVG valida",
        Key::SvgUnsafe => "L'icona SVG non può contenere script o foreignObject",
        Key::LegacyImportNoType => "Scegli almeno un tipo di dati da importare",
        Key::LegacyImportNoDatabase => "Non è stato trovato nessun database di EcoPaste da importare",
        Key::StorageDirsNested => {
            "La nuova cartella dati e quella attuale non possono stare una dentro l'altra"
        }
        Key::StorageTargetForeign => {
            "La cartella scelta contiene dati di Plico di un altro ambiente (sviluppo / produzione)"
        }
        Key::StorageTargetNotEmpty => {
            "La cartella scelta non è vuota e non è una cartella dati di Plico"
        }
        Key::DeleteProtected => "Questo elemento è protetto e non può essere eliminato qui",
        Key::ItemNotFound => "Questo elemento non esiste più",
        Key::CopyFoundLink => "La cartella dati contiene un collegamento o un file speciale: spostamento annullato, i dati restano dove sono",
        Key::AdminTasksRemoveCancelled => "Le attività per l'avvio come amministratore sono ancora presenti",
        Key::AdminTasksRemoveFailed => "Non è stato possibile rimuovere le attività per l'avvio come amministratore",
        Key::LanPairingUnavailable => "L’abbinamento non è disponibile in questo momento",
        Key::LanShuttingDown => "La condivisione in rete locale si sta chiudendo",
        Key::LanAuthorizationUnavailable => "I dispositivi abbinati non sono disponibili",
        Key::LanServiceUnavailable => "La condivisione in rete locale non è disponibile",
        #[cfg(target_os = "macos")]
        Key::LanOpenNetworkSettingsFailed => "Impossibile aprire le impostazioni della rete locale",
        Key::LanBindFailed => "Impossibile aprire una porta sulla rete locale",
        Key::LanKeyStoreUnavailable => "La chiave di questo dispositivo non è disponibile",
        Key::LanPeerStoreUnreadable => "L'elenco dei dispositivi abbinati non è leggibile",
        Key::LanStateVersionUnsupported => "Le impostazioni della rete locale vengono da una versione più recente di Plico",
        Key::LanStateUnreadable => "Le impostazioni della rete locale non sono leggibili",
        Key::LanLocalNetworkDenied => "Accesso alla rete locale negato. Abilita Plico in Impostazioni di Sistema > Privacy e sicurezza > Rete locale, poi riavvia la condivisione.",
        Key::LanFirewallRuleMissing => "Manca la regola del Firewall di Windows per Plico",
        Key::LanFirewallDeclined => "Autorizzazione negata: la regola del Firewall di Windows non è cambiata",
        Key::LanFirewallChangeFailed => "Impossibile modificare la regola del Firewall di Windows",
        Key::LanManaged => "Il firewall è gestito dalla tua organizzazione: gli altri dispositivi potrebbero non raggiungere questo PC",
        Key::LanInboundBlocked => "Windows blocca tutte le connessioni in entrata: gli altri dispositivi non possono raggiungere questo PC",
        Key::LanElevatedUnsupported => "La condivisione in rete locale non è disponibile quando Plico è avviato come amministratore",
    }
}
