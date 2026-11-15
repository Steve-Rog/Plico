use crate::i18n::keys::TrayKey as Key;

/// Tray menu text, in American English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::StartPasteStack => "Start Paste Stack",
        Key::EndPasteStack => "End Paste Stack",
        Key::Preference => "Preference",
        Key::StartListening => "Start Listening",
        Key::StopListening => "Stop Listening",
        Key::OpenSourceAddress => "Open Source Address",
        Key::CheckForUpdates => "Check for Updates",
        Key::Version => "Version",
        Key::Relaunch => "Relaunch",
        Key::Exit => "Exit",
    }
}
