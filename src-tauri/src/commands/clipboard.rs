//! Clipboard commands: list, write back / paste, edit, preview, images and icons, source apps.

use std::sync::Arc;

use chrono::{DateTime, Local, Utc};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::clipboard::card_text;
use crate::clipboard::transform::PasteFormat;
use crate::clipboard::view::{self, ClipboardPreviewPayload, ListView};
use crate::clipboard::{
    add_app_from_path, delete_unreferenced_apps, list_picker_apps, AppIconStore, AppsRegistry,
    FileIconStore, ImageStore, WritebackGuard,
};
use crate::core::{AppError, Result};
use crate::db::items::{find_item_by_id, find_item_for_list_by_id, require_item};
use crate::db::models::{
    ClipboardApp, ClipboardItem, ClipboardItemPage, ClipboardItemQuery, ClipboardKind,
    ClipboardSubKind, Platform,
};
use crate::db::DatabaseState;
use crate::settings::SettingsStore;
use crate::window::{self, CLIPBOARD_WINDOW_LABEL};

/// Opens a working copy of a history image and collects subsequent saves.
#[tauri::command]
pub async fn edit_clipboard_image(app: AppHandle, id: String) -> Result<()> {
    crate::clipboard::image_edit::open(app, id).await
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
    let item = require_item(&pool, &id).await?;

    if item.kind != ClipboardKind::Image {
        return Err(AppError::Clipboard(
            "selected item is not an image".to_owned(),
        ));
    }

    let source = store.origin_path(&item.content)?;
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
        .map_err(|err| {
            log::error!("save image task did not finish: {err}");
            AppError::clipboard(err)
        })?
        .map_err(|err| {
            log::warn!("save image: copy failed: {err}");
            AppError::clipboard(err)
        })?;

    target
        .to_str()
        .map(str::to_owned)
        .map(Some)
        .ok_or_else(|| AppError::Clipboard("save path is not valid utf-8".to_owned()))
}

/// A source app in the Preferences list: the DB model plus the icon's absolute path, ready to render.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardAppView {
    pub id: String,
    pub rule_match_key: String,
    pub name: String,
    pub icon_file: Option<String>,
    pub icon_path: Option<String>,
    pub platform: Platform,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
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
    let payload = view::preview_payload(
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
    let item = require_item(&pool, &id).await?;

    let settings = app.state::<SettingsStore>().snapshot();
    let write_plain =
        should_write_plain_for_copy(plain, item.kind, settings.clipboard.content.copy_plain);
    let hide_after_copy = settings.clipboard.content.copy_then_hide_window;

    crate::clipboard::write_to_clipboard(&store, guard.inner().as_ref(), &item, write_plain)?;
    crate::clipboard::paste::mark_reused_if_enabled(&app, &pool, &id, item.kind).await?;

    if hide_after_copy {
        hide_clipboard_window_after_copy(&app);
    }

    Ok(())
}

/// Copies the text recognized in an image (OCR) as plain text: the context menu's "copy text".
/// Hides the shelf afterwards when copying does.
#[tauri::command]
pub async fn copy_clipboard_item_text(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    guard: State<'_, Arc<WritebackGuard>>,
    id: String,
) -> Result<()> {
    let pool = db.pool().await;
    let Some(text) = crate::db::items::find_ocr_text(&pool, &id).await? else {
        return Err(AppError::Clipboard(
            crate::i18n::commands::label(
                crate::i18n::current_language(&app),
                crate::i18n::commands::Key::RecognizedTextMissing,
            )
            .to_owned(),
        ));
    };

    // Sensitive items have no recognized text to copy (`find_ocr_text`).
    crate::clipboard::write_plain_text(guard.inner().as_ref(), &text, false)?;

    if app
        .state::<SettingsStore>()
        .snapshot()
        .clipboard
        .content
        .copy_then_hide_window
    {
        hide_clipboard_window_after_copy(&app);
    }
    Ok(())
}

/// "Click an item → paste it": write back to the clipboard, hide the shelf, system paste.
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
    crate::clipboard::paste::paste_item(&app, &pool, store.inner(), guard.inner(), &id, plain).await
}

