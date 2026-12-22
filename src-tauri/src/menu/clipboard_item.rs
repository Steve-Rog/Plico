//! Item context menu (Rust side).
//!
//! - **macOS**: native muda `Menu` + `popup_menu`. The NSPanel does not resign key, so the menu
//!   does not steal the frontmost app's focus; the menu instance is kept by
//!   [`native::ClipboardItemMenuState`]
//!   until the next popup replaces it, avoiding the muda use-after-free of tauri-apps/tauri#9470.
//! - **Windows**: muda's `TrackPopupMenu` must bring the menu owner to the front, which takes
//!   focus away from
//!   the app the user was in (e.g. an Explorer rename box). A custom
//!   webview window (`focusable: false`, no focus stealing) is used instead, in
//!   [`super::context_window`].
//!
//! The rest (toasts / confirm modals / syncing the list's local mirror) stays in the frontend's
//! `List.tsx`;
//! this module only shows the menu and, on a click, emits `clipboard://menu-action` to the
//! frontend.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::clipboard::transform::{self, FormatOption, PasteFormat};
use crate::core::{AppError, Result};
use crate::db::DatabaseState;
use crate::lan::{LanService, SendMenu};
use crate::settings::{Language, ShelfShortcuts};

/// Event the frontend listens to: carries `{action, itemId}`; `List.tsx` dispatches it to the
/// existing handlers.
#[cfg(target_os = "macos")]
pub const CLIPBOARD_MENU_ACTION_EVENT: &str = "clipboard://menu-action";

/// Matches the frontend's `ClipboardAction` (`serde(rename_all = "camelCase")`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipboardMenuAction {
    Paste,
    PasteAsPlainText,
    PasteAsPath,
    /// Opens the "paste as" submenu; never picked itself.
    PasteAs,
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
    Copy,
    CopyText,
    SaveImage,
    OpenLink,
    /// Offered by the frontend, which reads the ticket from the card.
    OpenTicket,
    SendEmail,
    RevealInFinder,
    RevealInExplorer,
    ShowInHistory,
    /// Opens the "send to" submenu; its device rows send the picked device along.
    SendTo,
    /// Last row of that submenu: opens Preferences on the paired devices.
    AddDevice,
    ToggleFavorite,
    TogglePinned,
    MoveToGroup,
    EditText,
    EditImage,
    EditNote,
    AddToPasteStack,
    Delete,
}

impl ClipboardMenuAction {
    /// The menu label in the current language; toggle actions flip with the current state.
    pub(super) fn label(
        self,
        lang: Language,
        is_favorite: bool,
        is_pinned: bool,
        has_note: bool,
    ) -> &'static str {
        use crate::i18n::clipboard_menu::Key;

        let key = match self {
            Self::Paste => Key::Paste,
            Self::PasteAsPlainText => Key::PasteAsPlainText,
            Self::PasteAsPath => Key::PasteAsPath,
            Self::PasteAs => Key::PasteAs,
            Self::PasteAsMarkdown => Key::FormatMarkdown,
            Self::PasteAsMarkdownLink => Key::FormatMarkdownLink,
            Self::PasteAsCodeBlock => Key::FormatCodeBlock,
            Self::PasteAsInlineCode => Key::FormatInlineCode,
            Self::PasteAsRichText => Key::FormatRichText,
            Self::PasteAsJsonPretty => Key::FormatJsonPretty,
            Self::PasteAsJsonCompact => Key::FormatJsonCompact,
            Self::PasteAsColoredCode => Key::FormatColoredCode,
            Self::PasteAsSqlFormatted => Key::FormatSqlFormatted,
            Self::PasteAsXmlIndented => Key::FormatXmlIndented,
            Self::PasteAsWithoutPrompts => Key::FormatWithoutPrompts,
            Self::PasteAsCleanLink => Key::FormatCleanLink,
            Self::PasteAsImageText => Key::FormatImageText,
            Self::PasteAsSingleLine => Key::FormatSingleLine,
            Self::PasteAsCleanText => Key::FormatCleanText,
            Self::PasteAsUppercase => Key::FormatUppercase,
            Self::PasteAsLowercase => Key::FormatLowercase,
            Self::PasteAsCapitalized => Key::FormatCapitalized,
            Self::Copy => Key::Copy,
            Self::CopyText => Key::CopyText,
            Self::SaveImage => Key::SaveImage,
            Self::OpenLink => Key::OpenLink,
            Self::OpenTicket => Key::OpenTicket,
            Self::SendEmail => Key::SendEmail,
            Self::RevealInFinder => Key::RevealInFinder,
            Self::RevealInExplorer => Key::RevealInExplorer,
            Self::ShowInHistory => Key::ShowInHistory,
            Self::SendTo => Key::SendTo,
            Self::AddDevice => Key::AddDevice,
            Self::ToggleFavorite => {
                if is_favorite {
                    Key::Unfavorite
                } else {
                    Key::Favorite
                }
            }
            Self::TogglePinned => {
                if is_pinned {
                    Key::UnpinItem
                } else {
                    Key::PinItem
                }
            }
            Self::MoveToGroup => Key::MoveToGroup,
            Self::EditText => Key::EditText,
            Self::EditImage => Key::EditImage,
            Self::EditNote => {
                if has_note {
                    Key::EditNote
                } else {
                    Key::AddNote
                }
            }
            Self::AddToPasteStack => Key::AddToPasteStack,
            Self::Delete => Key::Delete,
        };

