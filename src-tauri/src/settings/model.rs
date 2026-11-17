//! Settings data model.
//!
//! Every field is `#[serde(default)]`: a missing field falls back to `Default`, so new fields
//! never break older settings files.

use serde::{Deserialize, Serialize};

use crate::db::models::ClipboardItemSort;

pub const WINDOW_OPEN_SELECTION_PRESERVE: &str = "preserve";
pub const WINDOW_OPEN_SELECTION_ALL: &str = "all";
pub const WINDOW_OPEN_GROUP_PREFIX: &str = "group:";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub general: General,
    pub appearance: Appearance,
    pub shortcuts: Shortcuts,
    pub clipboard: Clipboard,
    pub onboarding: Onboarding,
    pub update: Update,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct General {
    pub auto_start: bool,
    /// Windows: persist the user's intent to run Plico with administrator privileges.
    pub run_as_admin: bool,
    /// macOS menu bar / Windows notification area icon.
    pub tray_icon: bool,
    /// macOS Dock / Windows taskbar icon.
    pub dock_icon: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            auto_start: false,
            run_as_admin: false,
            tray_icon: true,
            dock_icon: false,
        }
    }
}

/// First-launch onboarding state. Each setting keeps its own value; this only records the
/// onboarding progress.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Onboarding {
    pub completed: bool,
    pub last_step: u32,
    pub legacy_import: OnboardingLegacyImport,
    /// Set once the starter pinboard has been offered; it is not recreated after the user deletes it.
    pub default_pinboard_created: bool,
}

