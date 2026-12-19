//! How history items are shown: the list card fields (thumbnail, app icon, file entries, color,
//! link preview, display date, redaction, context-menu actions) and the preview window payload.
//! Commands load the rows and call into here.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Datelike, Local, Utc};
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::AppHandle;

use super::storage::validate_image_file_name;
use super::transform::{highlight, language};
use super::{sanitize_css_color, AppIconStore, FileIconStore, ImageStore};
use crate::core::{AppError, Result};
use crate::db::models::{
    ClipboardAction, ClipboardItem, ClipboardKind, ClipboardSubKind, FileEntry, Platform,
};
use crate::settings::Settings;

/// The card fields of list items, with the settings and the time read once per request.
pub struct ListView<'a> {
    app: &'a AppHandle,
    pool: &'a SqlitePool,
    image_store: &'a ImageStore,
    app_icon_store: &'a AppIconStore,
    file_icon_store: &'a FileIconStore,
    previews_dir: Option<PathBuf>,
    file_entry_limit: usize,
    redact_sensitive: bool,
    now: DateTime<Local>,
}

impl<'a> ListView<'a> {
    pub fn new(
        app: &'a AppHandle,
        pool: &'a SqlitePool,
        image_store: &'a ImageStore,
        app_icon_store: &'a AppIconStore,
        file_icon_store: &'a FileIconStore,
        settings: &Settings,
    ) -> Self {
        Self {
            app,
            pool,
            image_store,
            app_icon_store,
            file_icon_store,
            previews_dir: super::link_preview::previews_dir(app).ok(),
            file_entry_limit: settings.clipboard.display.file_entry_limit(),
            redact_sensitive: settings.clipboard.sensitive.redact_secrets,
            now: Local::now(),
        }
    }

    /// Fills the display-only fields of one list item: thumbnail path, source app icon, file
    /// entries (and the thumbnail of an image file preview), link preview, color, display date,
    /// redaction of sensitive text and the available context-menu actions.
    pub async fn decorate(&self, item: &mut ClipboardItem) -> Result<()> {
        attach_image_thumbnail_path(self.image_store, item);
        attach_source_app_icon_path(self.app_icon_store, item);
        attach_file_entries(self.pool, self.file_icon_store, item, self.file_entry_limit).await?;
        attach_file_image_preview(self.image_store, item).await;
        super::link_preview::attach(self.app, self.pool, self.previews_dir.as_deref(), item).await;
        attach_color_preview(item);
        attach_code(item);
        attach_display_created_at(item, &self.now);
        redact_sensitive_list_item(item, self.redact_sensitive);
        item.available_actions = available_actions(item);

        Ok(())
    }
}

const PREVIEW_FILE_ENTRY_LIMIT: usize = 64;

/// Payload of the preview window: only the normalized fields the Content Viewer renders.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPreviewPayload {
    pub id: String,
    pub kind: ClipboardKind,
    pub sub_kind: Option<ClipboardSubKind>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Plain text for the preview window. HTML / RTF items give `search_text`, never the rich source.
    pub text: Option<String>,
    pub image_path: Option<String>,
    pub image_width: Option<i64>,
    pub image_height: Option<i64>,
    pub size: Option<i64>,
    pub is_sensitive: bool,
    pub image_exists: bool,
    pub files: Vec<ClipboardPreviewFileEntry>,
    pub total_files: usize,
    /// Name of the code language (see the list item's `code_language_name`).
    pub code_language_name: Option<String>,
    /// The first lines of `text` as colored code (see [`highlight::PREVIEW_HIGHLIGHT_BYTES`]);
    /// the lines after them show as plain text.
    pub code_lines: Option<Vec<String>>,
    /// Name of the LAN device when the card was received.
    pub source_device_name: Option<String>,
}

/// One file in the preview window; keeps more files than the list card and adds the size.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPreviewFileEntry {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub is_image: bool,
    pub exists: bool,
    pub size: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_path: Option<String>,
}

