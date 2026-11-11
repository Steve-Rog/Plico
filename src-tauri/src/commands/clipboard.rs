//! Clipboard commands: list, read again, write back / paste, edit, images and icons, pinboards.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Datelike, Local, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::clipboard::{
    add_app_from_path, build_item_with_settings, delete_unreferenced_apps, detect_frontmost,
    materialize_source, persist_and_notify, refresh_running_apps, sanitize_css_color, AppIconStore,
    AppsRegistry, ClipboardReader, FileIconStore, ImageStore, WritebackGuard,
};
use crate::core::{AppError, Result};
use crate::db::items::{
    clear_items, find_item_by_id, find_item_for_list_by_id, increment_item_use_count,
};
use crate::db::models::{
    ClipboardAction, ClipboardApp, ClipboardGroup, ClipboardItem, ClipboardItemPage,
    ClipboardItemQuery, ClipboardKind, ClipboardSubKind, FileEntry, Platform,
};
use crate::db::DatabaseState;
use crate::settings::SettingsStore;
use crate::window::{self, CLIPBOARD_WINDOW_LABEL};

/// Matches `TAURI_EVENT.CLIPBOARD_UPDATED` in the frontend's `src/constants/events.ts`.
const CLIPBOARD_UPDATED_EVENT: &str = "clipboard://updated";

/// Matches `TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED` in the frontend's `src/constants/events.ts`.
const CLIPBOARD_GROUPS_UPDATED_EVENT: &str = "clipboard-groups://updated";

const DEFAULT_CLIPBOARD_GROUP_ICON: &str = "i-lets-icons:folder";
const MAX_GROUP_NAME_CHARS: usize = 32;
const MAX_GROUP_ICON_BYTES: usize = 256 * 1024;

/// What `read_clipboard` returns: the stored record + whether it was a dedup hit (the frontend
/// uses it for hints / scrolling).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadClipboardResult {
    pub item: ClipboardItem,
    pub deduplicated: bool,
    /// `false` when the clipboard is empty / has nothing recognizable; then `item` is `None`.
    pub captured: bool,
}

/// Input to create or update a custom pinboard.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardGroupInput {
    pub name: String,
    pub icon: String,
    /// Pinboard tab color `#RRGGBB`; empty or missing = neutral.
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub is_hidden: bool,
}

/// Input to save the pinboard order and which pinboards the shelf shows, in one go.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardGroupLayoutInput {
    pub order: Vec<String>,
    pub visible_ids: Vec<String>,
}

/// Reads the current clipboard by hand and stores it (the "read again" button).
///
/// Reuses the watcher pipeline: read_all → build_item (stores images) → persist_and_notify
/// (dedup, store, emit).
/// Same storage path as the OS watcher, same meaning; the emit refreshes the frontend list too.
///
/// The `ClipboardContext` held by `ClipboardReader` is `!Send`, so reading and converting finish
/// in a synchronous block before any await and are dropped there; only then the async insert
/// runs, so the command future is `Send`.
#[tauri::command]
pub async fn read_clipboard(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    store: State<'_, ImageStore>,
    app_icon_store: State<'_, AppIconStore>,
    registry: State<'_, AppsRegistry>,
) -> Result<Option<ReadClipboardResult>> {
    // Catch the frontmost app and read the clipboard in the synchronous part first.
    // Note: on a manual "read again" the frontmost app is Plico itself, unlike the OS watcher.
    // The detection is kept anyway: when triggered right after a copy in another app it may still
    // catch the right source;
    // catching ourselves is harmless (the apps table just gets a "Plico" row).
    let (item_opt, source) = {
        let source = detect_frontmost();
        let reader = ClipboardReader::new()?;
        let settings = app.state::<SettingsStore>().snapshot();
        let payload = reader.read_with_capture(&settings.clipboard.capture)?;
        let item = match payload {
            Some(payload) => build_item_with_settings(
                &store,
                &payload,
                &settings.clipboard.capture,
                &settings.clipboard.sensitive,
                settings.clipboard.content.copy_plain,
            )?,
            None => None,
        };
        (item, source)
        // The reader is dropped here, so the !Send handle does not cross the await below.
    };

    let Some(mut item) = item_opt else {
        return Ok(None);
    };

    let source_app = source.map(|src| materialize_source(&app_icon_store, Some(&registry), src));
    if let Some(src) = &source_app {
        item.source_app_id = Some(src.id.clone());
    }

    let pool = db.pool().await;
    let result = persist_and_notify(&app, &pool, &item, source_app.as_ref()).await?;
    Ok(Some(ReadClipboardResult {
        item,
        deduplicated: result.deduplicated,
        captured: true,
    }))
}

/// Resolves a stored image file name to an absolute path on disk, for frontend previews.
/// `thumbnail = true` gives the thumbnail, otherwise the original.
///
/// Thumbnails are made on demand: when missing, `spawn_blocking` decodes, scales and encodes the
/// original and writes it, then the path is returned.
/// Decoding/encoding blocks the CPU, so it runs on the blocking pool instead of an async worker;
/// and since the file exists when the path is returned,
/// the frontend can `convertFileSrc` it safely and never hits a half-written file.
///
/// `file_name` comes from the frontend (the record's `content`) and is the only outside input, so
/// path traversal is blocked:
/// only a single-level, plain `<hash>.png` name is accepted; separators, `..` or subfolders are
/// refused.
#[tauri::command]
pub async fn get_clipboard_image_path(
    store: State<'_, ImageStore>,
    file_name: String,
    thumbnail: bool,
) -> Result<String> {
    validate_image_file_name(&file_name)?;

    let path = if thumbnail {
        let store = store.inner().clone();
        tauri::async_runtime::spawn_blocking(move || store.ensure_thumbnail(&file_name))
            .await
            .map_err(|err| AppError::Clipboard(format!("thumbnail task join failed: {err}")))??
    } else {
        store.origin_path(&file_name)
    };

    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::Clipboard("image path is not valid utf-8".to_owned()))
}

/// Resolves `clipboard_apps.icon_file` (`<hash>.png`) to an absolute path on disk,
/// for the frontend's `convertFileSrc`. The file name gets the same traversal check as images.
#[tauri::command]
pub async fn get_clipboard_app_icon_path(
    store: State<'_, AppIconStore>,
    file_name: String,
) -> Result<String> {
    validate_image_file_name(&file_name)?;
    store
        .icon_path(&file_name)
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::Clipboard("app icon path is not valid utf-8".to_owned()))
}