/// Light record of the old-data import; the actual history import is done by the onboarding
/// import flow.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct OnboardingLegacyImport {
    pub checked: bool,
    pub imported: bool,
    pub import_types: Vec<OnboardingLegacyImportType>,
    pub imported_at: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingLegacyImportType {
    Normal,
    Favorite,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Appearance {
    pub theme: Theme,
    pub language: Language,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            language: Language::ItIT,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Language {
    #[serde(rename = "zh-CN")]
    ZhCN,
    #[serde(rename = "en-US")]
    EnUS,
    #[default]
    #[serde(rename = "it-IT")]
    ItIT,
}

impl Language {
    /// Maps a system locale (`zh_CN.UTF-8` / `en-US` / `it-IT` / `ja-JP`, ...) to a supported
    /// language:
    /// any zh-* becomes zh-CN, any it-* it-IT, everything else en-US.
    pub fn from_system_locale(tag: &str) -> Self {
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("zh") {
            Self::ZhCN
        } else if lower.starts_with("it") {
            Self::ItIT
        } else {
            Self::EnUS
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Shortcuts {
    /// Global: open the shelf.
    pub open_clipboard: String,
    /// Global: open the Preferences window.
    pub open_preference: String,
    /// Windows only: Win+V opens the shelf instead of the system clipboard history. Off by default.
    pub win_v: bool,
    /// Global: start / end a Paste Stack.
    pub paste_stack: String,
    /// Global, registered only while a Paste Stack runs: paste its next item.
    pub paste_stack_next: String,
    /// The keys of the shelf's own ⌘ / Ctrl actions.
    pub shelf: ShelfShortcuts,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            // Paste-like: Option+Shift+V / Alt+Shift+V (V as in paste). Only new installs get it; a saved value is kept.
            open_clipboard: "Alt+Shift+V".into(),
            open_preference: "Alt+X".into(),
            win_v: false,
            // C as in collect, N as in next; same modifiers as the shelf shortcut.
            paste_stack: "Alt+Shift+C".into(),
            paste_stack_next: "Alt+Shift+N".into(),
            shelf: ShelfShortcuts::default(),
        }
    }
}

/// The letter of each editable ⌘ / Ctrl action of the clipboard window (shelf and vertical list).
/// A value is one uppercase letter A–Z, or empty for no key; the modifier is always ⌘ on macOS and
/// Ctrl on Windows. Field names are the shortcut ids of `src/constants/clipboardShortcuts.ts`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ShelfShortcuts {
    pub open_selected: String,
    pub edit_selected: String,
    pub note_selected: String,
    pub favorite_selected: String,
    pub pin_selected: String,
    pub toggle_range: String,
    pub create_group: String,
    pub pin_window: String,
}

impl Default for ShelfShortcuts {
    fn default() -> Self {
        Self {
            open_selected: "O".into(),
            edit_selected: "E".into(),
            note_selected: "M".into(),
            favorite_selected: "D".into(),
            pin_selected: "T".into(),
            toggle_range: "Q".into(),
            create_group: "N".into(),
            pin_window: "P".into(),
        }
    }
}

/// Letters the clipboard window keeps for itself or for text editing in its search box
/// (copy, undo delete, search, cheat sheet, select all, paste, cut): never assignable.
/// Matches `RESERVED_SHELF_LETTERS` in `src/constants/clipboardShortcuts.ts`.
pub const RESERVED_SHELF_LETTERS: &[char] = &['A', 'C', 'F', 'K', 'V', 'X', 'Z'];

impl ShelfShortcuts {
    /// The fields with their shortcut ids, in Preferences order.
    pub fn entries(&self) -> [(&'static str, &str); 8] {
        [
            ("openSelected", &self.open_selected),
            ("editSelected", &self.edit_selected),
            ("noteSelected", &self.note_selected),
            ("favoriteSelected", &self.favorite_selected),
            ("pinSelected", &self.pin_selected),
            ("toggleRange", &self.toggle_range),
            ("createGroup", &self.create_group),
            ("pinWindow", &self.pin_window),
        ]
    }

    fn fields_mut(&mut self) -> [&mut String; 8] {
        [
            &mut self.open_selected,
            &mut self.edit_selected,
            &mut self.note_selected,
            &mut self.favorite_selected,
            &mut self.pin_selected,
            &mut self.toggle_range,
            &mut self.create_group,
            &mut self.pin_window,
        ]
    }

    /// Upper-cases every key, so a hand-edited "e" means E.
    pub fn normalize(&mut self) {
        for value in self.fields_mut() {
            *value = value.trim().to_ascii_uppercase();
        }
    }

    /// The first problem of the current keys: a value that is not one letter, a reserved letter,
    /// or a letter used twice. Expects [`Self::normalize`] first.
    pub fn problem(&self) -> Option<ShelfShortcutProblem> {
        let mut seen: Vec<char> = Vec::new();
        for (_, value) in self.entries() {
            if value.is_empty() {
                continue;
            }
            let Some(letter) = single_letter(value) else {
                return Some(ShelfShortcutProblem::Invalid);
            };
            if RESERVED_SHELF_LETTERS.contains(&letter) {
                return Some(ShelfShortcutProblem::Reserved);
            }
            if seen.contains(&letter) {
                return Some(ShelfShortcutProblem::Taken);
            }
            seen.push(letter);
        }
        None
    }

    /// Replaces each bad key (not one letter, reserved, or a letter an earlier action already has)
    /// with its default when that default is free, else with no key; for hand-edited files and
    /// old backups, so the shelf never starts with a broken map. Valid keys are kept first, so a
    /// fallback never takes a letter the user gave another action. Returns the ids changed.
    pub fn repair(&mut self) -> Vec<&'static str> {
        self.normalize();
        let ids = self.entries().map(|(id, _)| id);
        let defaults = Self::default();
        let default_letters = defaults.entries().map(|(_, value)| single_letter(value));

        let mut seen: Vec<char> = Vec::new();
        let mut bad: Vec<usize> = Vec::new();
        for (index, value) in self.fields_mut().into_iter().enumerate() {
            if value.is_empty() {
                continue;
            }
            match single_letter(value)
                .filter(|letter| !RESERVED_SHELF_LETTERS.contains(letter) && !seen.contains(letter))
            {
                Some(letter) => seen.push(letter),
                None => bad.push(index),
            }
        }

        let fields = self.fields_mut();
        for &index in &bad {
            match default_letters[index].filter(|letter| !seen.contains(letter)) {
                Some(letter) => {
                    seen.push(letter);
                    *fields[index] = letter.to_string();
                }
                None => fields[index].clear(),
            }
        }

        bad.into_iter().map(|index| ids[index]).collect()
    }

    /// The assigned letters as a bit mask, bit n = letter 'A' + n; read by the Windows keyboard
    /// hook to forward exactly these Ctrl+letters to the shelf.
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub fn letter_mask(&self) -> u32 {
        self.entries()
            .iter()
            .filter_map(|(_, value)| single_letter(value))
            .fold(0, |mask, letter| mask | (1 << (letter as u32 - 'A' as u32)))
    }
}

/// Why a set of shelf keys is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShelfShortcutProblem {
    Invalid,
    Reserved,
    Taken,
}

fn single_letter(value: &str) -> Option<char> {
    let mut chars = value.chars();
    let letter = chars.next()?;
    if chars.next().is_some() || !letter.is_ascii_uppercase() {
        return None;
    }
    Some(letter)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Clipboard {
    pub capture: Capture,
    pub content: Content,
    pub display: Display,
    pub sensitive: Sensitive,
    pub history: History,
    pub search: Search,
    pub window: Window,
    pub preview: Preview,
    pub feedback: Feedback,
    pub filters: Filters,
    pub link_preview: LinkPreview,
    pub ocr: Ocr,
}

/// Capture switches per content type. A type turned off is not stored by the watcher or a manual
/// read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Capture {
    pub text: bool,
    pub html: bool,
    pub rtf: bool,
    pub image: bool,
    pub files: bool,
    /// Largest text to store, in MB. `0` = no limit.
    pub max_text_mb: u32,
    /// Largest image to store, in MB. `0` = no limit.
    pub max_image_mb: u32,
    /// Capture priority when the clipboard offers several forms at once.
    pub order: Vec<CaptureKind>,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            text: true,
            html: true,
            rtf: true,
            image: true,
            files: true,
            max_text_mb: 4,
            max_image_mb: 100,
            order: CaptureKind::default_order(),
        }
    }
}