/// Gives a single-image files card its cached thumbnail in `image_thumbnail_path`, or `None`
/// while it is not made yet: the frontend asks for it with [`ensure_list_thumbnail`], like an
/// image card, and keeps the file icon when it cannot be made. The original is never handed to
/// the webview (the asset protocol serves only Plico's resources dir).
async fn attach_file_image_preview(store: &ImageStore, item: &mut ClipboardItem) {
    if item.files_preview_kind != Some(crate::db::models::FilesPreviewKind::ImagePreview) {
        return;
    }
    let Some(entry) = item
        .file_entries
        .as_ref()
        .and_then(|entries| entries.first())
    else {
        return;
    };
    if !entry.is_image || !entry.exists {
        return;
    }

    let store = store.clone();
    let path = entry.path.clone();
    // Stats the user's file: off the async runtime, a stalled network volume blocks only a
    // blocking-pool thread.
    let cached = tauri::async_runtime::spawn_blocking(move || {
        super::file_thumbnail::cached_path(&store, &path)
    })
    .await
    .ok()
    .flatten();
    item.image_thumbnail_path = cached.and_then(|path| path.to_str().map(str::to_owned));
}

/// Adds the thumbnail's absolute path to image items, ready for the frontend to render.
///
/// A thumbnail not made yet gives `None`, never the original: a card would decode the full image
/// in the webview (an 8K original is ~130 MB of bitmap) and the list cache would keep that path.
/// The frontend asks for the missing thumbnail with [`ensure_list_thumbnail`] and patches the card.
/// Old bad data (not `<hash>.png`) gives `None` too.
fn attach_image_thumbnail_path(store: &ImageStore, item: &mut ClipboardItem) {
    if item.kind != ClipboardKind::Image {
        return;
    }

    item.image_thumbnail_path = None;
    let Ok(thumb_path) = store.thumbnail_path(&item.content) else {
        return;
    };
    if thumb_path.exists() {
        item.image_thumbnail_path = thumb_path.to_str().map(str::to_owned);
    }
}

/// Makes the list thumbnail of the item `id` when missing and returns its absolute path, once the
/// file is fully written: the image of an image item, or the single image file of a files item.
/// The file name or path comes from the DB row, never from the caller.
///
/// An item that is gone or of another kind, a stored name that is not `<hash>.png`, or a
/// thumbnail that cannot be made (source gone, too big, undecodable) gives `None`: the card keeps
/// its placeholder.
pub async fn ensure_list_thumbnail(
    pool: &SqlitePool,
    store: &ImageStore,
    id: &str,
) -> Result<Option<String>> {
    let Some(item) = crate::db::items::find_item_by_id(pool, id).await? else {
        return Ok(None);
    };

    match item.kind {
        ClipboardKind::Image => Ok(make_list_thumbnail(store, item.content).await),
        ClipboardKind::Files => Ok(make_file_thumbnail(store, id, &item.content).await),
        ClipboardKind::Text => Ok(None),
    }
}

/// Makes the thumbnail of a files item's only image file on the blocking pool; anything else
/// (several paths, a folder, an unsupported or broken file) gives `None`. Logs the item id, never
/// the user's path.
async fn make_file_thumbnail(store: &ImageStore, id: &str, content: &str) -> Option<String> {
    let path = super::file_thumbnail::single_path(content)?;
    if !super::file_thumbnail::is_supported(path) {
        return None;
    }

    let store = store.clone();
    let path = path.to_owned();
    let result =
        tauri::async_runtime::spawn_blocking(move || super::file_thumbnail::ensure(&store, &path))
            .await;

    let path = match result {
        Ok(Ok(path)) => path,
        Ok(Err(err)) if err.is::<super::file_thumbnail::CodecUnavailable>() => {
            log::debug!("file thumbnail of item {id} not made: {err}");
            return None;
        }
        Ok(Err(err)) => {
            log::warn!("file thumbnail of item {id} not made: {err:#}");
            return None;
        }
        Err(err) => {
            log::warn!("file thumbnail task of item {id} failed: {err}");
            return None;
        }
    };

    path.to_str().map(str::to_owned)
}

/// Scales the thumbnail of `file_name` on the blocking pool, so a big image never holds the async
/// runtime or the list query; failures are logged and give `None`.
async fn make_list_thumbnail(store: &ImageStore, file_name: String) -> Option<String> {
    if validate_image_file_name(&file_name).is_err() {
        return None;
    }

    let store = store.clone();
    let task_file_name = file_name.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || store.ensure_thumbnail(&task_file_name)).await;

    let path = match result {
        Ok(Ok(path)) => path,
        Ok(Err(err)) => {
            log::warn!("ensure image thumbnail failed for {file_name:?}: {err}");
            return None;
        }
        Err(err) => {
            log::warn!("image thumbnail task failed for {file_name:?}: {err}");
            return None;
        }
    };

    let path = path.to_str().map(str::to_owned);
    if path.is_none() {
        log::warn!("image thumbnail path of {file_name:?} is not UTF-8");
    }
    path
}