/// Saves an image history item as a PNG file on disk.
///
/// The save dialog opens in the system Downloads folder; the user picks the final place.
#[tauri::command]
pub async fn save_clipboard_image_to_file(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    store: State<'_, ImageStore>,
    id: String,
) -> Result<Option<String>> {
    let pool = db.pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .ok_or_else(|| AppError::Clipboard(format!("clipboard item not found: {id}")))?;

    if item.kind != ClipboardKind::Image {
        return Err(AppError::Clipboard(
            "selected item is not an image".to_owned(),
        ));
    }

    validate_image_file_name(&item.content)?;

    let source = store.origin_path(&item.content);
    if !source.is_file() {
        return Err(AppError::Clipboard("image file does not exist".to_owned()));
    }

    let _auto_hide_guard = ClipboardAutoHideSuspendGuard::new();
    let mut dialog = app
        .dialog()
        .file()
        .add_filter("PNG", &["png"])
        .set_can_create_directories(true)
        .set_file_name(default_saved_image_file_name(&item))
        .set_title(crate::i18n::clipboard_menu::label(
            crate::i18n::current_language(&app),
            crate::i18n::clipboard_menu::Key::SaveImage,
        ));

    match app.path().download_dir() {
        Ok(download_dir) => {
            dialog = dialog.set_directory(download_dir);
        }
        Err(err) => {
            log::warn!("resolve download directory for image save failed: {err}");
        }
    }

    let Some(target_path) = dialog.blocking_save_file() else {
        return Ok(None);
    };

    let target = target_path
        .into_path()
        .map_err(|err| AppError::Clipboard(format!("save path is invalid: {err}")))?;
    let source_for_copy = source.clone();
    let target_for_copy = target.clone();

    tauri::async_runtime::spawn_blocking(move || std::fs::copy(source_for_copy, target_for_copy))
        .await
        .map_err(|err| AppError::Clipboard(format!("save image task join failed: {err}")))?
        .map_err(|err| AppError::Clipboard(format!("save image failed: {err}")))?;

    target
        .to_str()
        .map(str::to_owned)
        .map(Some)
        .ok_or_else(|| AppError::Clipboard("save path is not valid utf-8".to_owned()))
}

/// What `get_file_icon_path` returns: the icon's absolute path + whether the file still exists.
/// With `exists = false` the frontend shows deleted files dimmed / with a hint.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileIconResult {
    /// Absolute path of the icon file; `None` when extraction failed / the path is gone and not
    /// cached.
    pub icon_path: Option<String>,
    /// Whether the path still exists on disk.
    pub exists: bool,
}

/// A source app in the Preferences list: the DB model plus the icon's absolute path, ready to render.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardAppView {
    pub id: String,
    pub name: String,
    pub icon_file: Option<String>,
    pub icon_path: Option<String>,
    pub platform: Platform,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

const PREVIEW_FILE_ENTRY_LIMIT: usize = 64;

/// Payload of the preview window: only the normalized fields the Content Viewer renders.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPreviewPayload {
    pub id: String,
    pub kind: ClipboardKind,
    pub sub_kind: Option<ClipboardSubKind>,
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

/// Absolute path of a file-type icon, for the frontend's FilesCard.
///
/// Lazy: on a cache miss the icon is extracted and cached when the path exists; for a deleted
/// path `iconPath = None` (the frontend shows it dimmed).
/// `file_types` comes from `clipboard_items.file_types` (e.g. "d,f,f"), `index` is the path's
/// position in the list (0-based).
#[tauri::command]
pub async fn get_file_icon_path(
    db: State<'_, DatabaseState>,
    file_icon_store: State<'_, FileIconStore>,
    path: String,
    file_types: Option<String>,
    index: usize,
) -> Result<FileIconResult> {
    let pool = db.pool().await;
    let (icon_path, exists) =
        resolve_file_icon_path(&pool, &file_icon_store, &path, file_types.as_deref(), index)
            .await?;

    Ok(FileIconResult { icon_path, exists })
}

/// Reads the full preview payload of one clipboard record.
///
/// List queries cut text content; the preview needs the full record, normalized to the Content
/// Viewer's three views.
#[tauri::command]
pub async fn get_clipboard_preview_payload(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    image_store: State<'_, ImageStore>,
    file_icon_store: State<'_, FileIconStore>,
    item_id: String,
) -> Result<Option<ClipboardPreviewPayload>> {
    let pool = db.pool().await;
    let Some(item) = find_item_by_id(&pool, &item_id).await? else {
        return Ok(None);
    };

    let redact_sensitive = app
        .state::<SettingsStore>()
        .snapshot()
        .clipboard
        .sensitive
        .redact_secrets;
    let payload = build_clipboard_preview_payload(
        &pool,
        &image_store,
        &file_icon_store,
        item,
        redact_sensitive,
    )
    .await?;
    Ok(Some(payload))
}

/// Plays the copy sound once, for the preview button in Preferences.
#[tauri::command]
pub async fn play_copy_sound() {
    crate::clipboard::play_copy_sound();
}

/// Writes a history item back to the system clipboard (no simulated paste).
/// `plain = true` forces plain text, without HTML/RTF.
///
/// `ClipboardContext` is `!Send`; the writeback finishes synchronously inside
/// `clipboard::write_to_clipboard` with no await after it, so the command future stays `Send`.
#[tauri::command]
pub async fn write_to_clipboard(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    store: State<'_, ImageStore>,
    guard: State<'_, Arc<WritebackGuard>>,
    id: String,
    plain: bool,
) -> Result<()> {
    let pool = db.pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .ok_or_else(|| AppError::Clipboard(format!("clipboard item not found: {id}")))?;

    let settings = app.state::<SettingsStore>().snapshot();
    let write_plain =
        should_write_plain_for_copy(plain, item.kind, settings.clipboard.content.copy_plain);
    let hide_after_copy = settings.clipboard.content.copy_then_hide_window;

    crate::clipboard::write_to_clipboard(&store, guard.inner().as_ref(), &item, write_plain)?;
    mark_item_reused_if_enabled(&app, &pool, &id, item.kind).await?;

    if hide_after_copy {
        hide_clipboard_window_after_copy(&app);
    }

    Ok(())
}