        crate::i18n::clipboard_menu::label(lang, key)
    }

    /// Accelerator text (muda and the frontend menu share the platform-neutral `"CmdOrCtrl+X"`);
    /// the editable ⌘ / Ctrl letters come from the user's `shelf` keys, none when cleared.
    pub(super) fn accelerator(self, shelf: &ShelfShortcuts) -> Option<String> {
        let letter = |value: &str| (!value.is_empty()).then(|| format!("CmdOrCtrl+{value}"));

        match self {
            Self::Paste => Some("Enter".into()),
            Self::PasteAsPlainText | Self::PasteAsPath => Some("CmdOrCtrl+Enter".into()),
            Self::Copy => Some("CmdOrCtrl+C".into()),
            Self::CopyText
            | Self::SaveImage
            | Self::ShowInHistory
            | Self::SendTo
            | Self::AddDevice => None,
            Self::PasteAs => Some("Alt+Enter".into()),
            Self::PasteAsMarkdown
            | Self::PasteAsMarkdownLink
            | Self::PasteAsCodeBlock
            | Self::PasteAsInlineCode
            | Self::PasteAsRichText
            | Self::PasteAsJsonPretty
            | Self::PasteAsJsonCompact
            | Self::PasteAsColoredCode
            | Self::PasteAsSqlFormatted
            | Self::PasteAsXmlIndented
            | Self::PasteAsWithoutPrompts
            | Self::PasteAsCleanLink
            | Self::PasteAsImageText
            | Self::PasteAsSingleLine
            | Self::PasteAsCleanText
            | Self::PasteAsUppercase
            | Self::PasteAsLowercase
            | Self::PasteAsCapitalized => None,
            Self::OpenLink
            | Self::OpenTicket
            | Self::SendEmail
            | Self::RevealInFinder
            | Self::RevealInExplorer => letter(&shelf.open_selected),
            Self::ToggleFavorite => letter(&shelf.favorite_selected),
            Self::TogglePinned => letter(&shelf.pin_selected),
            Self::MoveToGroup => None,
            Self::EditText | Self::EditImage => letter(&shelf.edit_selected),
            Self::EditNote => letter(&shelf.note_selected),
            Self::AddToPasteStack => None,
            Self::Delete => Some("CmdOrCtrl+Backspace".into()),
        }
    }
}

impl ClipboardMenuAction {
    /// The menu entry of a "paste as" format.
    fn for_format(format: PasteFormat) -> Self {
        match format {
            PasteFormat::Markdown => Self::PasteAsMarkdown,
            PasteFormat::MarkdownLink => Self::PasteAsMarkdownLink,
            PasteFormat::CodeBlock => Self::PasteAsCodeBlock,
            PasteFormat::InlineCode => Self::PasteAsInlineCode,
            PasteFormat::RichText => Self::PasteAsRichText,
            PasteFormat::JsonPretty => Self::PasteAsJsonPretty,
            PasteFormat::JsonCompact => Self::PasteAsJsonCompact,
            PasteFormat::ColoredCode => Self::PasteAsColoredCode,
            PasteFormat::SqlFormatted => Self::PasteAsSqlFormatted,
            PasteFormat::XmlIndented => Self::PasteAsXmlIndented,
            PasteFormat::WithoutPrompts => Self::PasteAsWithoutPrompts,
            PasteFormat::CleanLink => Self::PasteAsCleanLink,
            PasteFormat::ImageText => Self::PasteAsImageText,
            PasteFormat::SingleLine => Self::PasteAsSingleLine,
            PasteFormat::CleanText => Self::PasteAsCleanText,
            PasteFormat::Uppercase => Self::PasteAsUppercase,
            PasteFormat::Lowercase => Self::PasteAsLowercase,
            PasteFormat::Capitalized => Self::PasteAsCapitalized,
        }
    }
}

/// One entry of the "paste as" menu. Labels are built when the menu opens: the code block names
/// the language guessed from the item.
#[derive(Debug, Clone)]
pub(super) struct PasteFormatEntry {
    pub action: ClipboardMenuAction,
    pub label: String,
    /// The format pasted with last in this session: checked / highlighted.
    pub is_last: bool,
}