/// Resolves `clipboard_apps.icon_file` to an absolute path in
/// [`ClipboardItem::source_app_icon_path`]; a failed UTF-8 conversion gives `None` (the frontend
/// falls back to an initial).
fn attach_source_app_icon_path(store: &AppIconStore, item: &mut ClipboardItem) {
    item.source_app_icon_path = item
        .source_app_icon_file
        .as_deref()
        .and_then(|name| store.icon_path(name))
        .and_then(|path| path.to_str().map(str::to_owned));
}

/// Only for `sub_kind = Color`: normalizes `summary` (or `content`) to a trusted CSS color
/// in `color_preview`, so the frontend can put it in `style.background` without checks.
fn attach_color_preview(item: &mut ClipboardItem) {
    if item.sub_kind != Some(ClipboardSubKind::Color) {
        return;
    }

    let source = item.summary.as_deref().unwrap_or(&item.content);
    item.color_preview = sanitize_css_color(source);
}

/// For code (a text item with a known language): the language name, and the summary colored for
/// the card. Sensitive items are never colored: their summary may be masked.
fn attach_code(item: &mut ClipboardItem) {
    let Some(language) = item.code_language.as_deref().and_then(language::from_tag) else {
        return;
    };
    if item.kind != ClipboardKind::Text || item.is_sensitive {
        return;
    }

    item.code_language_name = Some(language.name.to_owned());
    item.code_lines = item
        .summary
        .as_deref()
        .and_then(|summary| highlight::class_lines(summary, language));
}

/// With redaction on, sensitive text items get a masked summary, so the list never shows the
/// whole credential.
fn redact_sensitive_list_item(item: &mut ClipboardItem, redact_sensitive: bool) {
    if !redact_sensitive || !item.is_sensitive || item.kind != ClipboardKind::Text {
        return;
    }

    if let Some(summary) = item.summary.as_mut() {
        *summary = mask_sensitive_text(summary);
    }
    item.color_preview = None;
}