impl Capture {
    /// Largest text to store in bytes; `None` means no limit.
    pub fn max_text_bytes(&self) -> Option<u64> {
        mb_to_bytes(self.max_text_mb)
    }

    /// Largest image to store in bytes; `None` means no limit.
    pub fn max_image_bytes(&self) -> Option<u64> {
        mb_to_bytes(self.max_image_mb)
    }

    /// The capture order with duplicates removed and missing kinds added, so a hand-edited
    /// settings file with duplicates cannot break reading.
    pub fn ordered_kinds(&self) -> Vec<CaptureKind> {
        let mut order = Vec::new();
        for kind in self
            .order
            .iter()
            .copied()
            .chain(CaptureKind::default_order())
        {
            if !order.contains(&kind) {
                order.push(kind);
            }
        }

        order
    }

    /// Whether a capture kind is on.
    pub fn is_enabled(&self, kind: CaptureKind) -> bool {
        match kind {
            CaptureKind::Text => self.text,
            CaptureKind::Html => self.html,
            CaptureKind::Rtf => self.rtf,
            CaptureKind::Image => self.image,
            CaptureKind::Files => self.files,
        }
    }
}

/// Turns the user's MB value into a byte limit; `0` means no limit.
fn mb_to_bytes(mb: u32) -> Option<u64> {
    if mb == 0 {
        return None;
    }

    Some(u64::from(mb) * 1024 * 1024)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CaptureKind {
    Files,
    Image,
    Html,
    Rtf,
    Text,
}

impl CaptureKind {
    /// The default order keeps the old hard-coded meaning: files > image > HTML > RTF > plain
    /// text.
    pub fn default_order() -> Vec<Self> {
        vec![Self::Files, Self::Image, Self::Html, Self::Rtf, Self::Text]
    }
}

/// Privacy settings. For content matching the rules, storing and masking are set separately.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Sensitive {
    /// Whether high-confidence keys / tokens are saved to the history.
    pub collect_secrets: bool,
    /// Whether saved sensitive content is masked in the list and the preview.
    pub redact_secrets: bool,
    /// Skip copies that password managers mark as "do not record" (Windows clipboard markers).
    pub ignore_concealed: bool,
}

impl Default for Sensitive {
    fn default() -> Self {
        Self {
            collect_secrets: true,
            redact_secrets: true,
            ignore_concealed: true,
        }
    }
}

/// App filter rules.
/// When the copy comes from an app in `excluded_app_ids`, it is not stored.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Filters {
    pub excluded_app_ids: Vec<String>,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            excluded_app_ids: default_excluded_app_ids(),
        }
    }
}

