use std::marker::PhantomData;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteTypeInfo, SqliteValueRef};
use sqlx::{Decode, FromRow, Sqlite, Type, ValueRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum ClipboardKind {
    Text,
    Image,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum ClipboardSubKind {
    Rtf,
    Html,
    Url,
    Email,
    Color,
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Windows,
}

impl Platform {
    /// The platform this build runs on.
    pub fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Platform::Macos
        }
        #[cfg(target_os = "windows")]
        {
            Platform::Windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            compile_error!("Plico only supports macOS and Windows")
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub kind: ClipboardKind,
    pub sub_kind: Option<ClipboardSubKind>,
    pub group_id: Option<String>,
    /// Source app id at copy time (macOS = bundle id, Windows = executable absolute path);
    /// `None` when the watcher / command could not get the frontmost app. References
    /// `clipboard_apps(id)`;
    /// deleting the app sets it to NULL, items are not deleted with it.
    pub source_app_id: Option<String>,
    /// Originating LAN device, independent of the current list of trusted peers.
    #[sqlx(try_from = "SourceDeviceId")]
    pub source_device_id: Option<String>,
    /// Display name of the device at the time this card was received.
    #[sqlx(try_from = "SourceDeviceName")]
    pub source_device_name: Option<String>,
    pub content: String,
    /// Dedup fingerprint: `blake3(kind:content)`, computed by `db::items::content_hash` and
    /// compared before insert.
    pub content_hash: String,
    pub search_text: Option<String>,
    /// Plain-text summary for the list (at most 512 characters). HTML/RTF also store only cut
    /// plain text
    /// (from the plain text the OS provides; rich text is not parsed); `None` for Image/Files.
    /// The full content stays in `content`, read for preview / writeback.
    pub summary: Option<String>,
    /// Files only: the kind of each path in a compact form, e.g. "d,f,f" = [dir, file, file].
    /// d=directory, f=file. Keeps the right icon after the files are deleted.
    pub file_types: Option<String>,
    pub size: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub use_count: i64,
    pub is_favorite: bool,
    pub is_pinned: bool,
    /// The item matched a sensitive-content rule and was stored; whether it is masked depends on
    /// the current setting.
    pub is_sensitive: bool,
    pub platform: Platform,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,

    /// Source app name. Only filled by the list query's LEFT JOIN on `clipboard_apps`;
    /// the single `SELECT_ITEM` path and `INSERT` neither read nor write it; `#[sqlx(default)]`
    /// makes it `None` when the column is missing.
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_app_name: Option<String>,
    /// Comma-separated ids of the pinboards this item belongs to (`clipboard_item_groups`).
    /// Filled by the SELECTs, never written; `None` = no pinboard.
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_ids: Option<String>,
    /// Source app icon file name (`<hash>.png`). Filled by the list query like
    /// [`source_app_name`];
    /// the commands resolve it to an absolute path in [`source_app_icon_path`].
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_app_icon_file: Option<String>,
    /// Absolute path of `icon_file`, resolved by the commands with `AppIconStore`;
    /// the frontend can `convertFileSrc` it. Not from SQL, filled in afterwards.
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_app_icon_path: Option<String>,
    /// Thumbnail absolute path of an image item; the commands make sure the thumbnail exists and
    /// fill it in,
    /// so the frontend can `convertFileSrc` it without one image command per item.
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_thumbnail_path: Option<String>,
    /// The preprocessed file entries of a files item, cut to the configured count by the commands.
    /// The frontend's `FilesCard` maps them directly, without parsing `content` / `file_types`.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_entries: Option<Vec<FileEntry>>,
    /// How a files card renders: one image file uses `ImagePreview`, anything else `List`.
    /// Computed by the commands together with `file_entries`, so the frontend does not decide.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files_preview_kind: Option<FilesPreviewKind>,
    /// Context-menu actions available for this item (by kind / sub_kind), in the suggested order.
    /// The frontend only maps them to menu items + labels + shortcuts; rules such as "can it open
    /// a link" are decided in Rust.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub available_actions: Vec<ClipboardAction>,
    /// Normalized CSS color for `sub_kind = Color` (checked by the commands with
    /// [`crate::clipboard::sanitize_css_color`]).
    /// The frontend can put it in `style.background` without checking `summary` itself.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_preview: Option<String>,
    /// `created_at` formatted in the local time zone, three ways, filled by the commands:
    /// today → `HH:mm`, this year → `MM-DD HH:mm`, earlier → `YYYY-MM-DD HH:mm`.
    /// So the frontend needs no dayjs.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display_created_at: String,
    /// Preview of a copied link (`sub_kind = Url`), filled by the command layer when one exists.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreviewView>,
    /// Text recognized in the image (OCR) and the recognition state (migration 0006). Read by the
    /// single-item SELECT and written back by `insert_item`, so an undone delete keeps them;
    /// never sent to the frontend.
    #[sqlx(default)]
    #[serde(skip)]
    pub ocr_text: Option<String>,
    #[sqlx(default)]
    #[serde(skip)]
    pub ocr_status: Option<String>,
    /// Whether the item has recognized text it may offer to copy (not sensitive); filled by both
    /// SELECTs.
    #[sqlx(default)]
    #[serde(skip)]
    pub has_ocr_text: bool,
    /// Programming language tag of a text item (migration 0007), see
    /// `clipboard::transform::language`; read by both SELECTs, written by `insert_item`.
    #[sqlx(default)]
    #[serde(skip)]
    pub code_language: Option<String>,
    /// Display name of `code_language` (the card says "Code · <name>"), filled by the commands.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_language_name: Option<String>,
    /// The card's `summary` as colored code, one HTML line each (`<span class="hl-…">` only),
    /// filled by the commands.
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_lines: Option<Vec<String>>,
}

impl ClipboardItem {
    /// Whether "copy text" and "paste as" offer the text recognized in this image or image file;
    /// `has_ocr_text` is already false for a sensitive item.
    pub fn offers_recognized_text(&self) -> bool {
        self.has_ocr_text && self.kind != ClipboardKind::Text
    }
}

pub(crate) type SourceDeviceId = Provenance<ValidateDeviceId>;
pub(crate) type SourceDeviceName = Provenance<ValidateDeviceName>;

/// A nullable attribution column decoded using a field-specific validator.
pub(crate) struct Provenance<V>(Option<String>, PhantomData<V>);

trait ValidateProvenance {
    fn validate(value: String) -> Option<String>;
}

pub(crate) struct ValidateDeviceId;

impl ValidateProvenance for ValidateDeviceId {
    fn validate(value: String) -> Option<String> {
        crate::lan::history_device_id(value)
    }
}

pub(crate) struct ValidateDeviceName;

impl ValidateProvenance for ValidateDeviceName {
    fn validate(value: String) -> Option<String> {
        crate::lan::history_device_name(value)
    }
}

impl<V> Type<Sqlite> for Provenance<V> {
    fn type_info() -> SqliteTypeInfo {
        <String as Type<Sqlite>>::type_info()
    }

    // Let the decoder discard malformed backup values without dropping the rest of the row.
    fn compatible(_: &SqliteTypeInfo) -> bool {
        true
    }
}

impl<V: ValidateProvenance> Decode<'_, Sqlite> for Provenance<V> {
    fn decode(value: SqliteValueRef<'_>) -> Result<Self, sqlx::error::BoxDynError> {
        Ok(Self(
            provenance_text(value).and_then(V::validate),
            PhantomData,
        ))
    }
}

impl<V> From<Provenance<V>> for Option<String> {
    fn from(value: Provenance<V>) -> Self {
        value.0
    }
}

/// Reads text attribution from a potentially malformed backup row.
fn provenance_text(value: SqliteValueRef<'_>) -> Option<String> {
    if value.is_null() || !<String as Type<Sqlite>>::compatible(&value.type_info()) {
        return None;
    }
    String::decode(value).ok()
}

#[cfg(test)]
impl ClipboardItem {
    /// Test item: text `content-<id>` with its real hash, use count 1, macOS, created and updated
    /// at a fixed instant (2023-11-14), every optional field empty. Tests override the fields
    /// they care about with struct update syntax; [`Self::with_content`] keeps the hash right.
    pub(crate) fn fixture(id: &str) -> Self {
        let ts = DateTime::from_timestamp(1_700_000_000, 0).expect("valid fixture timestamp");
        let content = format!("content-{id}");
        Self {
            id: id.to_owned(),
            kind: ClipboardKind::Text,
            sub_kind: None,
            group_id: None,
            source_app_id: None,
            source_device_id: None,
            source_device_name: None,
            content_hash: crate::db::items::content_hash(ClipboardKind::Text, &content),
            content,
            search_text: None,
            summary: None,
            file_types: None,
            size: None,
            width: None,
            height: None,
            use_count: 1,
            is_favorite: false,
            is_pinned: false,
            is_sensitive: false,
            platform: Platform::Macos,
            note: None,
            created_at: ts,
            updated_at: ts,
            source_app_name: None,
            group_ids: None,
            source_app_icon_file: None,
            source_app_icon_path: None,
            image_thumbnail_path: None,
            file_entries: None,
            files_preview_kind: None,
            available_actions: Vec::new(),
            color_preview: None,
            display_created_at: String::new(),
            link_preview: None,
            ocr_text: None,
            ocr_status: None,
            has_ocr_text: false,
            code_language: None,
            code_language_name: None,
            code_lines: None,
        }
    }

    /// Sets `kind` and `content` with the matching `content_hash`.
    pub(crate) fn with_content(mut self, kind: ClipboardKind, content: &str) -> Self {
        self.kind = kind;
        self.content = content.to_owned();
        self.content_hash = crate::db::items::content_hash(kind, content);
        self
    }
}

/// Link preview as the card shows it; paths are absolute files under the resources dir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPreviewView {
    pub title: Option<String>,
    pub site_name: Option<String>,
    pub image_path: Option<String>,
    pub icon_path: Option<String>,
}