/// Masks sensitive text line by line (see [`mask_sensitive_line`]).
pub fn mask_sensitive_text(text: &str) -> String {
    text.split('\n')
        .map(mask_sensitive_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Masks one line by its length: under 12 characters nothing is shown, a longer line keeps at most
/// a quarter of itself, up to 4 characters at each end. The stars stop at 8, so they do not tell
/// how long the hidden part is.
fn mask_sensitive_line(line: &str) -> String {
    const MIN_PARTIAL_CHARS: usize = 12;
    const MAX_EDGE_CHARS: usize = 4;
    const MAX_MASK_CHARS: usize = 8;

    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    if len == 0 {
        return String::new();
    }
    if len < MIN_PARTIAL_CHARS {
        return "*".repeat(len.min(MAX_MASK_CHARS));
    }

    let edge = (len / 8).min(MAX_EDGE_CHARS);
    let head = chars[..edge].iter().collect::<String>();
    let tail = chars[len - edge..].iter().collect::<String>();
    let mask_len = (len - edge * 2).min(MAX_MASK_CHARS);

    [head, "*".repeat(mask_len), tail].concat()
}

/// The text sub-kind of the preview payload; masked sensitive content is shown as plain text.
fn preview_sub_kind(item: &ClipboardItem, redact_sensitive: bool) -> Option<ClipboardSubKind> {
    if redact_sensitive && item.is_sensitive && item.kind == ClipboardKind::Text {
        return None;
    }

    item.sub_kind
}

/// Text for the preview window; HTML / RTF use the OS plain text, so no rich source is rendered.
pub fn preview_text(item: &ClipboardItem, redact_sensitive: bool) -> String {
    let source = match item.sub_kind {
        Some(ClipboardSubKind::Html | ClipboardSubKind::Rtf) => {
            item.search_text.as_deref().unwrap_or(&item.content)
        }
        _ => &item.content,
    };

    if redact_sensitive && item.is_sensitive {
        return mask_sensitive_text(source);
    }

    source.to_owned()
}

/// Formats `created_at` (UTC) in the local time zone, three ways:
/// today → `HH:mm`, this year → `MM-DD HH:mm`, earlier → `YYYY-MM-DD HH:mm`.
/// The caller takes `now` once per batch, not one syscall per item.
fn attach_display_created_at(item: &mut ClipboardItem, now: &chrono::DateTime<Local>) {
    let local = item.created_at.with_timezone(&Local);
    let today = now.date_naive() == local.date_naive();
    let same_year = now.year() == local.year();

    item.display_created_at = if today {
        local.format("%H:%M").to_string()
    } else if same_year {
        local.format("%m-%d %H:%M").to_string()
    } else {
        local.format("%Y-%m-%d %H:%M").to_string()
    };
}

/// The context-menu actions available for a `kind` / `sub_kind`, in the suggested order.
/// The frontend only maps each action to `MenuItemOptions` (label + shortcut); rules such as
/// "can it open a link / can the file be revealed / is there recognized text" are decided here.
pub(crate) fn available_actions(item: &ClipboardItem) -> Vec<ClipboardAction> {
    let mut actions = Vec::with_capacity(10);

    actions.push(ClipboardAction::Paste);

    match item.kind {
        ClipboardKind::Text => {
            actions.push(ClipboardAction::PasteAsPlainText);
            actions.push(ClipboardAction::PasteAs);
        }
        ClipboardKind::Files => actions.push(ClipboardAction::PasteAsPath),
        ClipboardKind::Image => {}
    }
    if item.offers_recognized_text() {
        actions.push(ClipboardAction::PasteAs);
    }

    actions.push(ClipboardAction::Copy);
    if item.offers_recognized_text() {
        actions.push(ClipboardAction::CopyText);
    }
    if item.kind == ClipboardKind::Image {
        actions.push(ClipboardAction::SaveImage);
    }
    actions.push(ClipboardAction::AddToPasteStack);

    match item.sub_kind {
        Some(ClipboardSubKind::Url) => actions.push(ClipboardAction::OpenLink),
        Some(ClipboardSubKind::Email) => actions.push(ClipboardAction::SendEmail),
        _ => {}
    }

    let can_reveal =
        item.kind == ClipboardKind::Files || item.sub_kind == Some(ClipboardSubKind::Path);
    if can_reveal {
        #[cfg(target_os = "macos")]
        actions.push(ClipboardAction::RevealInFinder);
        #[cfg(target_os = "windows")]
        actions.push(ClipboardAction::RevealInExplorer);
    }

    actions.push(ClipboardAction::ToggleFavorite);
    actions.push(ClipboardAction::TogglePinned);
    match item.kind {
        ClipboardKind::Text => actions.push(ClipboardAction::EditText),
        ClipboardKind::Image => actions.push(ClipboardAction::EditImage),
        ClipboardKind::Files => {}
    }
    actions.push(ClipboardAction::EditNote);
    actions.push(ClipboardAction::Delete);

    actions
}

/// Builds the first few [`FileEntry`] items of a files item, as configured:
/// path / name / folder flag / image flag / icon absolute path, ready to render.
/// Non-files items or no paths keep `file_entries = None`.
async fn attach_file_entries(
    pool: &SqlitePool,
    store: &FileIconStore,
    item: &mut ClipboardItem,
    limit: usize,
) -> Result<()> {
    if item.kind != ClipboardKind::Files {
        return Ok(());
    }

    let paths: Vec<&str> = item
        .content
        .split('\n')
        .filter(|p| !p.is_empty())
        .take(limit)
        .collect();
    if paths.is_empty() {
        return Ok(());
    }

    let types: Vec<&str> = item
        .file_types
        .as_deref()
        .unwrap_or("")
        .split(',')
        .collect();

    let mut entries = Vec::with_capacity(paths.len());
    for (index, path) in paths.iter().enumerate() {
        let (icon_path, exists) =
            resolve_file_icon_path(pool, store, path, item.file_types.as_deref(), index).await?;
        let is_dir = types.get(index).copied() == Some("d");
        let name = std::path::Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| (*path).to_owned());
        let is_image = !is_dir && is_image_path(path);

        entries.push(FileEntry {
            path: (*path).to_owned(),
            name,
            is_dir,
            is_image,
            exists,
            icon_path,
        });
    }

    item.file_entries = Some(entries);
    // The whole content must hold one path, not only the entries cut to the configured count: a
    // card showing one image of several files would hide the others.
    let single = super::file_thumbnail::single_path(&item.content).is_some();
    item.files_preview_kind = Some(match item.file_entries.as_deref() {
        // An image this platform cannot thumbnail (HEIC on Windows without the Store codecs) is a
        // plain file row.
        Some([only])
            if single
                && only.is_image
                && only.exists
                && super::file_thumbnail::is_supported(&only.path) =>
        {
            crate::db::models::FilesPreviewKind::ImagePreview
        }
        _ => crate::db::models::FilesPreviewKind::List,
    });
    Ok(())
}

/// Turns a full `ClipboardItem` into the preview window's light data model.
pub async fn preview_payload(
    pool: &SqlitePool,
    image_store: &ImageStore,
    file_icon_store: &FileIconStore,
    item: ClipboardItem,
    redact_sensitive: bool,
) -> Result<ClipboardPreviewPayload> {
    let mut text = None;
    let mut image_path = None;
    let mut image_exists = false;
    let mut files = Vec::new();
    let mut total_files = 0;
    let mut code_language_name = None;
    let mut code_lines = None;

    match item.kind {
        ClipboardKind::Text => {
            let plain = preview_text(&item, redact_sensitive);
            let language = item.code_language.as_deref().and_then(language::from_tag);
            if let Some(language) = language.filter(|_| !item.is_sensitive) {
                code_language_name = Some(language.name.to_owned());
                let head = highlight::preview_head(&plain).to_owned();
                // Grammars are CPU work: off the async runtime.
                code_lines = tauri::async_runtime::spawn_blocking(move || {
                    highlight::class_lines(&head, language)
                })
                .await
                .ok()
                .flatten();
            }
            text = Some(plain);
        }
        ClipboardKind::Image => {
            let path = image_store.origin_path(&item.content)?;
            image_exists = path.exists();
            image_path = Some(path_to_string(&path, "image path")?);
        }
        ClipboardKind::Files => {
            total_files = count_file_paths(&item.content);
            files = build_preview_file_entries(pool, file_icon_store, &item).await?;
        }
    }
    let preview_sub_kind = preview_sub_kind(&item, redact_sensitive);

    Ok(ClipboardPreviewPayload {
        id: item.id,
        kind: item.kind,
        sub_kind: preview_sub_kind,
        created_at: item.created_at,
        updated_at: item.updated_at,
        text,
        image_path,
        image_width: item.width,
        image_height: item.height,
        size: item.size,
        is_sensitive: item.is_sensitive,
        image_exists,
        files,
        total_files,
        code_language_name,
        code_lines,
        source_device_name: item.source_device_name,
    })
}

/// Parses the paths of a files record, at most the first 64, to bound IPC and icon extraction.
async fn build_preview_file_entries(
    pool: &SqlitePool,
    store: &FileIconStore,
    item: &ClipboardItem,
) -> Result<Vec<ClipboardPreviewFileEntry>> {
    let paths: Vec<&str> = item
        .content
        .split('\n')
        .filter(|path| !path.is_empty())
        .take(PREVIEW_FILE_ENTRY_LIMIT)
        .collect();

    let mut entries = Vec::with_capacity(paths.len());
    for (index, path) in paths.iter().enumerate() {
        let (icon_path, exists) =
            resolve_file_icon_path(pool, store, path, item.file_types.as_deref(), index).await?;
        let path_obj = Path::new(path);
        let is_dir = resolve_preview_file_is_dir(path_obj, item.file_types.as_deref(), index);
        let is_image = !is_dir && is_image_path(path);
        let size = resolve_preview_file_size(path_obj, is_dir);
        let name = path_obj
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| (*path).to_owned());

        entries.push(ClipboardPreviewFileEntry {
            path: (*path).to_owned(),
            name,
            is_dir,
            is_image,
            exists,
            size,
            icon_path,
        });
    }

    Ok(entries)
}