/// "Paste as…": converts items (one card or a multi-selection, in paste order) to `format` and
/// pastes the result; see [`crate::clipboard::paste::paste_items_as`].
#[tauri::command]
pub async fn paste_clipboard_items_as(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    guard: State<'_, Arc<WritebackGuard>>,
    ids: Vec<String>,
    format: PasteFormat,
) -> Result<()> {
    let pool = db.pool().await;
    crate::clipboard::paste::paste_items_as(&app, &pool, guard.inner(), &ids, format).await
}

/// Pastes the QR code of a link as an image; see [`crate::clipboard::paste::paste_item_qr`].
#[tauri::command]
pub async fn paste_clipboard_item_qr(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    guard: State<'_, Arc<WritebackGuard>>,
    id: String,
) -> Result<()> {
    let pool = db.pool().await;
    crate::clipboard::paste::paste_item_qr(&app, &pool, guard.inner(), &id).await
}

/// Pastes several items in the order given (multi-select); see [`crate::clipboard::paste`].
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
    crate::clipboard::paste::paste_items(&app, &pool, store.inner(), guard.inner(), &ids, plain)
        .await
}

/// Whether a copy writes plain text only; "copy as plain text" only applies to text items.
fn should_write_plain_for_copy(force_plain: bool, kind: ClipboardKind, copy_plain: bool) -> bool {
    force_plain || kind == ClipboardKind::Text && copy_plain
}

/// Hides the shelf after a copy from history when set; a window the user pinned stays.
fn hide_clipboard_window_after_copy(app: &AppHandle) {
    if window::is_clipboard_window_pinned() || window::text_editor::is_open() {
        return;
    }

    if let Err(err) = window::hide_window(app, CLIPBOARD_WINDOW_LABEL) {
        log::warn!("hide clipboard window after copy failed: {err:?}");
    }
}

/// The ids of the first `limit` items of the list view for `query` (⌘ / Ctrl+A), at most
/// [`MAX_SELECT_ALL_IDS`]; `offset` is ignored, the selection always starts at the first card.
#[tauri::command]
pub async fn list_clipboard_item_ids(
    db: State<'_, DatabaseState>,
    query: Option<ClipboardItemQuery>,
) -> Result<Vec<String>> {
    let pool = db.pool().await;
    let mut q = query.unwrap_or_default();
    q.limit = q.limit.clamp(1, MAX_SELECT_ALL_IDS);
    q.offset = 0;
    crate::db::items::query_item_ids(&pool, &q).await
}

/// The most cards ⌘ / Ctrl+A selects: what a multi-selection can be used for at most (the Paste
/// Stack takes up to the same number).
const MAX_SELECT_ALL_IDS: i64 = crate::paste_stack::MAX_STACK_ITEMS as i64;

/// List query (thin wrapper): missing arguments use the Rust defaults (limit=20, offset=0,
/// updatedAtDesc); a non-empty `keyword` makes `query_items` use FTS5. Returns a
/// [`ClipboardItemPage`]: the page + the total under the same filter + `hasMore`, so one IPC gives
/// the frontend the list, its total and whether more pages exist. It also resolves
/// `source_app_icon_file` to an absolute `source_app_icon_path`, so the frontend needs no extra app
/// icon lookup.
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
    let view = list_view(&app, &pool, &image_store, &app_icon_store, &file_icon_store);
    for item in &mut items {
        view.decorate(item).await?;
    }

    Ok(ClipboardItemPage {
        has_more: q.offset + (items.len() as i64) < total,
        list: items,
        total,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItemLocation {
    id: String,
    index: i64,
    offset: i64,
    page: ClipboardItemPage,
}

/// Resolves a card in copy order and returns a bounded page in the ordinary list projection.
#[tauri::command]
pub async fn locate_clipboard_history_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    image_store: State<'_, ImageStore>,
    app_icon_store: State<'_, AppIconStore>,
    file_icon_store: State<'_, FileIconStore>,
    id: String,
) -> Result<Option<HistoryItemLocation>> {
    let pool = db.pool().await;
    let Some(location) = crate::db::items::locate_history_item(&pool, &id).await? else {
        return Ok(None);
    };
    let crate::db::items::HistoryLocation {
        index,
        offset,
        total,
        mut items,
    } = location;
    let view = list_view(&app, &pool, &image_store, &app_icon_store, &file_icon_store);
    for item in &mut items {
        view.decorate(item).await?;
    }

    Ok(Some(HistoryItemLocation {
        id,
        index,
        offset,
        page: ClipboardItemPage {
            has_more: offset + (items.len() as i64) < total,
            list: items,
            total,
        },
    }))
}

/// Applies the current display and redaction settings to both kinds of list page.
fn list_view<'a>(
    app: &'a AppHandle,
    pool: &'a sqlx::SqlitePool,
    image_store: &'a ImageStore,
    app_icon_store: &'a AppIconStore,
    file_icon_store: &'a FileIconStore,
) -> ListView<'a> {
    let settings = app.state::<SettingsStore>().snapshot();
    ListView::new(
        app,
        pool,
        image_store,
        app_icon_store,
        file_icon_store,
        &settings,
    )
}