/// Stored row of `link_previews`.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LinkPreviewRow {
    pub url_hash: String,
    pub url: String,
    pub status: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub image_file: Option<String>,
    pub icon_file: Option<String>,
    pub fetched_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Kinds of context-menu actions.
/// The order is defined by `available_actions` in `clipboard/view.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipboardAction {
    /// Paste (always there).
    Paste,
    /// Text items also get "paste as plain text".
    PasteAsPlainText,
    /// Files items also get "paste as path" (writes the path list as plain text).
    PasteAsPath,
    /// "Paste as…" submenu of text items (Markdown, code block, ...) and of images with recognized
    /// text; its entries are decided when the menu opens (`clipboard/transform`).
    PasteAs,
    /// Copy back to the clipboard (always there).
    Copy,
    /// Copy the text recognized in an image (OCR) as plain text (image / image file items with
    /// recognized text).
    CopyText,
    /// Save an image item to a file (`kind = image`).
    SaveImage,
    /// Open a link in the browser (`sub_kind = url`).
    OpenLink,
    /// Open the mail client (`sub_kind = email`).
    SendEmail,
    /// Show in Finder (macOS, `sub_kind = path` or `kind = files`).
    RevealInFinder,
    /// Show in Explorer (Windows, `sub_kind = path` or `kind = files`).
    RevealInExplorer,
    /// Toggle favorite (always there; the frontend switches the label by `is_favorite`).
    ToggleFavorite,
    /// Toggle pinned (always there; the frontend switches the label by `is_pinned`).
    TogglePinned,
    /// Edit the item's text (`kind = text`).
    EditText,
    EditImage,
    /// Add to the Paste Stack, starting one if none runs (always there).
    AddToPasteStack,
    /// Edit the note (always there).
    EditNote,
    /// Delete the item (always there).
    Delete,
}