impl PasteFormatEntry {
    /// `standalone` entries are the whole menu (⌥ / Alt+Enter), so their label says "Paste as".
    fn new(
        option: FormatOption,
        lang: Language,
        standalone: bool,
        last: Option<PasteFormat>,
    ) -> Self {
        use crate::i18n::clipboard_menu::Key;

        let key = match (option.format, standalone) {
            (PasteFormat::Markdown, false) => Key::FormatMarkdown,
            (PasteFormat::MarkdownLink, false) => Key::FormatMarkdownLink,
            (PasteFormat::CodeBlock, false) => Key::FormatCodeBlock,
            (PasteFormat::InlineCode, false) => Key::FormatInlineCode,
            (PasteFormat::RichText, false) => Key::FormatRichText,
            (PasteFormat::JsonPretty, false) => Key::FormatJsonPretty,
            (PasteFormat::JsonCompact, false) => Key::FormatJsonCompact,
            (PasteFormat::ColoredCode, false) => Key::FormatColoredCode,
            (PasteFormat::SqlFormatted, false) => Key::FormatSqlFormatted,
            (PasteFormat::XmlIndented, false) => Key::FormatXmlIndented,
            (PasteFormat::WithoutPrompts, false) => Key::FormatWithoutPrompts,
            (PasteFormat::CleanLink, false) => Key::FormatCleanLink,
            (PasteFormat::ImageText, false) => Key::FormatImageText,
            (PasteFormat::SingleLine, false) => Key::FormatSingleLine,
            (PasteFormat::CleanText, false) => Key::FormatCleanText,
            (PasteFormat::Uppercase, false) => Key::FormatUppercase,
            (PasteFormat::Lowercase, false) => Key::FormatLowercase,
            (PasteFormat::Capitalized, false) => Key::FormatCapitalized,
            (PasteFormat::Markdown, true) => Key::PasteAsMarkdown,
            (PasteFormat::MarkdownLink, true) => Key::PasteAsMarkdownLink,
            (PasteFormat::CodeBlock, true) => Key::PasteAsCodeBlock,
            (PasteFormat::InlineCode, true) => Key::PasteAsInlineCode,
            (PasteFormat::RichText, true) => Key::PasteAsRichText,
            (PasteFormat::JsonPretty, true) => Key::PasteAsJsonPretty,
            (PasteFormat::JsonCompact, true) => Key::PasteAsJsonCompact,
            (PasteFormat::ColoredCode, true) => Key::PasteAsColoredCode,
            (PasteFormat::SqlFormatted, true) => Key::PasteAsSqlFormatted,
            (PasteFormat::XmlIndented, true) => Key::PasteAsXmlIndented,
            (PasteFormat::WithoutPrompts, true) => Key::PasteAsWithoutPrompts,
            (PasteFormat::CleanLink, true) => Key::PasteAsCleanLink,
            (PasteFormat::ImageText, true) => Key::PasteAsImageText,
            (PasteFormat::SingleLine, true) => Key::PasteAsSingleLine,
            (PasteFormat::CleanText, true) => Key::PasteAsCleanText,
            (PasteFormat::Uppercase, true) => Key::PasteAsUppercase,
            (PasteFormat::Lowercase, true) => Key::PasteAsLowercase,
            (PasteFormat::Capitalized, true) => Key::PasteAsCapitalized,
        };
        let base = crate::i18n::clipboard_menu::label(lang, key);
        let label = match option.language {
            Some(language) => format!("{base} ({})", language.name),
            None => base.to_owned(),
        };

        Self {
            action: ClipboardMenuAction::for_format(option.format),
            label,
            is_last: last == Some(option.format),
        }
    }
}

/// Visual groups: a separator between groups; the order inside and between groups is the menu
/// order. Shared by both platforms.
pub(super) const ACTION_GROUPS: &[&[ClipboardMenuAction]] = &[
    &[
        ClipboardMenuAction::Paste,
        ClipboardMenuAction::PasteAsPlainText,
        ClipboardMenuAction::PasteAsPath,
        ClipboardMenuAction::PasteAs,
        ClipboardMenuAction::Copy,
        ClipboardMenuAction::CopyText,
        ClipboardMenuAction::SaveImage,
        ClipboardMenuAction::AddToPasteStack,
    ],
    &[
        ClipboardMenuAction::OpenLink,
        ClipboardMenuAction::OpenTicket,
        ClipboardMenuAction::SendEmail,
        ClipboardMenuAction::RevealInFinder,
        ClipboardMenuAction::RevealInExplorer,
        ClipboardMenuAction::ShowInHistory,
        ClipboardMenuAction::SendTo,
    ],
    &[
        ClipboardMenuAction::ToggleFavorite,
        ClipboardMenuAction::TogglePinned,
        ClipboardMenuAction::MoveToGroup,
        ClipboardMenuAction::EditText,
        ClipboardMenuAction::EditImage,
        ClipboardMenuAction::EditNote,
    ],
    &[ClipboardMenuAction::Delete],
];

/// A custom pinboard offered in the context menu; read live from the database by the command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClipboardMenuGroup {
    pub id: String,
    pub name: String,
}

/// Input of the frontend's "show context menu" command.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupClipboardItemMenuInput {
    pub item_id: String,
    pub available_actions: Vec<ClipboardMenuAction>,
    /// Pinboards the item already belongs to (checked in the "pinboards" submenu).
    #[serde(default)]
    pub current_group_ids: Vec<String>,
    pub is_favorite: bool,
    pub is_pinned: bool,
    pub has_note: bool,
    /// Opens only the "paste as" entries, as a menu of their own (⌥ / Alt+Enter).
    #[serde(default)]
    pub paste_as_only: bool,
    /// The multi-selection the item belongs to, in paste order: "paste as" converts them all.
    /// Empty for a single card.
    #[serde(default)]
    pub paste_as_ids: Vec<String>,
    /// Opened from the keyboard (Shift+F10 / the Menu key): where to show it instead of the
    /// cursor, and on Windows the first row starts highlighted.
    #[serde(default)]
    pub anchor: Option<MenuAnchor>,
}

/// A point in the clipboard window's viewport, in logical pixels (CSS px).
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct MenuAnchor {
    pub x: f64,
    pub y: f64,
}

/// Builds the full context for the menu: the command arguments and the pinboards read live.
#[derive(Clone)]
pub(super) struct ClipboardItemMenuRequest {
    pub item_id: String,
    pub available_actions: Vec<ClipboardMenuAction>,
    pub groups: Vec<ClipboardMenuGroup>,
    pub current_group_ids: Vec<String>,
    pub is_favorite: bool,
    pub is_pinned: bool,
    pub has_note: bool,
    pub anchor: Option<MenuAnchor>,
    /// Entries of the "paste as" submenu, in menu order; empty when nothing applies.
    pub paste_formats: Vec<PasteFormatEntry>,
    /// Show only [`Self::paste_formats`], as the whole menu.
    pub paste_as_only: bool,
    /// The "send to" submenu; its entry is in `available_actions` only when this is set.
    pub send: Option<SendMenu>,
}

