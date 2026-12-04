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
        Key::PasteAs => "Paste As",
        Key::FormatMarkdown => "Markdown",
        Key::FormatMarkdownLink => "Markdown Link",
        Key::FormatCodeBlock => "Code Block",
        Key::FormatInlineCode => "Inline Code",
        Key::PasteAsMarkdown => "Paste as Markdown",
        Key::PasteAsMarkdownLink => "Paste as Markdown Link",
        Key::PasteAsCodeBlock => "Paste as Code Block",
        Key::PasteAsInlineCode => "Paste as Inline Code",
        Key::AddNote => "Add Note",
        Key::EditNote => "Edit Note",
        Key::EditText => "Edit Text",
        Key::AddToPasteStack => "Add to Paste Stack",
        Key::Delete => "Delete",
    }
}