/// Metadata of one file / folder in a files item, built by the commands for the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub is_image: bool,
    /// Checked live by the commands: whether the path still exists; the frontend strikes out
    /// missing entries and falls back in the preview.
    pub exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_path: Option<String>,
}

/// How a files card renders (computed by the commands for the frontend).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilesPreviewKind {
    /// One file that is an image: render the image preview.
    ImagePreview,
    /// Several files or not an image: icon + file name list.
    List,
}

/// The app a clipboard item came from (macOS bundle id / Windows exe path as primary key);
/// name and icon are shared per id, and each clipboard record refers to it by `source_app_id`.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardApp {
    pub id: String,
    pub name: String,
    /// File name in the form `app-icons/<hash>.png` (no shard folder); `None` without an icon.
    pub icon_file: Option<String>,
    pub platform: Platform,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardGroup {
    pub id: String,
    pub name: String,
    pub icon: String,
    /// Pinboard tab color (`#RRGGBB`); `None` = neutral.
    pub color: Option<String>,
    pub is_hidden: bool,
    pub sort_order: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ClipboardItemSort {
    #[serde(rename = "createdAtDesc")]
    CreatedAt,
    #[default]
    #[serde(rename = "updatedAtDesc")]
    UpdatedAt,
    #[serde(rename = "useCountDesc")]
    UseCount,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipboardItemQuery {
    pub kind: Option<ClipboardKind>,
    pub group_id: Option<String>,
    pub favorite: Option<bool>,
    pub pinned: Option<bool>,
    /// Top tab filter of the list (the frontend passes only this; Rust turns it into kind /
    /// favorite).
    /// When set it overrides `kind` / `favorite`; when None the explicit fields apply (kept for
    /// unit tests).
    pub group: Option<ClipboardGroupFilter>,
    /// Content-type chip in the search bar. Takes precedence over `kind` / the group tab's kind.
    pub type_filter: Option<ClipboardTypeFilter>,
    /// Date chip in the search bar: keeps items copied (`created_at`) in that local period.
    pub date_filter: Option<ClipboardDateFilter>,
    pub keyword: Option<String>,
    pub sort: ClipboardItemSort,
    /// Temporary history view ordered by creation time, with pins in place.
    pub copy_order: bool,
    pub limit: i64,
    pub offset: i64,
}

/// Content type a user can filter by. Unlike `ClipboardKind`, links and colors are their own
/// types and `Text` means text that is neither, so every item belongs to exactly one type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipboardTypeFilter {
    Text,
    Link,
    Image,
    Files,
    Color,
}

impl ClipboardTypeFilter {
    /// Returns the base kind and any exact subtype required by this chip.
    pub(crate) fn parts(self) -> (ClipboardKind, Option<ClipboardSubKind>) {
        match self {
            Self::Text => (ClipboardKind::Text, None),
            Self::Link => (ClipboardKind::Text, Some(ClipboardSubKind::Url)),
            Self::Color => (ClipboardKind::Text, Some(ClipboardSubKind::Color)),
            Self::Image => (ClipboardKind::Image, None),
            Self::Files => (ClipboardKind::Files, None),
        }
    }

    /// The chip that includes this card. Text covers text outside the two specialized chips.
    pub(crate) fn for_contents(kind: ClipboardKind, sub_kind: Option<ClipboardSubKind>) -> Self {
        match kind {
            ClipboardKind::Text => [Self::Link, Self::Color]
                .into_iter()
                .find(|filter| filter.parts() == (kind, sub_kind))
                .unwrap_or(Self::Text),
            ClipboardKind::Image => Self::Image,
            ClipboardKind::Files => Self::Files,
        }
    }
}

/// Copy-time period a user can filter by, in local calendar days (see
/// `db::items::date_bounds`). Wire names are shared with `src/types/clipboard.ts` and
/// `src/constants/dateFilters.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipboardDateFilter {
    Today,
    Yesterday,
    Last7Days,
    Last30Days,
}

/// Top tab group of the list: a UI notion, not the same as `ClipboardGroup` (user pinboards).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClipboardGroupFilter {
    All,
    Text,
    Image,
    Files,
    Favorite,
}

impl Default for ClipboardItemQuery {
    fn default() -> Self {
        Self {
            kind: None,
            group_id: None,
            favorite: None,
            pinned: None,
            group: None,
            type_filter: None,
            date_filter: None,
            keyword: None,
            sort: ClipboardItemSort::UpdatedAt,
            copy_order: false,
            limit: 20,
            offset: 0,
        }
    }
}

/// One page of a list query: items + total under the current filter + whether more pages exist.
/// With `total` the UI needs no separate `count_clipboard_items` IPC,
/// and Rust computes `has_more` exactly as `offset + list.len() < total`,
/// instead of the frontend guessing with `len == page_size` (an extra empty request on exact
/// multiples).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItemPage {
    pub list: Vec<ClipboardItem>,
    pub total: i64,
    pub has_more: bool,
}