/// "Click an item → paste it": write back to the clipboard + hide the shelf + system paste.
///
/// The window is a non-activating panel (macOS NSPanel `nonactivating_panel` / Windows
/// `focusable=false`),
/// so showing it never pushes the frontmost app away: focus stays on the user's window.
/// On macOS the panel becomes key window and would swallow a CGEvent ⌘V unless hidden first;
/// after hiding, 50 ms let the panel really order out (hide_window is dispatched async through
/// run_on_main_thread,
/// and from the context menu the main thread is still closing the menu: without the wait ⌘V can
/// land before the hide).
#[tauri::command]
pub async fn paste_clipboard_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    store: State<'_, ImageStore>,
    guard: State<'_, Arc<WritebackGuard>>,
    id: String,
    plain: bool,
) -> Result<()> {
    let pool = db.pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .ok_or_else(|| AppError::Clipboard(format!("clipboard item not found: {id}")))?;

    let settings = app.state::<SettingsStore>().snapshot();
    let write_plain = should_write_plain_for_paste(
        plain,
        item.kind,
        settings.clipboard.content.paste_plain,
        settings.clipboard.content.paste_files_as_path,
    );

    crate::clipboard::write_to_clipboard(&store, guard.inner().as_ref(), &item, write_plain)?;
    mark_item_reused_if_enabled(&app, &pool, &id, item.kind).await?;

    if window::is_clipboard_window_pinned() {
        // A pinned window stays visible: on macOS the panel is still key window and would swallow
        // ⌘V, so resign key first
        // to give key focus back to the frontmost app's window; on Windows the shelf is
        // focusable=false, nothing to do.
        #[cfg(target_os = "macos")]
        if let Err(err) = window::macos::resign_clipboard_panel_key(&app) {
            log::warn!("resign clipboard panel key before paste failed: {err:?}");
        }
    } else if let Err(err) = window::hide_window(&app, CLIPBOARD_WINDOW_LABEL) {
        log::warn!("hide clipboard window before paste failed: {err:?}");
    }

    // hide / resign are dispatched async through run_on_main_thread; without one beat,
    // simulate_paste's ⌘V
    // would reach the panel itself (swallowed by the webview) before it orders out / gives up key.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    crate::keystroke::simulate_paste()?;

    // With a pinned window, take key back after the paste so the user can keep using the keyboard;
    // wait one more beat so the target app consumes ⌘V first, or make_key would pull it back.
    if window::is_clipboard_window_pinned() {
        #[cfg(target_os = "macos")]
        {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            if let Err(err) = window::macos::make_clipboard_panel_key(&app) {
                log::warn!("restore clipboard panel key after paste failed: {err:?}");
            }
        }
    }

    Ok(())
}

/// Pause between two pastes of a multi-item paste, so the target app consumes each Ctrl+V before
/// the clipboard is overwritten by the next item.
const MULTI_PASTE_GAP: std::time::Duration = std::time::Duration::from_millis(180);

