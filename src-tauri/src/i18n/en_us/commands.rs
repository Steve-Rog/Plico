use crate::i18n::keys::CommandKey as Key;

/// User-facing causes of Tauri command errors, in American English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::DragSourceFilesMissing => "The dragged source files no longer exist",
        Key::PasteFilesMissing => "The copied files no longer exist: they were moved or deleted",
        Key::DragImageMissing => "The image file no longer exists",
        Key::DragTextEmpty => "Text content is empty",
        Key::ExternalUrlUnsupported => "Only links starting with http or https can be opened",
        Key::TicketAddressInvalid => "The ticket address in Preferences is not a web address",
        Key::EditSensitiveMasked => {
            "This item is sensitive and masked: turn off masking of sensitive data in the settings to edit it"
        }
        Key::PreviewSensitiveMasked => {
            "This item is sensitive and masked: the format cannot be previewed"
        }
        Key::EditImageMissing => "The image is no longer available",
        Key::EditImagePrepareFailed => "Could not prepare an image copy",
        Key::EditImageLaunchFailed => "Could not open the image editor",
        Key::EditedTextEmpty => "The text cannot be empty",
        Key::RecognizedTextMissing => "No text found in this image",
        Key::PasteAsTooLarge => "The text is too large to convert",
        Key::PasteAsTooComplex => "The content is too complex to convert",
        Key::PasteAsFailed => "This item could not be converted",
        Key::PasteAsUnavailable => "This format is not available for this item",
        Key::PasteAsKeysHeld => "Release the modifier keys to paste",
        Key::LegacyMigrationFailed => {
            "Plico could not import your EcoPaste data. The original data was not touched: quit EcoPaste and open Plico again to retry."
        }
        Key::DatabaseOpenFailed => {
            "Plico cannot open its history database and will quit. Your data was not deleted and stays in this folder:"
        }
        Key::BackupPasswordRequired => "Enter the backup password",
        Key::BackupPasswordTooShort => "The backup password needs at least 8 characters",
        Key::BackupPlainWithPassword => "An unencrypted backup does not use a password",
        Key::BackupPickSaveLocation => "Choose where to save the backup",
        Key::BackupWrongExtension => "The backup file must end in .plicobak",
        Key::BackupPickFile => "Choose a .plicobak or .ecopastebak backup file",
        Key::BackupNotValid => "This is not a valid Plico backup file",
        Key::BackupTooLarge => "The backup is too large to import",
        Key::BackupExportTooLarge => "The history is too large for a single backup",
        Key::BackupNoSpace => "Not enough disk space to import the backup",
        Key::BackupHeaderInvalid => "The backup file header is not valid",
        Key::BackupEncryptionUnsupported => "This backup encryption is not supported",
        Key::BackupWrongPassword => "Wrong password or damaged backup file",
        Key::BackupMissingManifest => "The backup has no manifest.json",
        Key::BackupMissingDatabase => "The backup has no history database",
        Key::BackupMissingSettings => "The backup has no settings file",
        Key::BackupVersionUnsupported => "This backup format version is not supported",
        Key::PinboardNameEmpty => "The pinboard name cannot be empty",
        Key::PinboardRuleInvalidApp => "Choose a valid source app",
        Key::AppPickedLauncher => {
            "This file starts or updates another app: choose the app’s exe in the app-<version> folder next to it"
        }
        Key::PinboardRuleMissing => "The automatic rule no longer exists",
        Key::PinboardRuleDuplicate => "An automatic rule with this app, type and pinboard already exists",
        Key::PinboardRuleMissingGroup => "The destination pinboard no longer exists",
        Key::PasteStackAddCount => "Between 1 and 500 items can be added to the Paste Stack at once",
        Key::PasteStackSystemShortcut => "The system cut, copy and paste keys cannot be Paste Stack shortcuts",
        Key::ShelfShortcutInvalid => "A shelf shortcut key must be a letter",
        Key::ShelfShortcutReserved => "This letter is reserved and cannot be assigned",
        Key::ShelfShortcutTaken => "This letter is already used by another shelf shortcut",
        Key::PinboardNameTooLong => "The pinboard name can have at most 32 characters",
        Key::SvgPickFile => "Choose an SVG file",
        Key::SvgReadFailed => "Cannot read the SVG file",
        Key::SvgNotUtf8 => "The SVG file must be UTF-8 text",
        Key::SvgTooLarge => "The SVG icon cannot be larger than 256 KB",
        Key::SvgInvalid => "Choose a valid SVG icon",
        Key::SvgUnsafe => "The SVG icon cannot contain scripts or foreignObject",
        Key::LegacyImportNoType => "Choose at least one kind of data to import",
        Key::LegacyImportNoDatabase => "No EcoPaste database was found to import",
        Key::StorageDirsNested => "The new and the current data folder cannot be inside each other",
        Key::StorageTargetForeign => {
            "The chosen folder holds Plico data of another environment (development / production)"
        }
        Key::StorageTargetNotEmpty => "The chosen folder is not empty and is not a Plico data folder",
        Key::DeleteProtected => "This item is protected and cannot be deleted here",
        Key::ItemNotFound => "This item no longer exists",
        Key::CopyFoundLink => "The data folder contains a link or a special file: the move was cancelled and the data stays where it is",
        Key::AdminTasksRemoveCancelled => "The administrator launch tasks are still there",
        Key::AdminTasksRemoveFailed => "The administrator launch tasks could not be removed",
        Key::LanPairingUnavailable => "Pairing is currently unavailable",
        Key::LanShuttingDown => "Local network sharing is shutting down",
        Key::LanAuthorizationUnavailable => "Paired devices are unavailable",
        Key::LanServiceUnavailable => "Local network sharing is unavailable",
        #[cfg(target_os = "macos")]
        Key::LanOpenNetworkSettingsFailed => "Could not open Local Network settings",
        Key::LanBindFailed => "Cannot open a port on the local network",
        Key::LanKeyStoreUnavailable => "This device's key is unavailable",
        Key::LanPeerStoreUnreadable => "The paired device list cannot be read",
        Key::LanStateVersionUnsupported => "The local network settings come from a newer version of Plico",
        Key::LanStateUnreadable => "The local network settings cannot be read",
        Key::LanLocalNetworkDenied => "Local network access denied. Enable Plico in System Settings > Privacy & Security > Local Network, then restart sharing.",
        Key::LanFirewallRuleMissing => "The Windows Firewall rule for Plico is missing",
        Key::LanFirewallDeclined => "Permission denied: the Windows Firewall rule did not change",
        Key::LanFirewallChangeFailed => "Could not change the Windows Firewall rule",
        Key::LanManaged => "Your organization manages the firewall: other devices might not reach this PC",
        Key::LanInboundBlocked => "Windows blocks every incoming connection: other devices can't reach this PC",
        Key::LanElevatedUnsupported => "Local network sharing is unavailable while Plico runs as administrator",
    }
}
