#[derive(Debug, Clone, Copy)]
pub enum ClipboardMenuKey {
    Paste,
    PasteAsPlainText,
    PasteAsPath,
    Copy,
    CopyText,
    SaveImage,
    OpenLink,
    OpenTicket,
    SendEmail,
    RevealInFinder,
    RevealInExplorer,
    ShowInHistory,
    SendTo,
    /// Follows the name of a device discovery does not see.
    DeviceOffline,
    NoPairedDevices,
    AddDevice,
    SendHintSensitive,
    SendHintSensitiveOff,
    SendHintProtected,
    SendHintTooLarge,
    Favorite,
    Unfavorite,
    PinItem,
    UnpinItem,
    MoveToGroup,
    PasteAs,
    FormatMarkdown,
    FormatMarkdownLink,
    FormatCodeBlock,
    FormatInlineCode,
    FormatRichText,
    FormatJsonPretty,
    FormatJsonCompact,
    FormatColoredCode,
    FormatSqlFormatted,
    FormatXmlIndented,
    FormatWithoutPrompts,
    FormatCleanLink,
    FormatImageText,
    FormatSingleLine,
    FormatCleanText,
    FormatUppercase,
    FormatLowercase,
    FormatCapitalized,
    PasteAsMarkdown,
    PasteAsMarkdownLink,
    PasteAsCodeBlock,
    PasteAsInlineCode,
    PasteAsRichText,
    PasteAsJsonPretty,
    PasteAsJsonCompact,
    PasteAsColoredCode,
    PasteAsSqlFormatted,
    PasteAsXmlIndented,
    PasteAsWithoutPrompts,
    PasteAsCleanLink,
    PasteAsImageText,
    PasteAsSingleLine,
    PasteAsCleanText,
    PasteAsUppercase,
    PasteAsLowercase,
    PasteAsCapitalized,
    AddNote,
    EditNote,
    EditText,
    EditImage,
    AddToPasteStack,
    Delete,
}

#[derive(Debug, Clone, Copy)]
pub enum CommandKey {
    DragSourceFilesMissing,
    PasteFilesMissing,
    DragImageMissing,
    DragTextEmpty,
    ExternalUrlUnsupported,
    TicketAddressInvalid,
    LegacyMigrationFailed,
    DatabaseOpenFailed,
    EditedTextEmpty,
    EditImageMissing,
    EditImagePrepareFailed,
    EditImageLaunchFailed,
    RecognizedTextMissing,
    PasteAsTooLarge,
    PasteAsTooComplex,
    PasteAsFailed,
    PasteAsUnavailable,
    PasteAsKeysHeld,
    EditSensitiveMasked,
    PreviewSensitiveMasked,
    BackupPasswordRequired,
    BackupPasswordTooShort,
    BackupPlainWithPassword,
    BackupPickSaveLocation,
    BackupWrongExtension,
    BackupPickFile,
    BackupNotValid,
    BackupTooLarge,
    BackupExportTooLarge,
    BackupNoSpace,
    BackupHeaderInvalid,
    BackupEncryptionUnsupported,
    BackupWrongPassword,
    BackupMissingManifest,
    BackupMissingDatabase,
    BackupMissingSettings,
    BackupVersionUnsupported,
    PinboardNameEmpty,
    PinboardRuleInvalidApp,
    /// The exe picked as a source app only starts or updates a Squirrel app and owns no window.
    #[cfg_attr(
        not(target_os = "windows"),
        allow(dead_code, reason = "Squirrel launchers exist only on Windows")
    )]
    AppPickedLauncher,
    PinboardRuleMissing,
    PinboardRuleDuplicate,
    PinboardRuleMissingGroup,
    PasteStackAddCount,
    PasteStackSystemShortcut,
    ShelfShortcutInvalid,
    ShelfShortcutReserved,
    ShelfShortcutTaken,
    PinboardNameTooLong,
    SvgPickFile,
    SvgReadFailed,
    SvgNotUtf8,
    SvgTooLarge,
    SvgInvalid,
    SvgUnsafe,
    LegacyImportNoType,
    LegacyImportNoDatabase,
    StorageDirsNested,
    StorageTargetForeign,
    StorageTargetNotEmpty,
    DeleteProtected,
    ItemNotFound,
    CopyFoundLink,
    /// The user declined the UAC prompt that deletes the stale administrator launch tasks.
    #[cfg_attr(
        not(target_os = "windows"),
        allow(dead_code, reason = "administrator tasks exist only on Windows")
    )]
    AdminTasksRemoveCancelled,
    /// The elevated delete of those tasks did not start, or left some of them.
    #[cfg_attr(
        not(target_os = "windows"),
        allow(dead_code, reason = "administrator tasks exist only on Windows")
    )]
    AdminTasksRemoveFailed,
    /// The LAN service is closing with the app.
    LanShuttingDown,
    /// Pairing requires an active listener and no backup import.
    LanPairingUnavailable,
    /// Saved LAN trust was never loaded.
    LanAuthorizationUnavailable,
    /// The LAN identity or delivery endpoint is missing.
    LanServiceUnavailable,
    /// The LAN listener could not open its port.
    LanBindFailed,
    #[cfg(target_os = "macos")]
    LanOpenNetworkSettingsFailed,
    LanKeyStoreUnavailable,
    LanPeerStoreUnreadable,
    LanStateVersionUnsupported,
    LanStateUnreadable,
    LanFirewallRuleMissing,
    /// The user declined the administrator prompt for the firewall rule.
    LanFirewallDeclined,
    LanFirewallChangeFailed,
    LanManaged,
    LanInboundBlocked,
    LanLocalNetworkDenied,
    #[cfg_attr(
        not(target_os = "windows"),
        allow(dead_code, reason = "elevation is checked only on Windows")
    )]
    LanElevatedUnsupported,
}