/// Pastes several items in the order given (multi-select). Text-only selections are joined with
/// newlines and pasted once; anything else (images, files, mixed) is pasted one item after another.
#[tauri::command]
pub async fn paste_clipboard_items(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    store: State<'_, ImageStore>,
    guard: State<'_, Arc<WritebackGuard>>,
    ids: Vec<String>,
    plain: bool,
) -> Result<()> {
    let pool = db.pool().await;
    let mut items = Vec::with_capacity(ids.len());
    for id in &ids {
        if let Some(item) = find_item_by_id(&pool, id).await? {
            items.push(item);
        }
    }
    if items.is_empty() {
        return Err(AppError::Clipboard(
            "no clipboard items to paste".to_owned(),
        ));
    }

    let settings = app.state::<SettingsStore>().snapshot();
    for item in &items {
        mark_item_reused_if_enabled(&app, &pool, &item.id, item.kind).await?;
    }

    // Text-only: one combined plain-text paste.
    let all_text = items.iter().all(|item| item.kind == ClipboardKind::Text);
    let batches: Vec<(ClipboardItem, bool)> = if all_text && items.len() > 1 {
        vec![(combine_text_items(&items), true)]
    } else {
        items
            .into_iter()
            .map(|item| {
                let write_plain = should_write_plain_for_paste(
                    plain,
                    item.kind,
                    settings.clipboard.content.paste_plain,
                    settings.clipboard.content.paste_files_as_path,
                );
                (item, write_plain)
            })
            .collect()
    };

    let pinned = window::is_clipboard_window_pinned();
    for (index, (item, write_plain)) in batches.iter().enumerate() {
        crate::clipboard::write_to_clipboard(&store, guard.inner().as_ref(), item, *write_plain)?;

        if index == 0 {
            if pinned {
                #[cfg(target_os = "macos")]
                if let Err(err) = window::macos::resign_clipboard_panel_key(&app) {
                    log::warn!("resign clipboard panel key before paste failed: {err:?}");
                }
            } else if let Err(err) = window::hide_window(&app, CLIPBOARD_WINDOW_LABEL) {
                log::warn!("hide clipboard window before paste failed: {err:?}");
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }

        crate::keystroke::simulate_paste()?;

        if index + 1 < batches.len() {
            tokio::time::sleep(MULTI_PASTE_GAP).await;
        }
    }

    #[cfg(target_os = "macos")]
    if pinned {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if let Err(err) = window::macos::make_clipboard_panel_key(&app) {
            log::warn!("restore clipboard panel key after paste failed: {err:?}");
        }
    }

    Ok(())
}

/// Joins text items into one plain-text item (one line per item, plain text preferred over
/// HTML / RTF source) for a single combined paste. `items` must be non-empty.
fn combine_text_items(items: &[ClipboardItem]) -> ClipboardItem {
    let mut combined = items[0].clone();
    combined.sub_kind = None;
    combined.content = items
        .iter()
        .map(|item| {
            item.search_text
                .clone()
                .unwrap_or_else(|| item.content.clone())
        })
        .collect::<Vec<_>>()
        .join("\n");
    combined.search_text = None;

    combined
}

/// Whether a copy writes plain text only; "copy as plain text" only applies to text items.
fn should_write_plain_for_copy(force_plain: bool, kind: ClipboardKind, copy_plain: bool) -> bool {
    force_plain || kind == ClipboardKind::Text && copy_plain
}

/// Whether a paste writes plain text only; text formatting and file-path paste have their own
/// settings.
fn should_write_plain_for_paste(
    force_plain: bool,
    kind: ClipboardKind,
    paste_plain: bool,
    paste_files_as_path: bool,
) -> bool {
    force_plain
        || kind == ClipboardKind::Text && paste_plain
        || kind == ClipboardKind::Files && paste_files_as_path
}

/// Counts a copy / paste from history as a reuse when the setting says so.
async fn mark_item_reused_if_enabled(
    app: &AppHandle,
    pool: &SqlitePool,
    id: &str,
    kind: ClipboardKind,
) -> Result<()> {
    let settings = app.state::<SettingsStore>().snapshot();
    if !settings.clipboard.content.update_on_reuse {
        return Ok(());
    }

    increment_item_use_count(pool, id).await?;
    if let Err(err) = app.emit(
        CLIPBOARD_UPDATED_EVENT,
        serde_json::json!({
            "id": id,
            "kind": kind,
            "deduplicated": true,
        }),
    ) {
        log::warn!("emit {CLIPBOARD_UPDATED_EVENT} after item reuse failed: {err}");
    }

    Ok(())
}

/// Hides the shelf after a copy from history when set; a window the user pinned stays.
fn hide_clipboard_window_after_copy(app: &AppHandle) {
    if window::is_clipboard_window_pinned() {
        return;
    }

    if let Err(err) = window::hide_window(app, CLIPBOARD_WINDOW_LABEL) {
        log::warn!("hide clipboard window after copy failed: {err:?}");
    }
}

/// List query (thin wrapper): missing arguments use the Rust defaults (limit=20, offset=0,
/// updatedAtDesc);
/// a non-empty `keyword` makes `query_items` use FTS5.
/// Returns a [`ClipboardItemPage`]: the page + the total under the same filter + `hasMore`,
/// so one IPC gives the frontend the list, the footer total and whether more pages exist.
/// It also resolves `source_app_icon_file` to an absolute `source_app_icon_path`,
/// so the frontend does not need `get_clipboard_app_icon_path`.
#[tauri::command]
pub async fn list_clipboard_items(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    image_store: State<'_, ImageStore>,
    app_icon_store: State<'_, AppIconStore>,
    file_icon_store: State<'_, FileIconStore>,
    query: Option<ClipboardItemQuery>,
) -> Result<ClipboardItemPage> {
    let pool = db.pool().await;
    let q = query.unwrap_or_default();
    let (mut items, total) = crate::db::items::query_items_page(&pool, &q).await?;
    let now = Local::now();
    let settings = app.state::<SettingsStore>().snapshot();
    let file_entry_limit = settings.clipboard.display.file_entry_limit();
    let redact_sensitive = settings.clipboard.sensitive.redact_secrets;
    for item in &mut items {
        attach_image_thumbnail_path(&image_store, item).await?;
        attach_source_app_icon_path(&app_icon_store, item);
        attach_file_entries(&pool, &file_icon_store, item, file_entry_limit).await?;
        allow_file_image_preview(&app, item);
        crate::clipboard::link_preview::attach(&app, &pool, item).await;
        attach_color_preview(item);
        attach_display_created_at(item, &now);
        redact_sensitive_list_item(item, redact_sensitive);
        item.available_actions = compute_available_actions(item);
    }
    let has_more = q.offset + (items.len() as i64) < total;
    Ok(ClipboardItemPage {
        list: items,
        total,
        has_more,
    })
}

/// Single-item query: after `clipboard://updated` the frontend fetches one item by id,
/// instead of refetching the page. Missing → `None`, the frontend degrades.
///
/// It deliberately uses the list view (text content emptied) to cut like the list query;
/// writeback / preview, which need the full content, have their own commands.
#[tauri::command]
pub async fn get_clipboard_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    image_store: State<'_, ImageStore>,
    app_icon_store: State<'_, AppIconStore>,
    file_icon_store: State<'_, FileIconStore>,
    id: String,
) -> Result<Option<ClipboardItem>> {
    let pool = db.pool().await;
    let mut item = find_item_for_list_by_id(&pool, &id).await?;
    if let Some(item) = item.as_mut() {
        let settings = app.state::<SettingsStore>().snapshot();
        let file_entry_limit = settings.clipboard.display.file_entry_limit();
        let redact_sensitive = settings.clipboard.sensitive.redact_secrets;
        attach_image_thumbnail_path(&image_store, item).await?;
        attach_source_app_icon_path(&app_icon_store, item);
        attach_file_entries(&pool, &file_icon_store, item, file_entry_limit).await?;
        allow_file_image_preview(&app, item);
        crate::clipboard::link_preview::attach(&app, &pool, item).await;
        attach_color_preview(item);
        attach_display_created_at(item, &Local::now());
        redact_sensitive_list_item(item, redact_sensitive);
        item.available_actions = compute_available_actions(item);
    }
    Ok(item)
}

/// Lets the webview load the image file a single-image files card shows as its preview.
///
/// The asset protocol only serves Plico's resources dir. A copied image file lives anywhere on
/// disk, so it is allowed one file at a time, and only once the user copied it into the history
/// and the card is about to show it; the rest of the disk stays closed.
fn allow_file_image_preview(app: &AppHandle, item: &ClipboardItem) {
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

    if let Err(err) = app.asset_protocol_scope().allow_file(&entry.path) {
        log::warn!("allow image preview for a copied file failed: {err}");
    }
}

/// Adds the thumbnail's absolute path to image items, ready for the frontend to render.
/// Old bad data (not `<hash>.png`) or a failed thumbnail gives `None`, the list still returns.
async fn attach_image_thumbnail_path(store: &ImageStore, item: &mut ClipboardItem) -> Result<()> {
    if item.kind != ClipboardKind::Image {
        return Ok(());
    }

    if validate_image_file_name(&item.content).is_err() {
        item.image_thumbnail_path = None;
        return Ok(());
    }

    let file_name = item.content.clone();
    let thumb_path = store.thumbnail_path(&file_name);
    let thumb_exists = thumb_path.exists();

    let immediate_path = if thumb_exists {
        thumb_path
    } else {
        store.origin_path(&file_name)
    };

    item.image_thumbnail_path = immediate_path.to_str().map(str::to_owned);

    // A missing thumbnail is warmed up in the background, so scaling a big image never delays the
    // list / single-item query.
    if !thumb_exists {
        let store = store.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(err) = store.ensure_thumbnail(&file_name) {
                log::warn!("ensure image thumbnail failed for {:?}: {err}", file_name);
            }
        });
    }

    Ok(())
}

/// Resolves `clipboard_apps.icon_file` to an absolute path in
/// [`ClipboardItem::source_app_icon_path`];
/// a failed UTF-8 conversion gives `None` (the frontend falls back to an initial).
fn attach_source_app_icon_path(store: &AppIconStore, item: &mut ClipboardItem) {
    item.source_app_icon_path = item
        .source_app_icon_file
        .as_deref()
        .and_then(|name| store.icon_path(name).to_str().map(str::to_owned));
}

