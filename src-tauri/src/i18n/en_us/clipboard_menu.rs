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
        Key::OpenTicket => "Open Ticket",
        Key::SendEmail => "Send Email",
        Key::RevealInFinder => "Show in Finder",
        Key::RevealInExplorer => "Show in Explorer",
        Key::ShowInHistory => "Show in History",
        Key::SendTo => "Send to",
        Key::DeviceOffline => "— offline",
        Key::NoPairedDevices => "No paired devices",
        Key::AddDevice => "Add device…",
        Key::SendHintSensitive => {
            "Private card: it seems to contain a key, a token or a sign-in link."
        }
        Key::SendHintSensitiveOff => {
            "To send it, turn on \"Allow sensitive content\" in Preferences → Devices."
        }
        Key::SendHintProtected => {
            "Protected card: it comes from a password manager or an excluded app."
        }
        Key::SendHintTooLarge => "Text too long to send (256 KB maximum)",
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
        Key::FormatRichText => "Formatted Text",
        Key::FormatJsonPretty => "Indented JSON",
        Key::FormatJsonCompact => "Compact JSON",
        Key::FormatColoredCode => "Colored Code",
        Key::FormatSqlFormatted => "Formatted SQL",
        Key::FormatXmlIndented => "Indented XML",
        Key::FormatWithoutPrompts => "Without Prompts and Line Numbers",
        Key::FormatCleanLink => "Clean Link",
        Key::FormatImageText => "Text of the Image",
        Key::FormatSingleLine => "Single Line",
        Key::FormatCleanText => "Clean Text",
        Key::FormatUppercase => "UPPERCASE",
        Key::FormatLowercase => "lowercase",
        Key::FormatCapitalized => "Sentence case",
        Key::PasteAsMarkdown => "Paste as Markdown",
        Key::PasteAsMarkdownLink => "Paste as Markdown Link",
        Key::PasteAsCodeBlock => "Paste as Code Block",
        Key::PasteAsInlineCode => "Paste as Inline Code",
        Key::PasteAsRichText => "Paste as Formatted Text",
        Key::PasteAsJsonPretty => "Paste as Indented JSON",
        Key::PasteAsJsonCompact => "Paste as Compact JSON",
        Key::PasteAsColoredCode => "Paste as Colored Code",
        Key::PasteAsSqlFormatted => "Paste as Formatted SQL",
        Key::PasteAsXmlIndented => "Paste as Indented XML",
        Key::PasteAsWithoutPrompts => "Paste without Prompts and Line Numbers",
        Key::PasteAsCleanLink => "Paste as Clean Link",
        Key::PasteAsImageText => "Paste Text of the Image",
        Key::PasteAsSingleLine => "Paste on a Single Line",
        Key::PasteAsCleanText => "Paste as Clean Text",
        Key::PasteAsUppercase => "Paste in UPPERCASE",
        Key::PasteAsLowercase => "Paste in lowercase",
        Key::PasteAsCapitalized => "Paste in Sentence case",
        Key::AddNote => "Add Note",
        Key::EditNote => "Edit Note",
        Key::EditImage => "Edit image",
        Key::EditText => "Edit Text",
        Key::AddToPasteStack => "Add to Paste Stack",
        Key::Delete => "Delete",
    }
}