/// Counts the valid paths in a files payload.
fn count_file_paths(content: &str) -> usize {
    content.split('\n').filter(|path| !path.is_empty()).count()
}

/// Whether a file is a folder: live metadata when it exists, else the file_types stored at copy.
fn resolve_preview_file_is_dir(path: &Path, file_types: Option<&str>, index: usize) -> bool {
    if let Ok(metadata) = path.metadata() {
        return metadata.is_dir();
    }

    file_types
        .and_then(|types| types.split(',').nth(index))
        .map(|file_type| file_type == "d")
        .unwrap_or(false)
}

/// Size of an ordinary file; folders and missing paths show no size.
fn resolve_preview_file_size(path: &Path, is_dir: bool) -> Option<i64> {
    if is_dir {
        return None;
    }

    path.metadata().ok().map(|metadata| metadata.len() as i64)
}

/// Turns a local path into a UTF-8 string, or a user-facing clipboard error.
fn path_to_string(path: &Path, label: &str) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::Clipboard(format!("{label} is not valid utf-8")))
}

/// Same as `isImage` in the frontend's `utils/is.ts`: common image formats by extension
/// (case-insensitive).
fn is_image_path(path: &str) -> bool {
    let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) else {
        return false;
    };

    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "avif"
            | "gif"
            | "svg"
            | "bmp"
            | "ico"
            | "tif"
            | "tiff"
            | "heic"
            | "heif"
            | "apng"
    )
}

