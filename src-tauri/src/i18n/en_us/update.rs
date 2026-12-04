use crate::i18n::keys::UpdateKey as Key;

/// Self-update text, in English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::AvailableTitle => "Plico {version} is available",
        Key::AvailableBody => "Choose “Update and restart”, or click to see what's new.",
        Key::AvailableBodyPlain => "Update it from the Plico menu or from Preferences.",
        Key::InstallButton => "Update and restart",
        Key::FailedTitle => "Plico update failed",
        Key::FailedBody => "The release page opens: you can install it by hand.",
        Key::RejectedBody => "Its signature does not match: the update was discarded.",
        Key::DownloadFailed => "Download interrupted: check your connection",
        Key::SignatureInvalid => "The update's signature is not valid",
        Key::InstallFailed => "Installation interrupted",
        Key::NoUpdate => "No update available",
        Key::UpToDateTitle => "Plico is up to date",
        Key::UpToDateBody => "You have the latest version ({version}).",
        Key::CheckFailedTitle => "Update check failed",
        Key::CheckFailed => "Could not reach GitHub: check your connection",
    }
}