/// Payload emitted to the frontend after a menu click. The Windows custom menu window sends the
/// same structure back to
/// the shelf, so `List.tsx` listens only once.
#[cfg(target_os = "macos")]
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MenuActionPayload {
    pub action: ClipboardMenuAction,
    pub item_id: String,
    pub group_id: Option<String>,
    /// The recipient picked in the "send to" submenu.
    pub device: Option<crate::lan::SendDevice>,
}

// ============================================================================
// macOS: native muda menu
// ============================================================================

#[cfg(target_os = "macos")]
mod native {
    use crate::core::sync::LockExt;
    use std::collections::HashSet;
    use std::sync::Mutex;

    use anyhow::Context;
    use tauri::menu::{
        CheckMenuItem, IsMenuItem, Menu, MenuBuilder, MenuItem, PredefinedMenuItem, Submenu,
    };
    use tauri::{AppHandle, Emitter, LogicalPosition, Manager, Wry};

    use crate::core::{AppError, Result};
    use crate::lan::{SendDevice, SendMenu};
    use crate::menu::send_to::{self, SendRow};
    use crate::settings::{Language, ShelfShortcuts};
    use crate::window::CLIPBOARD_WINDOW_LABEL;

    use super::{
        ClipboardItemMenuRequest, ClipboardMenuAction, ClipboardMenuGroup, MenuActionPayload,
        PasteFormatEntry, ACTION_GROUPS, CLIPBOARD_MENU_ACTION_EVENT,
    };

    /// Menu item id prefix; `on_menu_event` routes by prefix to this module, so ids never clash
    /// with the tray menu.
    const MENU_PREFIX: &str = "cim::";
    const MOVE_GROUP_PREFIX: &str = "cim::moveToGroup::";
    const SEND_TO_PREFIX: &str = "cim::sendTo::";

    impl ClipboardMenuAction {
        fn id(self) -> &'static str {
            match self {
                Self::Paste => "cim::paste",
                Self::PasteAsPlainText => "cim::pasteAsPlainText",
                Self::PasteAsPath => "cim::pasteAsPath",
                Self::PasteAs => "cim::pasteAs",
                Self::PasteAsMarkdown => "cim::pasteAsMarkdown",
                Self::PasteAsMarkdownLink => "cim::pasteAsMarkdownLink",
                Self::PasteAsCodeBlock => "cim::pasteAsCodeBlock",
                Self::PasteAsInlineCode => "cim::pasteAsInlineCode",
                Self::PasteAsRichText => "cim::pasteAsRichText",
                Self::PasteAsJsonPretty => "cim::pasteAsJsonPretty",
                Self::PasteAsJsonCompact => "cim::pasteAsJsonCompact",
                Self::PasteAsColoredCode => "cim::pasteAsColoredCode",
                Self::PasteAsSqlFormatted => "cim::pasteAsSqlFormatted",
                Self::PasteAsXmlIndented => "cim::pasteAsXmlIndented",
                Self::PasteAsWithoutPrompts => "cim::pasteAsWithoutPrompts",
                Self::PasteAsCleanLink => "cim::pasteAsCleanLink",
                Self::PasteAsImageText => "cim::pasteAsImageText",
                Self::PasteAsSingleLine => "cim::pasteAsSingleLine",
                Self::PasteAsCleanText => "cim::pasteAsCleanText",
                Self::PasteAsUppercase => "cim::pasteAsUppercase",
                Self::PasteAsLowercase => "cim::pasteAsLowercase",
                Self::PasteAsCapitalized => "cim::pasteAsCapitalized",
                Self::Copy => "cim::copy",
                Self::CopyText => "cim::copyText",
                Self::SaveImage => "cim::saveImage",
                Self::OpenLink => "cim::openLink",
                Self::OpenTicket => "cim::openTicket",
                Self::SendEmail => "cim::sendEmail",
                Self::RevealInFinder => "cim::revealInFinder",
                Self::RevealInExplorer => "cim::revealInExplorer",
                Self::ShowInHistory => "cim::showInHistory",
                Self::SendTo => "cim::sendTo",
                Self::AddDevice => "cim::addDevice",
                Self::ToggleFavorite => "cim::toggleFavorite",
                Self::TogglePinned => "cim::togglePinned",
                Self::MoveToGroup => "cim::moveToGroup",
                Self::EditText => "cim::editText",
                Self::EditImage => "cim::editImage",
                Self::EditNote => "cim::editNote",
                Self::AddToPasteStack => "cim::addToPasteStack",
                Self::Delete => "cim::delete",
            }
        }