/// Resolves a file icon path: cache first; on a miss, extracted and cached when the path exists.
/// Returns `(icon_path, exists)`; `icon_path` may be `None` (extraction failed, or deleted and
/// not cached).
async fn resolve_file_icon_path(
    pool: &SqlitePool,
    file_icon_store: &FileIconStore,
    path: &str,
    file_types: Option<&str>,
    index: usize,
) -> Result<(Option<String>, bool)> {
    let path_obj = Path::new(path);
    let exists = path_obj.exists();
    let platform = Platform::current();

    let is_directory = file_types
        .and_then(|types| types.split(',').nth(index))
        .map(|t| t == "d");

    let cache_key = if is_directory == Some(true) {
        crate::clipboard::DIR_CACHE_KEY.to_string()
    } else {
        // Existing path: checked live (the kind may have changed since the copy); deleted: guessed
        // from the extension.
        crate::clipboard::get_icon_cache_key(path_obj)
    };

    // A DB hit still needs the icon file on disk: after the user cleans the cache / deletes the
    // file-icons folder,
    // the <hash>.png row is a dead reference and convertFileSrc would 404. Missing → treated as a
    // miss and extracted again.
    if let Some(icon_file) = crate::db::file_icons::get_icon(pool, &cache_key, platform).await? {
        if let Some(icon_path) = file_icon_store.icon_path(&icon_file) {
            if icon_path.exists() {
                return Ok((icon_path.to_str().map(str::to_owned), exists));
            }
        }
    }

    if !exists {
        return Ok((None, false));
    }

    let path_for_extract = path_obj.to_path_buf();
    let png_bytes = tauri::async_runtime::spawn_blocking(move || {
        crate::clipboard::icon_png(&path_for_extract, None)
    })
    .await
    .map_err(|err| {
        log::error!("icon extract task did not finish: {err}");
        AppError::clipboard(err)
    })?;

    let Some(png) = png_bytes else {
        return Ok((None, exists));
    };

    let icon_file = file_icon_store.store(&png)?;
    crate::db::file_icons::upsert_icon(pool, &cache_key, platform, &icon_file).await?;

    let icon_path = file_icon_store.icon_path(&icon_file);
    Ok((
        icon_path.and_then(|path| path.to_str().map(str::to_owned)),
        exists,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::items::content_hash;

    #[test]
    fn code_items_get_a_name_and_colored_lines_unless_sensitive() {
        let mut code = text_item(None, false);
        code.summary = Some("let x = 1;".to_owned());
        code.code_language = Some("rust".to_owned());
        attach_code(&mut code);
        assert_eq!(code.code_language_name.as_deref(), Some("Rust"));
        assert_eq!(
            code.code_lines.as_deref(),
            Some(
                &[
                    "<span class=\"hl-keyword\">let</span> x = <span class=\"hl-number\">1</span>;"
                        .to_owned()
                ][..]
            )
        );

        let mut secret = text_item(None, true);
        secret.summary = Some("let x = 1;".to_owned());
        secret.code_language = Some("rust".to_owned());
        attach_code(&mut secret);
        assert_eq!(secret.code_language_name, None);
        assert_eq!(secret.code_lines, None);

        let mut unknown = text_item(None, false);
        unknown.code_language = Some("cobol".to_owned());
        attach_code(&mut unknown);
        assert_eq!(unknown.code_language_name, None);
    }

    fn text_item(sub_kind: Option<ClipboardSubKind>, is_sensitive: bool) -> ClipboardItem {
        let content = "<b>secret</b>".to_owned();

        ClipboardItem {
            sub_kind,
            is_sensitive,
            ..ClipboardItem::fixture("item").with_content(ClipboardKind::Text, &content)
        }
    }

    fn image_item() -> ClipboardItem {
        let content = "abcdef0123.png".to_owned();
        let mut item = text_item(None, false);

        item.kind = ClipboardKind::Image;
        item.content_hash = content_hash(ClipboardKind::Image, &content);
        item.content = content;
        item
    }

    #[test]
    fn mask_sensitive_text_replaces_middle_with_stars() {
        assert_eq!(
            mask_sensitive_text("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890"),
            "sk-a********7890"
        );
    }

    #[test]
    fn mask_sensitive_text_replaces_short_lines_fully() {
        assert_eq!(mask_sensitive_text("secret"), "******");
    }

    #[test]
    fn mask_sensitive_text_masks_each_line() {
        assert_eq!(
            mask_sensitive_text("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890\nshort"),
            "sk-a********7890\n*****"
        );
    }

    #[test]
    fn mask_sensitive_text_shows_at_most_a_quarter_of_a_line() {
        // A 9-character password used to show 8 of its characters.
        assert_eq!(mask_sensitive_text("Abcdefg1!"), "********");
        assert_eq!(mask_sensitive_text("Abcdefghij1!"), "A********!");

        for len in 1..80 {
            let masked = mask_sensitive_text(&"x".repeat(len));
            let visible = masked.chars().filter(|c| *c != '*').count();
            assert!(visible * 4 <= len, "{visible} of {len} characters shown");
        }
    }

    #[test]
    fn redact_sensitive_list_item_masks_summary_when_enabled() {
        let mut item = text_item(None, true);
        item.summary = Some("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890".to_owned());

        redact_sensitive_list_item(&mut item, true);

        assert_eq!(item.summary.as_deref(), Some("sk-a********7890"));
    }

    #[test]
    fn redact_sensitive_list_item_keeps_summary_when_disabled() {
        let mut item = text_item(None, true);
        item.summary = Some("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890".to_owned());

        redact_sensitive_list_item(&mut item, false);

        assert_eq!(
            item.summary.as_deref(),
            Some("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890")
        );
    }

    #[test]
    fn preview_sub_kind_drops_sensitive_text_subtype_when_redacted() {
        let item = text_item(Some(ClipboardSubKind::Html), true);

        assert_eq!(preview_sub_kind(&item, true), None);
    }

    #[test]
    fn preview_sub_kind_keeps_sensitive_text_subtype_when_not_redacted() {
        let item = text_item(Some(ClipboardSubKind::Html), true);

        assert_eq!(preview_sub_kind(&item, false), Some(ClipboardSubKind::Html));
    }

    #[test]
    fn preview_sub_kind_keeps_regular_text_subtype() {
        let item = text_item(Some(ClipboardSubKind::Html), false);

        assert_eq!(preview_sub_kind(&item, true), Some(ClipboardSubKind::Html));
    }

    #[test]
    fn preview_text_keeps_plain_text_content() {
        let mut item = text_item(None, false);
        item.content = "plain text".to_owned();

        assert_eq!(preview_text(&item, false), "plain text");
    }

    #[test]
    fn preview_text_uses_search_text_for_html() {
        let mut item = text_item(Some(ClipboardSubKind::Html), false);
        item.content = "<b>Hello</b> World".to_owned();
        item.search_text = Some("Hello World".to_owned());

        assert_eq!(preview_text(&item, false), "Hello World");
    }

    #[test]
    fn preview_text_uses_search_text_for_rtf() {
        let mut item = text_item(Some(ClipboardSubKind::Rtf), false);
        item.content = r"{\rtf1 Hello World}".to_owned();
        item.search_text = Some("Hello World".to_owned());

        assert_eq!(preview_text(&item, false), "Hello World");
    }

    #[test]
    fn preview_text_masks_sensitive_plain_source() {
        let mut item = text_item(Some(ClipboardSubKind::Html), true);
        item.content = "<b>sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890</b>".to_owned();
        item.search_text = Some("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890".to_owned());

        assert_eq!(preview_text(&item, true), "sk-a********7890");
    }

    #[test]
    fn image_actions_include_save_image() {
        let actions = available_actions(&image_item());

        assert!(actions.contains(&ClipboardAction::SaveImage));
    }

    #[test]
    fn edit_actions_match_image_and_text_cards() {
        let image = available_actions(&image_item());
        assert!(image.contains(&ClipboardAction::EditImage));
        assert!(!image.contains(&ClipboardAction::EditText));

        let text = available_actions(&text_item(None, false));
        assert!(text.contains(&ClipboardAction::EditText));
        assert!(!text.contains(&ClipboardAction::EditImage));
    }

    #[test]
    fn text_actions_of_an_image_follow_recognized_text() {
        let mut image = image_item();
        assert!(!available_actions(&image).contains(&ClipboardAction::CopyText));
        assert!(!available_actions(&image).contains(&ClipboardAction::PasteAs));

        image.has_ocr_text = true;
        let actions = available_actions(&image);
        let copy = actions.iter().position(|a| *a == ClipboardAction::Copy);
        let copy_text = actions.iter().position(|a| *a == ClipboardAction::CopyText);
        assert_eq!(copy_text, copy.map(|index| index + 1));
        assert!(actions.contains(&ClipboardAction::PasteAs));

        let mut text = text_item(None, false);
        text.has_ocr_text = true;
        assert!(!available_actions(&text).contains(&ClipboardAction::CopyText));
    }

    #[test]
    fn text_actions_do_not_include_save_image() {
        let actions = available_actions(&text_item(None, false));

        assert!(!actions.contains(&ClipboardAction::SaveImage));
    }

    #[test]
    fn accepts_plain_png_file_name() {
        assert!(validate_image_file_name("abcdef0123.png").is_ok());
    }

    #[test]
    fn rejects_traversal_and_subpaths() {
        for bad in [
            "",
            "evil.txt",
            "../secret.png",
            "..\\secret.png",
            "sub/dir.png",
            "a/b.png",
            "/abs.png",
            "name..png", // contains "..": refused to be safe
        ] {
            assert!(
                validate_image_file_name(bad).is_err(),
                "should reject: {bad:?}"
            );
        }
    }

    /// An image store in a fresh temp folder, with a small original stored as `abcdef0123.png`.
    fn store_with_original() -> (std::path::PathBuf, ImageStore) {
        let root = std::env::temp_dir().join(format!("plico-view-{}", uuid::Uuid::new_v4()));
        let store = ImageStore::for_test(root.join("clipboard-images"));
        let origin = store.origin_path("abcdef0123.png").unwrap();
        std::fs::create_dir_all(origin.parent().unwrap()).unwrap();
        image::RgbaImage::from_pixel(640, 480, image::Rgba([10, 20, 30, 255]))
            .save_with_format(&origin, image::ImageFormat::Png)
            .unwrap();

        (root, store)
    }

    #[test]
    fn image_card_never_gets_the_original_path() {
        let (root, store) = store_with_original();
        let mut item = image_item();

        attach_image_thumbnail_path(&store, &mut item);
        assert_eq!(item.image_thumbnail_path, None);

        let made =
            tauri::async_runtime::block_on(make_list_thumbnail(&store, item.content.clone()));
        let thumb = store.thumbnail_path(&item.content).unwrap();
        assert_eq!(made.as_deref(), thumb.to_str());

        attach_image_thumbnail_path(&store, &mut item);
        assert_eq!(item.image_thumbnail_path.as_deref(), thumb.to_str());

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn bad_image_names_get_no_thumbnail() {
        let (root, store) = store_with_original();
        let mut item = image_item();
        item.content = "../abcdef0123.png".to_owned();

        attach_image_thumbnail_path(&store, &mut item);
        assert_eq!(item.image_thumbnail_path, None);

        let made =
            tauri::async_runtime::block_on(make_list_thumbnail(&store, item.content.clone()));
        assert_eq!(made, None);

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn missing_original_gets_no_thumbnail() {
        let (root, store) = store_with_original();
        std::fs::remove_file(store.origin_path("abcdef0123.png").unwrap()).unwrap();

        let made = tauri::async_runtime::block_on(make_list_thumbnail(
            &store,
            "abcdef0123.png".to_owned(),
        ));
        assert_eq!(made, None);
        assert!(!store.thumbnail_path("abcdef0123.png").unwrap().exists());

        std::fs::remove_dir_all(root).ok();
    }
}