/// Turns a source-app DB model into the view model the Preferences list renders.
fn build_clipboard_app_view(store: &AppIconStore, app: ClipboardApp) -> ClipboardAppView {
    let icon_path = app
        .icon_file
        .as_deref()
        .and_then(|name| store.icon_path(name).to_str().map(str::to_owned));

    ClipboardAppView {
        id: app.id,
        name: app.name,
        icon_file: app.icon_file,
        icon_path,
        platform: app.platform,
        created_at: app.created_at,
        updated_at: app.updated_at,
    }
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

/// Masks sensitive text: each line keeps a few characters at both ends, stars in between.
pub(crate) fn mask_sensitive_text(text: &str) -> String {
    text.split('\n')
        .map(mask_sensitive_line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Masks one line; short text is replaced entirely, longer text keeps 4 characters at each end.
fn mask_sensitive_line(line: &str) -> String {
    const VISIBLE_EDGE_CHARS: usize = 4;
    const MAX_MASK_CHARS: usize = 8;

    let chars: Vec<char> = line.chars().collect();
    let len = chars.len();
    if len == 0 {
        return String::new();
    }
    if len <= VISIBLE_EDGE_CHARS * 2 {
        return "*".repeat(len);
    }

    let head = chars[..VISIBLE_EDGE_CHARS].iter().collect::<String>();
    let tail = chars[len - VISIBLE_EDGE_CHARS..].iter().collect::<String>();
    let mask_len = (len - VISIBLE_EDGE_CHARS * 2).min(MAX_MASK_CHARS);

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
fn preview_text(item: &ClipboardItem, redact_sensitive: bool) -> String {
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
/// today → `HH:mm:ss`, this year → `MM-DD HH:mm`, earlier → `YYYY-MM-DD HH:mm`.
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
/// The frontend only maps each action to `MenuItemOptions` (label + shortcut)
/// and no longer decides rules such as "can it open a link / can the file be revealed".
fn compute_available_actions(item: &ClipboardItem) -> Vec<ClipboardAction> {
    let mut actions = Vec::with_capacity(10);

    actions.push(ClipboardAction::Paste);

    match item.kind {
        ClipboardKind::Text => actions.push(ClipboardAction::PasteAsPlainText),
        ClipboardKind::Files => actions.push(ClipboardAction::PasteAsPath),
        ClipboardKind::Image => {}
    }

    actions.push(ClipboardAction::Copy);
    if item.kind == ClipboardKind::Image {
        actions.push(ClipboardAction::SaveImage);
    }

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
    if item.kind == ClipboardKind::Text {
        actions.push(ClipboardAction::EditText);
    }
    actions.push(ClipboardAction::EditNote);
    actions.push(ClipboardAction::Delete);

    actions
}

/// Default file name in the "save image as" dialog.
fn default_saved_image_file_name(item: &ClipboardItem) -> String {
    let local = item.created_at.with_timezone(&Local);

    format!("Plico-image-{}.png", local.format("%Y%m%d-%H%M%S"))
}

/// The save dialog takes focus for a moment; meanwhile the shelf does not auto-hide on blur /
/// outside clicks.
struct ClipboardAutoHideSuspendGuard;

impl ClipboardAutoHideSuspendGuard {
    fn new() -> Self {
        window::set_clipboard_window_auto_hide_suspended(true);

        Self
    }
}

impl Drop for ClipboardAutoHideSuspendGuard {
    fn drop(&mut self) {
        window::set_clipboard_window_auto_hide_suspended(false);
    }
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
    item.files_preview_kind = Some(match item.file_entries.as_deref() {
        Some([only]) if only.is_image && only.exists => {
            crate::db::models::FilesPreviewKind::ImagePreview
        }
        _ => crate::db::models::FilesPreviewKind::List,
    });
    Ok(())
}

/// Turns a full `ClipboardItem` into the preview window's light data model.
async fn build_clipboard_preview_payload(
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

    match item.kind {
        ClipboardKind::Text => {
            text = Some(preview_text(&item, redact_sensitive));
        }
        ClipboardKind::Image => {
            validate_image_file_name(&item.content)?;
            let path = image_store.origin_path(&item.content);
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
    let platform = if cfg!(target_os = "macos") {
        Platform::Macos
    } else {
        Platform::Windows
    };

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
        let icon_path = file_icon_store.icon_path(&icon_file);
        if icon_path.exists() {
            return Ok((icon_path.to_str().map(str::to_owned), exists));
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
    .map_err(|err| AppError::Clipboard(format!("icon extract task join failed: {err}")))?;

    let Some(png) = png_bytes else {
        return Ok((None, exists));
    };

    let icon_file = file_icon_store.store(&png)?;
    crate::db::file_icons::upsert_icon(pool, &cache_key, platform, &icon_file).await?;

    let icon_path = file_icon_store.icon_path(&icon_file);
    Ok((icon_path.to_str().map(str::to_owned), exists))
}

/// Source apps for a list of ids, so the frontend fills icons/names for its cards at once.
#[tauri::command]
pub async fn list_clipboard_apps(
    db: State<'_, DatabaseState>,
    ids: Vec<String>,
) -> Result<Vec<crate::db::models::ClipboardApp>> {
    let pool = db.pool().await;
    crate::db::apps::list_apps_by_ids(&pool, &ids).await
}

/// Apps that can be filtered: the ones known to the DB plus the running apps found now.
#[tauri::command]
pub async fn list_all_apps(
    app_icon_store: State<'_, AppIconStore>,
    db: State<'_, DatabaseState>,
    registry: State<'_, AppsRegistry>,
) -> Result<Vec<ClipboardAppView>> {
    let pool = db.pool().await;
    let running_apps = refresh_running_apps(registry.inner().clone()).await?;
    let known_apps = crate::db::apps::list_all_apps(&pool).await?;
    let mut apps = merge_clipboard_apps(known_apps, running_apps);

    sort_clipboard_apps(&mut apps);
    Ok(apps
        .into_iter()
        .map(|app| build_clipboard_app_view(&app_icon_store, app))
        .collect())
}

/// Apps that have items in the history, for the app filter chip.
#[tauri::command]
pub async fn list_history_apps(
    app_icon_store: State<'_, AppIconStore>,
    db: State<'_, DatabaseState>,
) -> Result<Vec<ClipboardAppView>> {
    let pool = db.pool().await;
    let apps = crate::db::apps::list_apps_with_items(&pool).await?;

    Ok(apps
        .into_iter()
        .map(|app| build_clipboard_app_view(&app_icon_store, app))
        .collect())
}

/// Adds an app the user picked by path to the source-app registry.
#[tauri::command]
pub async fn add_clipboard_app_from_path(
    app_icon_store: State<'_, AppIconStore>,
    registry: State<'_, AppsRegistry>,
    path: String,
) -> Result<ClipboardAppView> {
    let app = add_app_from_path(registry.inner().clone(), path).await?;

    Ok(build_clipboard_app_view(&app_icon_store, app))
}

/// Deletes source apps no history item refers to, usually when apps added by hand or by default
/// leave the ignore list.
#[tauri::command]
pub async fn delete_unreferenced_clipboard_apps(
    registry: State<'_, AppsRegistry>,
    ids: Vec<String>,
) -> Result<Vec<String>> {
    delete_unreferenced_apps(registry.inner().clone(), ids).await
}

/// Merges the apps known to the DB with the running ones; for the same id the DB row wins.
fn merge_clipboard_apps(
    known_apps: Vec<ClipboardApp>,
    running_apps: Vec<ClipboardApp>,
) -> Vec<ClipboardApp> {
    let mut merged = HashMap::with_capacity(known_apps.len() + running_apps.len());

    for app in running_apps {
        merged.insert(app.id.clone(), app);
    }
    for mut app in known_apps {
        if app.icon_file.is_none() {
            app.icon_file = merged
                .get(&app.id)
                .and_then(|running| running.icon_file.clone());
        }
        merged.insert(app.id.clone(), app);
    }

    merged.into_values().collect()
}

/// Sorts source apps by name, then id (stable).
fn sort_clipboard_apps(apps: &mut [ClipboardApp]) {
    apps.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
}

/// Normalizes a pinboard name before saving: trimmed, with a length limit.
fn normalize_group_name(name: &str) -> Result<String> {
    let normalized = name.trim();
    if normalized.is_empty() {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::PinboardNameEmpty).to_owned(),
        ));
    }

    if normalized.chars().count() > MAX_GROUP_NAME_CHARS {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::PinboardNameTooLong).to_owned(),
        ));
    }

    Ok(normalized.to_owned())
}

/// Normalizes a pinboard icon; empty falls back to the default preset, custom SVG gets basic checks.
fn normalize_group_icon(icon: &str) -> Result<String> {
    let normalized = icon.trim();
    if normalized.is_empty() {
        return Ok(DEFAULT_CLIPBOARD_GROUP_ICON.to_owned());
    }

    if normalized.len() > MAX_GROUP_ICON_BYTES {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgTooLarge).to_owned(),
        ));
    }

    if normalized.starts_with("<svg") {
        normalize_group_svg(normalized)?;
    }

    Ok(normalized.to_owned())
}