        fn from_id(id: &str) -> Option<Self> {
            const ALL: &[ClipboardMenuAction] = &[
                ClipboardMenuAction::Paste,
                ClipboardMenuAction::PasteAsPlainText,
                ClipboardMenuAction::PasteAsPath,
                ClipboardMenuAction::PasteAsMarkdown,
                ClipboardMenuAction::PasteAsMarkdownLink,
                ClipboardMenuAction::PasteAsCodeBlock,
                ClipboardMenuAction::PasteAsInlineCode,
                ClipboardMenuAction::PasteAsRichText,
                ClipboardMenuAction::PasteAsJsonPretty,
                ClipboardMenuAction::PasteAsJsonCompact,
                ClipboardMenuAction::PasteAsColoredCode,
                ClipboardMenuAction::PasteAsSqlFormatted,
                ClipboardMenuAction::PasteAsXmlIndented,
                ClipboardMenuAction::PasteAsWithoutPrompts,
                ClipboardMenuAction::PasteAsCleanLink,
                ClipboardMenuAction::PasteAsImageText,
                ClipboardMenuAction::PasteAsSingleLine,
                ClipboardMenuAction::PasteAsCleanText,
                ClipboardMenuAction::PasteAsUppercase,
                ClipboardMenuAction::PasteAsLowercase,
                ClipboardMenuAction::PasteAsCapitalized,
                ClipboardMenuAction::Copy,
                ClipboardMenuAction::CopyText,
                ClipboardMenuAction::SaveImage,
                ClipboardMenuAction::OpenLink,
                ClipboardMenuAction::OpenTicket,
                ClipboardMenuAction::SendEmail,
                ClipboardMenuAction::RevealInFinder,
                ClipboardMenuAction::RevealInExplorer,
                ClipboardMenuAction::ShowInHistory,
                ClipboardMenuAction::SendTo,
                ClipboardMenuAction::AddDevice,
                ClipboardMenuAction::ToggleFavorite,
                ClipboardMenuAction::TogglePinned,
                ClipboardMenuAction::MoveToGroup,
                ClipboardMenuAction::EditText,
                ClipboardMenuAction::EditImage,
                ClipboardMenuAction::EditNote,
                ClipboardMenuAction::AddToPasteStack,
                ClipboardMenuAction::Delete,
            ];
            if id.starts_with(MOVE_GROUP_PREFIX) {
                return Some(ClipboardMenuAction::MoveToGroup);
            }
            if id.starts_with(SEND_TO_PREFIX) {
                return Some(ClipboardMenuAction::SendTo);
            }

            ALL.iter().copied().find(|a| a.id() == id)
        }
    }

    fn move_group_id(group_id: &str) -> String {
        format!("{MOVE_GROUP_PREFIX}{group_id}")
    }

    fn group_id_from_menu_id(menu_id: &str) -> Option<String> {
        menu_id.strip_prefix(MOVE_GROUP_PREFIX).map(str::to_owned)
    }

    fn send_to_id(device_id: &str) -> String {
        format!("{SEND_TO_PREFIX}{device_id}")
    }

    /// The device of a "send to" row, among those the open menu was built with.
    fn device_from_menu_id(menu_id: &str, send: Option<&SendMenu>) -> Option<SendDevice> {
        let id = menu_id.strip_prefix(SEND_TO_PREFIX)?;

        send?
            .devices
            .iter()
            .find(|device| device.id.as_str() == id)
            .cloned()
    }

    /// muda reads `&` as a mnemonic and drops it: a device name must show its own.
    fn escape_mnemonic(name: &str) -> String {
        name.replace('&', "&&")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn native_menu_ids_round_trip() {
            use ClipboardMenuAction::*;

            // Use an exhaustive match so a new variant must declare its expected dispatch.
            macro_rules! check_menu_ids {
                ($($action:ident),+ $(,)?) => {
                    for action in [PasteAs, $($action),+] {
                        let expected = match action {
                            // The Paste As submenu dispatches only its format items.
                            PasteAs => None,
                            $($action)|+ => Some(action),
                        };
                        assert_eq!(ClipboardMenuAction::from_id(action.id()), expected, "{action:?}");
                    }
                };
            }

            check_menu_ids! {
                Paste,
                PasteAsPlainText,
                PasteAsPath,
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
                Copy,
                CopyText,
                SaveImage,
                OpenLink,
                OpenTicket,
                SendEmail,
                RevealInFinder,
                RevealInExplorer,
                ShowInHistory,
                // The bare ID still decodes, while device rows include a device ID.
                SendTo,
                AddDevice,
                ToggleFavorite,
                TogglePinned,
                // The bare ID still decodes, while actual submenu entries include a group ID.
                MoveToGroup,
                EditText,
                EditImage,
                EditNote,
                AddToPasteStack,
                Delete,
            }
        }

        #[test]
        fn move_group_menu_ids_preserve_the_entire_group_id() {
            for group_id in ["work", "work::project"] {
                let id = move_group_id(group_id);
                assert_eq!(
                    ClipboardMenuAction::from_id(&id),
                    Some(ClipboardMenuAction::MoveToGroup)
                );
                assert_eq!(group_id_from_menu_id(&id).as_deref(), Some(group_id));
            }

            assert_eq!(
                group_id_from_menu_id(ClipboardMenuAction::MoveToGroup.id()),
                None
            );
        }

        #[test]
        fn device_rows_carry_back_the_device_of_the_open_menu() {
            let device = SendDevice::fixture("Mac & PC", true);
            let id = send_to_id(device.id.as_str());
            let menu = SendMenu {
                hint: None,
                devices: vec![device],
            };

            assert_eq!(
                ClipboardMenuAction::from_id(&id),
                Some(ClipboardMenuAction::SendTo)
            );
            let picked = device_from_menu_id(&id, Some(&menu)).unwrap();
            assert_eq!(picked.name.as_str(), "Mac & PC");
            assert!(device_from_menu_id(&id, None).is_none());
            assert!(device_from_menu_id(ClipboardMenuAction::SendTo.id(), Some(&menu)).is_none());
        }

        #[test]
        fn device_names_keep_their_ampersand() {
            assert_eq!(escape_mnemonic("Mac & PC"), "Mac && PC");
        }
    }

    /// The active menu + the id of the item it is shown for; the menu lives until the next popup
    /// replaces it,
    /// so there is no use-after-free while events are dispatched.
    #[derive(Default)]
    pub(super) struct ClipboardItemMenuState {
        current: Mutex<Option<Menu<Wry>>>,
        target_item_id: Mutex<Option<String>>,
        send: Mutex<Option<SendMenu>>,
    }

    pub(super) fn init(app: &AppHandle) {
        app.manage(ClipboardItemMenuState::default());
    }

    /// The command itself **returns at once**: building and showing the menu run async on the
    /// main thread.
    /// muda's `MenuItem::with_id` and `popup_menu` both need the main thread, and
    /// `popup_menu` does not return until the menu closes (modal).
    pub(super) fn popup(app: &AppHandle, request: ClipboardItemMenuRequest) -> Result<()> {
        let state = app.try_state::<ClipboardItemMenuState>().ok_or_else(|| {
            AppError::Other(anyhow::anyhow!("ClipboardItemMenuState not managed"))
        })?;
        *state.target_item_id.lock_or_recover() = Some(request.item_id.clone());
        *state.send.lock_or_recover() = request.send.clone();

        let window = app
            .get_webview_window(CLIPBOARD_WINDOW_LABEL)
            .ok_or_else(|| AppError::Other(anyhow::anyhow!("clipboard window missing")))?;

        let app_for_main = app.clone();
        let window_for_main = window.clone();
        let lang = crate::i18n::current_language(app);
        let shelf = crate::menu::shelf_shortcuts(app);
        window
            .run_on_main_thread(move || {
                let menu = match build_menu(&app_for_main, &request, lang, &shelf) {
                    Ok(m) => m,
                    Err(err) => {
                        log::warn!("build clipboard item menu failed: {err}");
                        return;
                    }
                };

                let state = app_for_main.state::<ClipboardItemMenuState>();
                {
                    let mut current = state.current.lock_or_recover();
                    *current = Some(menu);
                }

                let guard = state.current.lock_or_recover();
                let menu_ref = guard
                    .as_ref()
                    .expect("menu just stored above and lock is held");
                // Near the bottom of the screen the menu opens upwards instead of being cut. A
                // keyboard-opened menu goes at its card; AppKit keeps it on the screen.
                let position = match request.anchor {
                    Some(anchor) => Some(LogicalPosition::new(anchor.x, anchor.y)),
                    None => {
                        crate::menu::macos_placement::popup_position(&window_for_main, menu_ref)
                    }
                };
                let shown = match position {
                    Some(position) => window_for_main.popup_menu_at(menu_ref, position),
                    None => window_for_main.popup_menu(menu_ref),
                };
                if let Err(err) = shown {
                    log::warn!("popup clipboard item menu failed: {err}");
                }
            })
            .map_err(|err| {
                AppError::Other(anyhow::anyhow!(
                    "schedule popup_clipboard_item_menu on main thread failed: {err}"
                ))
            })
    }

    fn build_menu(
        app: &AppHandle,
        request: &ClipboardItemMenuRequest,
        lang: Language,
        shelf: &ShelfShortcuts,
    ) -> Result<Menu<Wry>> {
        if request.paste_as_only {
            let items = format_items(app, &request.paste_formats)?;
            let refs: Vec<&dyn IsMenuItem<Wry>> = items
                .iter()
                .map(|item| item as &dyn IsMenuItem<Wry>)
                .collect();

            return MenuBuilder::new(app)
                .items(&refs)
                .build()
                .context("build paste-as menu")
                .map_err(Into::into);
        }

        let mut active: HashSet<ClipboardMenuAction> =
            request.available_actions.iter().copied().collect();
        if !request.groups.is_empty() {
            active.insert(ClipboardMenuAction::MoveToGroup);
        }

        enum Entry {
            Item(MenuItem<Wry>),
            Submenu(Submenu<Wry>),
            Sep(PredefinedMenuItem<Wry>),
        }
        let mut entries: Vec<Entry> = Vec::new();
        let mut first_group = true;

        for group in ACTION_GROUPS {
            let group_items: Vec<ClipboardMenuAction> = group
                .iter()
                .copied()
                .filter(|a| active.contains(a))
                .collect();
            if group_items.is_empty() {
                continue;
            }

            if !first_group {
                let sep = PredefinedMenuItem::separator(app).context("build separator")?;
                entries.push(Entry::Sep(sep));
            }
            first_group = false;

            for action in group_items {
                if action == ClipboardMenuAction::MoveToGroup {
                    let submenu = build_group_submenu(
                        app,
                        &request.groups,
                        &request.current_group_ids,
                        action.label(
                            lang,
                            request.is_favorite,
                            request.is_pinned,
                            request.has_note,
                        ),
                    )?;
                    entries.push(Entry::Submenu(submenu));
                    continue;
                }

                if let (ClipboardMenuAction::SendTo, Some(send)) = (action, &request.send) {
                    let label = action.label(
                        lang,
                        request.is_favorite,
                        request.is_pinned,
                        request.has_note,
                    );
                    let submenu = build_send_submenu(app, &send_to::rows(send, lang), label)?;
                    entries.push(Entry::Submenu(submenu));
                    continue;
                }

                if action == ClipboardMenuAction::PasteAs {
                    let items = format_items(app, &request.paste_formats)?;
                    let refs: Vec<&dyn IsMenuItem<Wry>> = items
                        .iter()
                        .map(|item| item as &dyn IsMenuItem<Wry>)
                        .collect();
                    let label = action.label(
                        lang,
                        request.is_favorite,
                        request.is_pinned,
                        request.has_note,
                    );
                    let submenu = Submenu::with_items(app, label, true, &refs)
                        .context("build paste-as submenu")?;
                    entries.push(Entry::Submenu(submenu));
                    continue;
                }

                let item = MenuItem::with_id(
                    app,
                    action.id(),
                    action.label(
                        lang,
                        request.is_favorite,
                        request.is_pinned,
                        request.has_note,
                    ),
                    true,
                    action.accelerator(shelf).as_deref(),
                )
                .with_context(|| format!("build menu item {}", action.id()))?;
                entries.push(Entry::Item(item));
            }
        }

        let refs: Vec<&dyn IsMenuItem<Wry>> = entries
            .iter()
            .map(|e| match e {
                Entry::Item(i) => i as &dyn IsMenuItem<Wry>,
                Entry::Submenu(s) => s as &dyn IsMenuItem<Wry>,
                Entry::Sep(s) => s as &dyn IsMenuItem<Wry>,
            })
            .collect();

        let mut builder = MenuBuilder::new(app);
        for r in refs {
            builder = builder.item(r);
        }
        builder
            .build()
            .context("build clipboard item menu")
            .map_err(Into::into)
    }

    /// The "paste as" entries; the last format used this session carries the check mark (an
    /// NSMenu popped up by code cannot start with a row highlighted).
    fn format_items(
        app: &AppHandle,
        entries: &[PasteFormatEntry],
    ) -> Result<Vec<CheckMenuItem<Wry>>> {
        entries
            .iter()
            .map(|entry| {
                CheckMenuItem::with_id(
                    app,
                    entry.action.id(),
                    entry.label.as_str(),
                    true,
                    entry.is_last,
                    None::<&str>,
                )
                .with_context(|| format!("build menu item {}", entry.action.id()))
                .map_err(Into::into)
            })
            .collect()
    }

    fn build_group_submenu(
        app: &AppHandle,
        groups: &[ClipboardMenuGroup],
        current_group_ids: &[String],
        label: &str,
    ) -> Result<Submenu<Wry>> {
        let items = groups
            .iter()
            .map(|group| {
                let checked = current_group_ids.contains(&group.id);

                CheckMenuItem::with_id(
                    app,
                    move_group_id(&group.id),
                    group.name.as_str(),
                    true,
                    checked,
                    None::<&str>,
                )
                .with_context(|| format!("build move group menu item {}", group.id))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        let refs: Vec<&dyn IsMenuItem<Wry>> = items
            .iter()
            .map(|item| item as &dyn IsMenuItem<Wry>)
            .collect();

        Submenu::with_items(app, label, true, &refs)
            .context("build move group submenu")
            .map_err(Into::into)
    }

    fn build_send_submenu(app: &AppHandle, rows: &[SendRow], label: &str) -> Result<Submenu<Wry>> {
        let submenu = Submenu::new(app, label, true).context("build send submenu")?;
        for row in rows {
            let item = match row {
                SendRow::Separator => {
                    let separator =
                        PredefinedMenuItem::separator(app).context("build separator")?;
                    submenu.append(&separator).context("append separator")?;
                    continue;
                }
                SendRow::Hint(text) | SendRow::NoDevices(text) => {
                    MenuItem::new(app, *text, false, None::<&str>)
                }
                SendRow::Device {
                    id,
                    name,
                    offline,
                    enabled,
                } => {
                    let name = escape_mnemonic(name);
                    let text = match offline {
                        Some(suffix) => format!("{name} {suffix}"),
                        None => name,
                    };
                    MenuItem::with_id(app, send_to_id(id), text, *enabled, None::<&str>)
                }
                SendRow::AddDevice(text) => MenuItem::with_id(
                    app,
                    ClipboardMenuAction::AddDevice.id(),
                    *text,
                    true,
                    None::<&str>,
                ),
            }
            .context("build send menu item")?;
            submenu.append(&item).context("append send menu item")?;
        }

        Ok(submenu)
    }

    pub(super) fn handle_event(app: &AppHandle, menu_id: &str) {
        if !menu_id.starts_with(MENU_PREFIX) {
            return;
        }
        let Some(action) = ClipboardMenuAction::from_id(menu_id) else {
            log::warn!("unknown clipboard menu id: {menu_id}");
            return;
        };

        let Some(state) = app.try_state::<ClipboardItemMenuState>() else {
            log::warn!("ClipboardItemMenuState missing on menu event");
            return;
        };

        let item_id = state.target_item_id.lock_or_recover().clone();
        let Some(item_id) = item_id else {
            log::warn!("no target item id recorded for menu action {menu_id}");
            return;
        };

        let payload = MenuActionPayload {
            action,
            item_id,
            group_id: group_id_from_menu_id(menu_id),
            device: device_from_menu_id(menu_id, state.send.lock_or_recover().as_ref()),
        };
        let Some(main) = app.get_webview_window(CLIPBOARD_WINDOW_LABEL) else {
            log::warn!("clipboard window missing on clipboard menu dispatch");
            return;
        };
        if let Err(err) = main.emit(CLIPBOARD_MENU_ACTION_EVENT, payload) {
            log::warn!("emit {CLIPBOARD_MENU_ACTION_EVENT} failed: {err}");
        }
    }
}

// ============================================================================
// Entry points for both platforms
// ============================================================================

/// Called in setup: macOS registers the muda menu state; Windows creates its window in
/// [`super::context_window::init`],
/// so this is a no-op there.
#[cfg_attr(
    not(target_os = "macos"),
    allow(unused_variables, reason = "the arguments are used only on macOS")
)]
pub fn init(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    native::init(app);
}