fn default_excluded_app_ids() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        // System password / key tools: what users copy there is almost always a credential, so
        // not stored by default.
        // - com.apple.keychainaccess: Keychain Access
        // - com.apple.Passwords: the Passwords app (macOS 15+)
        vec![
            "com.apple.keychainaccess".to_owned(),
            "com.apple.Passwords".to_owned(),
        ]
    }
    #[cfg(target_os = "windows")]
    {
        // Windows has no built-in password app (Credential Manager is a Control Panel item and
        // never a copy source).
        // Third-party password managers (1Password / Bitwarden / KeePass, ...) vary per user and
        // are left to the UI.
        Vec::new()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Vec::new()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn macos_defaults_keep_sensitive_system_apps_excluded() {
        let ids = default_excluded_app_ids();

        assert!(ids.contains(&"com.apple.keychainaccess".to_owned()));
        assert!(ids.contains(&"com.apple.Passwords".to_owned()));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Content {
    /// Auto-paste behavior when an item is clicked.
    pub auto_paste: AutoPaste,
    /// What a middle click on an item does.
    pub middle_click: MiddleClickAction,
    /// Remove formatting when copying (writing back to the clipboard).
    pub copy_plain: bool,
    /// Hide the shelf after copying from history.
    pub copy_then_hide_window: bool,
    /// Remove formatting when pasting.
    pub paste_plain: bool,
    /// Pasting a files item writes the path text instead of the files.
    pub paste_files_as_path: bool,
    /// On hover, show the original content (the HTML/RTF source before rendering).
    pub show_original_preview: bool,
    /// Ask before deleting ordinary items; favorites / pinned items have their own switches.
    pub delete_confirm: bool,
    /// Whether favorites can be deleted; when off they show no delete action.
    pub delete_favorite_items: bool,
    /// Ask before deleting favorites.
    pub delete_favorite_confirm: bool,
    /// Whether pinned items can be deleted; when off they show no delete action.
    pub delete_pinned_items: bool,
    /// Ask before deleting pinned items.
    pub delete_pinned_confirm: bool,
    /// When on, favorites can only be deleted in the Favorites view; ordinary items are unaffected.
    pub delete_favorite_items_only_in_favorite_group: bool,
    pub auto_favorite: bool,
    /// Whether copying / pasting from history refreshes the use count and `updated_at`.
    pub update_on_reuse: bool,
    /// Default history order, same literals as `ClipboardItemQuery.sort`.
    pub sort: ClipboardItemSort,
    /// Hover action buttons of list items (only the enabled ones, ordered by
    /// `item_action_order`).
    pub item_actions: Vec<ItemAction>,
    /// Full order of the hover action buttons, disabled ones too, so the Preferences dialog
    /// restores positions next time.
    pub item_action_order: Vec<ItemAction>,
}

impl Default for Content {
    fn default() -> Self {
        Self {
            auto_paste: AutoPaste::DoubleClickPaste,
            middle_click: MiddleClickAction::Disabled,
            copy_plain: false,
            copy_then_hide_window: false,
            paste_plain: false,
            paste_files_as_path: false,
            show_original_preview: true,
            // Paste-like, for new installs (saved values are kept): delete at once, Ctrl+Z undoes it.
            delete_confirm: false,
            delete_favorite_items: false,
            delete_favorite_confirm: true,
            delete_pinned_items: false,
            delete_pinned_confirm: true,
            delete_favorite_items_only_in_favorite_group: true,
            auto_favorite: false,
            // Paste-like, for new installs: a pasted item moves back to the front of the history.
            update_on_reuse: true,
            sort: ClipboardItemSort::UpdatedAt,
            item_actions: vec![
                ItemAction::Copy,
                ItemAction::Star,
                ItemAction::PinItem,
                ItemAction::Delete,
            ],
            item_action_order: vec![
                ItemAction::Paste,
                ItemAction::PastePlain,
                ItemAction::PastePath,
                ItemAction::Copy,
                ItemAction::CopyPlain,
                ItemAction::OpenLink,
                ItemAction::SendEmail,
                ItemAction::Reveal,
                ItemAction::Note,
                ItemAction::Star,
                ItemAction::PinItem,
                ItemAction::Delete,
            ],
        }
    }
}

/// Display limits per content type in the history list.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Display {
    /// Most lines of a text summary.
    pub text_max_lines: u8,
    /// Image thumbnail height, in px.
    pub image_max_height: u16,
    /// Most file entries returned and shown.
    pub file_max_count: u8,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            text_max_lines: 3,
            image_max_height: 64,
            file_max_count: 3,
        }
    }
}