/// Accepts `#RRGGBB` (any case, stored lowercase); empty means no color.
fn normalize_group_color(color: Option<&str>) -> Result<Option<String>> {
    let Some(color) = color.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };

    let valid = color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return Err(AppError::Clipboard(format!(
            "invalid pinboard color: {color}"
        )));
    }

    Ok(Some(color.to_ascii_lowercase()))
}

/// Basic shape checks for a custom SVG icon.
fn normalize_group_svg(icon: &str) -> Result<()> {
    let normalized = icon.trim_start();
    if !normalized.starts_with("<svg") {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgInvalid).to_owned(),
        ));
    }

    let lower = normalized.to_ascii_lowercase();
    if lower.contains("<script") || lower.contains("<foreignobject") {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgUnsafe).to_owned(),
        ));
    }

    Ok(())
}

/// Broadcasts a pinboard change so open windows refresh their pinboard list.
fn emit_clipboard_groups_updated(app: &AppHandle) {
    if let Err(err) = app.emit(CLIPBOARD_GROUPS_UPDATED_EVENT, ()) {
        log::warn!("emit clipboard groups updated failed: {err}");
    }
}

/// Lists all pinboards (thin wrapper), for the frontend's tab bar.
/// Ordered by `sort_order` ascending, then by `created_at`.
#[tauri::command]
pub async fn list_clipboard_groups(db: State<'_, DatabaseState>) -> Result<Vec<ClipboardGroup>> {
    let pool = db.pool().await;
    crate::db::groups::list_groups(&pool).await
}

/// Creates a custom pinboard.
#[tauri::command]
pub async fn create_clipboard_group(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    input: ClipboardGroupInput,
) -> Result<ClipboardGroup> {
    let pool = db.pool().await;
    let name = normalize_group_name(&input.name)?;
    let icon = normalize_group_icon(&input.icon)?;
    let color = normalize_group_color(input.color.as_deref())?;
    let now = Utc::now();
    let group = ClipboardGroup {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        icon,
        color,
        is_hidden: input.is_hidden,
        sort_order: crate::db::groups::next_group_sort_order(&pool).await?,
        created_at: now,
        updated_at: now,
    };

    crate::db::groups::insert_group(&pool, &group).await?;
    emit_clipboard_groups_updated(&app);

    Ok(group)
}

/// Updates a custom pinboard's name, icon and visibility.
#[tauri::command]
pub async fn update_clipboard_group(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
    input: ClipboardGroupInput,
) -> Result<()> {
    let pool = db.pool().await;
    let name = normalize_group_name(&input.name)?;
    let icon = normalize_group_icon(&input.icon)?;
    let color = normalize_group_color(input.color.as_deref())?;

    crate::db::groups::update_group(&pool, &id, &name, &icon, color.as_deref(), input.is_hidden)
        .await?;
    emit_clipboard_groups_updated(&app);

    Ok(())
}

/// Updates the order and visibility of the custom pinboards in one go.
#[tauri::command]
pub async fn update_clipboard_groups_layout(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    input: ClipboardGroupLayoutInput,
) -> Result<()> {
    let pool = db.pool().await;

    crate::db::groups::update_group_layout(&pool, &input.order, &input.visible_ids).await?;
    emit_clipboard_groups_updated(&app);

    Ok(())
}

