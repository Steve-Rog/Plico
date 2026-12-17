use crate::i18n::keys::TrayKey as Key;

/// Tray menu text, in American English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::StartPasteStack => "Start Paste Stack",
        Key::EndPasteStack => "End Paste Stack",
        Key::Preference => "Preference",
        Key::StartListening => "Start Listening",
        Key::StopListening => "Stop Listening",
        Key::Website => "Website",
        Key::OpenSourceAddress => "Open Source Address",
        Key::Version => "Version",
        Key::InstallUpdate => "Update to Plico",
        Key::Updating => "Updating Plico…",
        Key::CheckUpdates => "Check for Updates…",
        Key::CheckingUpdates => "Checking for Updates…",
        Key::Relaunch => "Relaunch",
        Key::Exit => "Exit",
    }
}