impl Display {
    /// The file entry limit of the main list, clamped to what the UI supports to bound IPC and
    /// icon extraction.
    pub fn file_entry_limit(self) -> usize {
        usize::from(self.file_max_count.clamp(1, 5))
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AutoPaste {
    /// A click only selects, no action.
    Disabled,
    SingleClickPaste,
    #[default]
    DoubleClickPaste,
    SingleClickCopy,
    DoubleClickCopy,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MiddleClickAction {
    /// A middle click only selects, no action.
    #[default]
    Disabled,
    SingleClickPaste,
    SingleClickPastePlain,
    SingleClickCopy,
    SingleClickCopyPlain,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ItemAction {
    Paste,
    PastePlain,
    PastePath,
    Copy,
    CopyPlain,
    OpenLink,
    SendEmail,
    Reveal,
    Note,
    Star,
    PinItem,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Preview {
    pub hover_enabled: bool,
    pub hover_delay_ms: PreviewHoverDelayMs,
    pub space_enabled: bool,
}

impl Default for Preview {
    fn default() -> Self {
        Self {
            hover_enabled: false,
            hover_delay_ms: PreviewHoverDelayMs::Ms500,
            space_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PreviewHoverDelayMs {
    Ms300,
    #[default]
    Ms500,
    Ms1000,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct History {
    pub retention: Retention,
    /// Most items kept. `0` = no limit.
    pub max_count: u32,
    /// Cleanup interval (hours). `0` = no periodic cleanup, but it still runs once at startup.
    pub cleanup_interval_hours: u32,
}

/// How long history is kept. `value` is ignored when `unit = Forever`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Retention {
    pub value: u32,
    pub unit: RetentionUnit,
}

impl Default for Retention {
    fn default() -> Self {
        Self {
            value: 0,
            unit: RetentionUnit::Forever,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RetentionUnit {
    Hours,
    Days,
    Weeks,
    Months,
    #[default]
    Forever,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Search {
    /// Focus the search box each time the shelf shows.
    pub default_focus: bool,
    /// Clear the search keyword when the shelf hides.
    pub clear_on_hide: bool,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            default_focus: false,
            clear_on_hide: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Window {
    pub position: WindowPosition,
    /// Scroll the history back to the start when the shelf opens.
    pub scroll_to_top_on_open: bool,
    /// View to select when the shelf opens; `Preserve` keeps the last one.
    pub select_range_on_open: WindowOpenRangeSelection,
    /// Category to select when the shelf opens; `Preserve` keeps the last one.
    pub select_category_on_open: WindowOpenCategorySelection,
    /// Pinboard to select when the shelf opens: preserve / all / group:<id>.
    pub select_group_on_open: String,
    /// Lightweight hidden windows: the shelf goes dormant when hidden, other windows release
    /// their WebView when idle.
    pub lightweight_mode: bool,
    /// Idle seconds after which a hidden non-shelf window releases its WebView.
    pub idle_destroy_seconds: u32,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            position: WindowPosition::Bottom,
            scroll_to_top_on_open: true,
            select_range_on_open: WindowOpenRangeSelection::Preserve,
            select_category_on_open: WindowOpenCategorySelection::Preserve,
            select_group_on_open: WINDOW_OPEN_SELECTION_PRESERVE.to_owned(),
            lightweight_mode: true,
            idle_destroy_seconds: 60,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum WindowOpenRangeSelection {
    #[default]
    Preserve,
    All,
    Favorite,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum WindowOpenCategorySelection {
    #[default]
    Preserve,
    All,
    Text,
    Image,
    Files,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum WindowPosition {
    Remember,
    FollowCursor,
    Center,
    /// Paste-style shelf: full width of the cursor monitor work area, docked to the bottom edge.
    #[default]
    Bottom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Feedback {
    pub copy_sound: bool,
}

/// Rich previews of copied links. Fetching contacts the site, so it can be turned off; local and
/// private addresses and sensitive items are never fetched.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct LinkPreview {
    pub enabled: bool,
}

impl Default for LinkPreview {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Text recognition in copied images, on the device (macOS Vision / Windows.Media.Ocr). Turning
/// it off stops new recognition; text already found stays searchable.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Ocr {
    pub enabled: bool,
}

impl Default for Ocr {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Paste-like: a short sound on copy, on for new installs; a saved `false` is kept.
impl Default for Feedback {
    fn default() -> Self {
        Self { copy_sound: true }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct Update {
    pub auto_check: bool,
    pub frequency: UpdateFrequency,
    pub include_beta: bool,
    pub include_nightly: bool,
    pub last_checked_at: Option<String>,
    pub skipped_version: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum UpdateFrequency {
    #[default]
    Daily,
    Weekly,
    Monthly,
}