/// Shows the item context menu at the cursor. `available_actions` / `is_favorite` come from
/// the frontend (from `ClipboardItem.availableActions` and the current state fields).
#[tauri::command]
pub async fn popup_clipboard_item_menu(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    lan: State<'_, LanService>,
    input: PopupClipboardItemMenuInput,
) -> Result<()> {
    let pool = db.pool().await;
    let wants_formats = input.paste_as_only
        || input
            .available_actions
            .contains(&ClipboardMenuAction::PasteAs);
    let paste_formats = if wants_formats {
        let lang = crate::i18n::current_language(&app);
        let ids = if input.paste_as_ids.is_empty() {
            std::slice::from_ref(&input.item_id)
        } else {
            input.paste_as_ids.as_slice()
        };
        paste_format_entries(&pool, ids, lang, input.paste_as_only).await?
    } else {
        Vec::new()
    };
    let mut available_actions = input.available_actions;
    if input.paste_as_ids.len() > 1 {
        available_actions.retain(|action| *action != ClipboardMenuAction::ShowInHistory);
    }
    if paste_formats.is_empty() {
        if input.paste_as_only {
            return Ok(());
        }
        available_actions.retain(|action| *action != ClipboardMenuAction::PasteAs);
    }
    let single_card = !input.paste_as_only && input.paste_as_ids.len() <= 1;
    let send = if single_card {
        lan.send_menu(&input.item_id).await
    } else {
        None
    };
    if send.is_some() {
        available_actions.push(ClipboardMenuAction::SendTo);
    }

    let groups = crate::db::groups::list_groups(&pool)
        .await?
        .into_iter()
        .filter(|group| !group.is_hidden)
        .map(|group| ClipboardMenuGroup {
            id: group.id,
            name: group.name,
        })
        .collect::<Vec<_>>();
    let request = ClipboardItemMenuRequest {
        item_id: input.item_id,
        available_actions,
        groups,
        current_group_ids: input.current_group_ids,
        is_favorite: input.is_favorite,
        is_pinned: input.is_pinned,
        has_note: input.has_note,
        // A broken point (NaN from a detached card) falls back to the cursor.
        anchor: input
            .anchor
            .filter(|anchor| anchor.x.is_finite() && anchor.y.is_finite()),
        paste_formats,
        paste_as_only: input.paste_as_only,
        send,
    };

    #[cfg(target_os = "macos")]
    {
        native::popup(&app, request)
    }

    #[cfg(target_os = "windows")]
    {
        super::context_window::show_for_clipboard_item(&app, &request)
    }
}

