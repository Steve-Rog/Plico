use crate::i18n::keys::ClipboardMenuKey as Key;

/// Clipboard item context menu text, in American English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::Paste => "Paste",
        Key::PasteAsPlainText => "Paste as Plain Text",
        Key::PasteAsPath => "Paste as Path",
        Key::Copy => "Copy",
        Key::CopyText => "Copy Text",
        Key::SaveImage => "Save Image",
        Key::OpenLink => "Open Link",
        Key::SendEmail => "Send Email",
        Key::RevealInFinder => "Show in Finder",
        Key::RevealInExplorer => "Show in Explorer",
        Key::Favorite => "Favorite",
        Key::Unfavorite => "Unfavorite",
        Key::PinItem => "Pin to Top",
        Key::UnpinItem => "Unpin from Top",
        Key::MoveToGroup => "Pinboards",
        Key::AddNote => "Add Note",
        Key::EditNote => "Edit Note",
        Key::EditText => "Edit Text",
        Key::AddToPasteStack => "Add to Paste Stack",
        Key::Delete => "Delete",
    }
}