/// Deletes a custom pinboard.
#[tauri::command]
pub async fn delete_clipboard_group(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<()> {
    let pool = db.pool().await;

    crate::db::groups::delete_group(&pool, &id).await?;
    emit_clipboard_groups_updated(&app);

    Ok(())
}

/// Reads an SVG file the user picked in the Tauri dialog, to save it as a pinboard icon.
#[tauri::command]
pub async fn import_clipboard_group_svg(path: String) -> Result<String> {
    let path = Path::new(&path);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension != "svg" {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgPickFile).to_owned(),
        ));
    }

    let bytes = std::fs::read(path).map_err(|err| {
        AppError::Clipboard(format!(
            "{}: {err}",
            crate::i18n::text(crate::i18n::commands::Key::SvgReadFailed)
        ))
    })?;
    if bytes.len() > MAX_GROUP_ICON_BYTES {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgTooLarge).to_owned(),
        ));
    }

    let icon = String::from_utf8(bytes).map_err(|_| {
        AppError::Clipboard(crate::i18n::text(crate::i18n::commands::Key::SvgNotUtf8).to_owned())
    })?;
    normalize_group_svg(&icon)?;

    Ok(icon)
}

/// Toggles favorite (thin wrapper). The frontend updates optimistically; no new state is
/// returned,
/// on failure the frontend rolls back / refetches the item.
#[tauri::command]
pub async fn toggle_clipboard_item_favorite(
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<bool> {
    let pool = db.pool().await;
    crate::db::items::toggle_item_favorite(&pool, &id).await
}

/// Toggles pinned (thin wrapper). `updated_at` is not touched, so the recent-use order stays.
#[tauri::command]
pub async fn toggle_clipboard_item_pinned(
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<bool> {
    let pool = db.pool().await;
    crate::db::items::toggle_item_pinned(&pool, &id).await
}

/// Deletes one item, keeping it restorable for a few seconds (undo). Image files are removed only
/// when the undo window expires.
#[tauri::command]
pub async fn delete_clipboard_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<()> {
    let pool = db.pool().await;
    crate::clipboard::trash::delete_with_undo(&app, &pool, &id).await
}

/// Restores the most recently deleted item (Ctrl+Z in the shelf). Returns its id, or `None`.
#[tauri::command]
pub async fn restore_deleted_clipboard_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
) -> Result<Option<String>> {
    let pool = db.pool().await;
    crate::clipboard::trash::restore_last(&app, &pool).await
}

/// Clears the whole history and deletes its image files, then broadcasts a list refresh.
#[tauri::command]
pub async fn clear_clipboard_items(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    store: State<'_, ImageStore>,
    delete_favorites: bool,
    delete_pinned: bool,
) -> Result<u64> {
    let pool = db.pool().await;
    let outcome = clear_items(&pool, delete_favorites, delete_pinned).await?;

    for file_name in &outcome.image_files {
        if let Err(err) = store.remove(file_name) {
            log::warn!("remove cleared image {file_name} failed: {err}");
        }
    }

    if let Err(err) = app.emit(
        CLIPBOARD_UPDATED_EVENT,
        serde_json::json!({
            "cleanup": outcome.removed,
        }),
    ) {
        log::warn!("emit {CLIPBOARD_UPDATED_EVENT} after clear failed: {err}");
    }

    Ok(outcome.removed)
}

/// Updates the note (thin wrapper). `note = None` or an empty string clears it; empty becomes
/// None,
/// so "no note" has one form in the DB (NULL) and filters / display need no second rule.
///
/// Note update result: the normalized note (trimmed; only spaces gives `None`) + whether
/// auto-favorite fired.
/// The frontend copies `note` into its mirror, so typing `   ` cannot leave a non-empty mirror
/// over a NULL in the DB.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNoteResult {
    pub note: Option<String>,
    pub auto_favorited: bool,
}

/// Writes the note; Rust trims it and turns an empty string into NULL.
/// auto-favorite: writing a non-empty note with `settings.clipboard.content.autoFavorite` on
/// also sets `is_favorite` (no change when already a favorite; clearing the note does nothing).
#[tauri::command]
pub async fn update_clipboard_item_note(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
    note: Option<String>,
) -> Result<UpdateNoteResult> {
    let pool = db.pool().await;
    let normalized = note.as_deref().and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });
    crate::db::items::update_item_note(&pool, &id, normalized).await?;

    let mut auto_favorited = false;
    if normalized.is_some() {
        let auto_favorite = app
            .try_state::<crate::settings::SettingsStore>()
            .map(|s| s.snapshot().clipboard.content.auto_favorite)
            .unwrap_or(false);
        if auto_favorite {
            crate::db::items::mark_item_favorite(&pool, &id).await?;
            auto_favorited = true;
        }
    }
    Ok(UpdateNoteResult {
        note: normalized.map(str::to_owned),
        auto_favorited,
    })
}

/// Full plain text of a text item for the editor (the list only carries the summary). Refused for
/// sensitive items while secrets are masked, so the editor never shows a masked secret in clear.
#[tauri::command]
pub async fn get_clipboard_item_text(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<String> {
    let pool = db.pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .filter(|item| item.kind == ClipboardKind::Text)
        .ok_or_else(|| AppError::Clipboard(format!("text item not found: {id}")))?;

    let redact = app
        .state::<SettingsStore>()
        .snapshot()
        .clipboard
        .sensitive
        .redact_secrets;
    if redact && item.is_sensitive {
        return Err(AppError::Clipboard(
            crate::i18n::commands::label(
                crate::i18n::current_language(&app),
                crate::i18n::commands::Key::EditSensitiveMasked,
            )
            .to_owned(),
        ));
    }

    Ok(preview_text(&item, false))
}

/// Saves text the user edited and returns the refreshed card. Empty text is refused.
#[tauri::command]
pub async fn update_clipboard_item_text(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    image_store: State<'_, ImageStore>,
    app_icon_store: State<'_, AppIconStore>,
    file_icon_store: State<'_, FileIconStore>,
    id: String,
    text: String,
) -> Result<Option<ClipboardItem>> {
    if text.trim().is_empty() {
        return Err(AppError::Clipboard(
            crate::i18n::commands::label(
                crate::i18n::current_language(&app),
                crate::i18n::commands::Key::EditedTextEmpty,
            )
            .to_owned(),
        ));
    }

    {
        let pool = db.pool().await;
        let fields = crate::clipboard::ingest::edited_text_fields(&text);
        crate::db::items::update_item_text(&pool, &id, &fields).await?;
    }

    get_clipboard_item(app, db, image_store, app_icon_store, file_icon_store, id).await
}

/// Sets the item's pinboard; the pinboard id comes from the context menu's live pinboard list.
#[tauri::command]
pub async fn update_clipboard_item_group(
    db: State<'_, DatabaseState>,
    id: String,
    group_id: String,
) -> Result<()> {
    let pool = db.pool().await;
    let exists = crate::db::groups::list_groups(&pool)
        .await?
        .iter()
        .any(|group| group.id == group_id);
    if !exists {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::PinboardMissing).to_owned(),
        ));
    }

    crate::db::items::update_item_group(&pool, &id, Some(&group_id)).await
}