/// Makes the thumbnail of a listed image card that has none yet and returns its path; `None` when
/// the item is gone, not an image, or the thumbnail cannot be made.
#[tauri::command]
pub async fn ensure_image_thumbnail(
    db: State<'_, DatabaseState>,
    image_store: State<'_, ImageStore>,
    id: String,
) -> Result<Option<String>> {
    let pool = db.pool().await;
    view::ensure_list_thumbnail(&pool, &image_store, &id).await
}

/// Loads one item in the list view (text content cut like the list query) with the display
/// fields attached; `None` when it is gone. Used to return the card after a text edit.
async fn get_clipboard_item(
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
        ListView::new(
            &app,
            &pool,
            &image_store,
            &app_icon_store,
            &file_icon_store,
            &settings,
        )
        .decorate(item)
        .await?;
    }
    Ok(item)
}

/// Turns a source-app DB model into the view model the Preferences list renders.
fn build_clipboard_app_view(store: &AppIconStore, app: ClipboardApp) -> ClipboardAppView {
    let icon_path = app
        .icon_file
        .as_deref()
        .and_then(|name| store.icon_path(name))
        .and_then(|path| path.to_str().map(str::to_owned));

    ClipboardAppView {
        rule_match_key: crate::db::pinboard_rules::app_match_key(app.platform, &app.id),
        id: app.id,
        name: app.name,
        icon_file: app.icon_file,
        icon_path,
        platform: app.platform,
        created_at: app.created_at,
        updated_at: app.updated_at,
    }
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

/// Apps that can be filtered: the ones known to the DB, the running ones and the excluded ones.
#[tauri::command]
pub async fn list_all_apps(
    app_icon_store: State<'_, AppIconStore>,
    registry: State<'_, AppsRegistry>,
    settings: State<'_, SettingsStore>,
) -> Result<Vec<ClipboardAppView>> {
    let excluded_ids = settings.snapshot().clipboard.filters.excluded_app_ids;
    let apps = list_picker_apps(registry.inner().clone(), &excluded_ids).await?;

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

/// Toggles favorite (thin wrapper). The frontend updates optimistically; no new state is returned,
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
/// when the undo window expires. Refuses items the delete-protection settings protect;
/// `in_favorite_view` says whether the shelf shows the Favorites view.
#[tauri::command]
pub async fn delete_clipboard_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
    in_favorite_view: bool,
) -> Result<()> {
    crate::clipboard::trash::delete_with_undo(&app, &db, &id, in_favorite_view).await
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

/// Clears the history with its image files and link previews; items in a pinboard always stay
/// (thin wrapper).
#[tauri::command]
pub async fn clear_clipboard_items(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    delete_favorites: bool,
    delete_pinned: bool,
) -> Result<u64> {
    crate::clipboard::cleanup::clear(&app, &db, delete_favorites, delete_pinned).await
}

/// Updates the note (thin wrapper). `note = None` or an empty string clears it; empty becomes None,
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
    let item = editable_text_item(&app, &db, &id).await?;

    Ok(view::preview_text(&item, false))
}

/// The QR code of a link as an SVG, for its card; see [`crate::clipboard::qr`].
#[tauri::command]
pub async fn get_link_qr_svg(text: String) -> Result<String> {
    crate::clipboard::qr::card_svg(&text)
}

/// Opens the text editor window for a text item, with the same checks as
/// [`get_clipboard_item_text`], so a refusal is shown in the shelf before any window opens.
#[tauri::command]
pub async fn open_text_editor(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<()> {
    let item = editable_text_item(&app, &db, &id).await?;
    let rich_text = matches!(
        item.sub_kind,
        Some(ClipboardSubKind::Html | ClipboardSubKind::Rtf)
    );

    window::text_editor::open(&app, id, rich_text)
}

/// A text item the editor may show: refused when it is missing, not text, or a sensitive item
/// while secrets are masked.
async fn editable_text_item(
    app: &AppHandle,
    db: &DatabaseState,
    id: &str,
) -> Result<ClipboardItem> {
    let pool = db.pool().await;
    let item = require_item(&pool, id).await?;
    if item.kind != ClipboardKind::Text {
        log::warn!("item {id} is not text and cannot be edited");
        return Err(AppError::user(crate::i18n::commands::Key::ItemNotFound));
    }

    let redact = app
        .state::<SettingsStore>()
        .snapshot()
        .clipboard
        .sensitive
        .redact_secrets;
    if redact && item.is_sensitive {
        return Err(AppError::Clipboard(
            crate::i18n::commands::label(
                crate::i18n::current_language(app),
                crate::i18n::commands::Key::EditSensitiveMasked,
            )
            .to_owned(),
        ));
    }

    Ok(item)
}

/// What "Paste as" `format` would paste for one item, as a short plain-text excerpt for its card.
/// Changes nothing; see [`card_text::paste_format_excerpt`]. `on_purpose`: the user uncovered this
/// sensitive card to read it, so it works with redaction on; only the shelf may ask that.
#[tauri::command]
pub async fn preview_clipboard_item_as(
    webview: tauri::WebviewWindow,
    db: State<'_, DatabaseState>,
    settings: State<'_, SettingsStore>,
    id: String,
    format: PasteFormat,
    on_purpose: bool,
) -> Result<String> {
    let is_uncovered = on_purpose && webview.label() == CLIPBOARD_WINDOW_LABEL;
    let redact = settings.snapshot().clipboard.sensitive.redact_secrets && !is_uncovered;
    let pool = db.pool().await;
    card_text::paste_format_excerpt(&pool, &id, format, redact).await
}

/// The clear text of a sensitive card, cut like a summary, while the user holds it to read it: an
/// explicit gesture, so it works with redaction on. Only the shelf may ask; see
/// [`card_text::sensitive_excerpt`].
#[tauri::command]
pub async fn read_sensitive_clipboard_item(
    webview: tauri::WebviewWindow,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<String> {
    if webview.label() != CLIPBOARD_WINDOW_LABEL {
        log::warn!("read of a sensitive card refused: not the shelf window");
        return Err(AppError::user(crate::i18n::commands::Key::ItemNotFound));
    }

    let pool = db.pool().await;
    card_text::sensitive_excerpt(&pool, &id).await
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

    let item = get_clipboard_item(
        app.clone(),
        db,
        image_store,
        app_icon_store,
        file_icon_store,
        id,
    )
    .await?;

    if let Some(item) = &item {
        if let Err(err) = app.emit(crate::clipboard::CLIPBOARD_TEXT_EDITED_EVENT, item) {
            log::warn!("emit text edited failed: {err}");
        }
    }

    Ok(item)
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
    let item = require_item(&pool, &id).await?;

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

/// Opens a copied ticket's page at the address in the settings.
#[tauri::command]
pub async fn open_ticket(app: AppHandle, ticket: String) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;

    let address = app
        .state::<SettingsStore>()
        .snapshot()
        .clipboard
        .tickets
        .address;
    let Some(url) = crate::clipboard::ticket::ticket_url(&address, &ticket) else {
        return Err(AppError::Clipboard(
            crate::i18n::commands::label(
                crate::i18n::current_language(&app),
                crate::i18n::commands::Key::TicketAddressInvalid,
            )
            .to_owned(),
        ));
    };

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
    let item = require_item(&pool, &id).await?;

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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn only_web_and_mail_links_are_opened() {
        assert!(is_openable_link("https://example.com/a?b=c"));
        assert!(is_openable_link("HTTP://example.com"));
        assert!(is_openable_link("mailto:someone@example.com"));
        assert!(!is_openable_link("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_openable_link("file://server/share"));
        assert!(!is_openable_link("javascript:alert(1)"));
        assert!(!is_openable_link("ms-settings:privacy"));
    }
}