/// The "paste as" entries for one item or a multi-selection, read from the database so the code
/// block can name the language of the full text (the list only holds a summary).
async fn paste_format_entries(
    pool: &sqlx::SqlitePool,
    ids: &[String],
    lang: Language,
    standalone: bool,
) -> Result<Vec<PasteFormatEntry>> {
    let last = transform::last_format();

    Ok(format_options(pool, ids)
        .await?
        .into_iter()
        .map(|option| PasteFormatEntry::new(option, lang, standalone, last))
        .collect())
}

/// The forms that change something for `ids`, in menu order.
async fn format_options(pool: &sqlx::SqlitePool, ids: &[String]) -> Result<Vec<FormatOption>> {
    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = crate::db::items::find_item_by_id(pool, id).await? {
            items.push(item);
        }
    }

    // Up to 2 MB of text is checked for every form: too long for an async worker.
    tauri::async_runtime::spawn_blocking(move || transform::options_for(&items))
        .await
        .map_err(|err| AppError::Other(anyhow::anyhow!("paste as formats task: {err}")))
}

/// A "paste as" form a card can turn to. Matches the frontend's `PasteFormatChoice`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteFormatChoice {
    pub format: PasteFormat,
    /// Same text as the menu's submenu, in the app language.
    pub label: String,
    /// The format pasted with last in this session: the card turns to it first.
    pub is_last: bool,
}

/// The "paste as" forms of one item, for the card that turns to show them (⌥ / Alt+Enter).
#[tauri::command]
pub async fn list_clipboard_item_formats(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<Vec<PasteFormatChoice>> {
    let pool = db.pool().await;
    let lang = crate::i18n::current_language(&app);
    let last = transform::last_format();

    Ok(format_options(&pool, std::slice::from_ref(&id))
        .await?
        .into_iter()
        .map(|option| {
            let PasteFormatEntry { label, is_last, .. } =
                PasteFormatEntry::new(option, lang, false, last);
            PasteFormatChoice {
                format: option.format,
                label,
                is_last,
            }
        })
        .collect())
}

/// Global menu event dispatch (registered on `on_menu_event`). Windows does not go through here.
#[cfg_attr(
    not(target_os = "macos"),
    allow(unused_variables, reason = "the arguments are used only on macOS")
)]
pub fn handle_menu_event(app: &AppHandle, menu_id: &str) {
    #[cfg(target_os = "macos")]
    native::handle_event(app, menu_id);
}