/// Adds the item to a pinboard, or removes it if it is already there. Returns whether the item is
/// in the pinboard afterwards. An item can belong to several pinboards.
#[tauri::command]
pub async fn toggle_clipboard_item_group(
    db: State<'_, DatabaseState>,
    id: String,
    group_id: String,
) -> Result<bool> {
    let pool = db.pool().await;

    crate::db::groups::toggle_item_group(&pool, &id, &group_id).await
}

/// Opens an item's URL: takes the full `content` by `id`, trims it and opens it in the default
/// browser / mail client.
/// `mailto = true` adds the `mailto:` prefix, for the context menu's "send email".
/// Text items only; for files items callers use `reveal_clipboard_item`.
#[tauri::command]
pub async fn open_clipboard_item_link(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
    mailto: bool,
) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;

    let pool = db.pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .ok_or_else(|| AppError::Clipboard(format!("clipboard item not found: {id}")))?;

    let value = item.content.trim();
    if value.is_empty() {
        return Ok(());
    }

    let url = if mailto {
        format!("mailto:{value}")
    } else if value.starts_with("www.") {
        format!("https://{value}")
    } else {
        value.to_owned()
    };

    // `file://` and other schemes would let "open link" launch a file or reach a network share.
    if !is_openable_link(&url) {
        return Err(AppError::Clipboard(
            crate::i18n::commands::label(
                crate::i18n::current_language(&app),
                crate::i18n::commands::Key::ExternalUrlUnsupported,
            )
            .to_owned(),
        ));
    }

    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|err| AppError::Clipboard(err.to_string()))
}

/// Links "open link" may hand to the system: web pages and e-mail addresses only.
fn is_openable_link(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// Shows the item's file in the system file manager: the first path of a files item, or the
/// trimmed text of a text item (subKind=path).
#[tauri::command]
pub async fn reveal_clipboard_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;

    let pool = db.pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .ok_or_else(|| AppError::Clipboard(format!("clipboard item not found: {id}")))?;

    let target = if item.kind == ClipboardKind::Files {
        item.content
            .split('\n')
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .to_owned()
    } else {
        item.content.trim().to_owned()
    };

    if target.is_empty() {
        return Ok(());
    }

    app.opener()
        .reveal_item_in_dir(&target)
        .map_err(|err| AppError::Clipboard(err.to_string()))
}

/// Checks an image file name: a single-level `<name>.png`, no path separators / parent references.
fn validate_image_file_name(file_name: &str) -> Result<()> {
    let invalid = file_name.is_empty()
        || file_name.contains('/')
        || file_name.contains('\\')
        || file_name.contains("..")
        || !file_name.ends_with(".png");

    if invalid {
        return Err(AppError::Clipboard(format!(
            "invalid image file name: {file_name:?}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::items::content_hash;
    use crate::db::models::Platform;
    use chrono::Utc;

    fn text_item(sub_kind: Option<ClipboardSubKind>, is_sensitive: bool) -> ClipboardItem {
        let content = "<b>secret</b>".to_owned();

        ClipboardItem {
            id: "item".to_owned(),
            kind: ClipboardKind::Text,
            sub_kind,
            group_id: None,
            source_app_id: None,
            content_hash: content_hash(ClipboardKind::Text, &content),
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
            is_sensitive,
            platform: Platform::Macos,
            note: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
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
    fn copy_plain_default_only_affects_text_items() {
        assert!(should_write_plain_for_copy(
            false,
            ClipboardKind::Text,
            true
        ));
        assert!(!should_write_plain_for_copy(
            false,
            ClipboardKind::Files,
            true
        ));
        assert!(!should_write_plain_for_copy(
            false,
            ClipboardKind::Image,
            true
        ));
        assert!(!should_write_plain_for_copy(
            false,
            ClipboardKind::Text,
            false
        ));
    }

    #[test]
    fn force_plain_copy_overrides_item_kind() {
        assert!(should_write_plain_for_copy(
            true,
            ClipboardKind::Files,
            false
        ));
        assert!(should_write_plain_for_copy(
            true,
            ClipboardKind::Image,
            false
        ));
    }

    #[test]
    fn combine_text_items_joins_plain_text_in_order() {
        let mut first = text_item(Some(ClipboardSubKind::Html), false);
        first.content = "<b>one</b>".to_owned();
        first.search_text = Some("one".to_owned());
        let mut second = text_item(None, false);
        second.content = "two".to_owned();

        let combined = combine_text_items(&[first, second]);

        assert_eq!(combined.content, "one\ntwo");
        assert_eq!(combined.sub_kind, None);
        assert_eq!(combined.search_text, None);
    }

    #[test]
    fn paste_plain_defaults_follow_item_kind() {
        assert!(should_write_plain_for_paste(
            false,
            ClipboardKind::Text,
            true,
            false,
        ));
        assert!(should_write_plain_for_paste(
            false,
            ClipboardKind::Files,
            false,
            true,
        ));
        assert!(!should_write_plain_for_paste(
            false,
            ClipboardKind::Files,
            true,
            false,
        ));
        assert!(!should_write_plain_for_paste(
            false,
            ClipboardKind::Image,
            true,
            true,
        ));
    }

    #[test]
    fn force_plain_paste_overrides_item_kind() {
        assert!(should_write_plain_for_paste(
            true,
            ClipboardKind::Image,
            false,
            false,
        ));
    }

    #[test]
    fn only_web_and_mail_links_are_opened() {
        assert!(is_openable_link("https://example.com/a?b=c"));
        assert!(is_openable_link("HTTP://example.com"));
        assert!(is_openable_link("mailto:someone@example.com"));
        assert!(!is_openable_link("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_openable_link("file://server/share"));
        assert!(!is_openable_link("javascript:alert(1)"));
        assert!(!is_openable_link("ms-settings:privacy"));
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
            mask_sensitive_text("abcd1234xyz\nshort"),
            "abcd***4xyz\n*****"
        );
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
        let actions = compute_available_actions(&image_item());

        assert!(actions.contains(&ClipboardAction::SaveImage));
    }

    #[test]
    fn text_actions_do_not_include_save_image() {
        let actions = compute_available_actions(&text_item(None, false));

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
}