#[derive(Debug, Clone, Copy)]
pub enum TrayKey {
    StartPasteStack,
    EndPasteStack,
    Preference,
    StartListening,
    StopListening,
    Website,
    OpenSourceAddress,
    Version,
    /// Followed by the new version number, e.g. "Aggiorna a Plico 1.2.2".
    InstallUpdate,
    /// Shown, disabled, while an update downloads and installs.
    Updating,
    /// Asks GitHub for a newer release now.
    CheckUpdates,
    /// Shown, disabled, while that check runs.
    CheckingUpdates,
    Relaunch,
    Exit,
}

/// Items of the macOS menu bar.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMenuKey {
    About,
    Settings,
    Services,
    Edit,
    Window,
    Hide,
    HideOthers,
    ShowAll,
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Minimize,
    Zoom,
    CloseWindow,
}

/// Type names on the drag ghost card; format names (HTML, RTF, Email) are not translated.
#[derive(Debug, Clone, Copy)]
pub enum DragGhostKey {
    Link,
    Color,
    Path,
    Image,
    Files,
    Text,
}

/// The notification about stale "Run as administrator" tasks.
#[cfg(target_os = "windows")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminKey {
    StaleTasksTitle,
    StaleTasksBody,
}

/// Self-update text: the system notification and the causes of a failed install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateKey {
    /// Contains `{version}`.
    AvailableTitle,
    AvailableBody,
    /// The same notification without a button (Plico running as administrator, toast failed).
    AvailableBodyPlain,
    /// The notification's button: downloads, installs and restarts Plico.
    InstallButton,
    FailedTitle,
    FailedBody,
    /// The package failed its signature check: discarded, no release page.
    RejectedBody,
    DownloadFailed,
    SignatureInvalid,
    InstallFailed,
    NoUpdate,
    /// A check the user asked for found nothing newer.
    UpToDateTitle,
    /// Contains `{version}`, the running version.
    UpToDateBody,
    CheckFailedTitle,
    /// The check could not reach the release feed (also the command's error text).
    CheckFailed,
}
