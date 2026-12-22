//! Paste from history: write the item back to the clipboard, get the shelf out of the target
//! app's way, then send the system paste keys.
//!
//! The shelf is a non-activating panel (macOS NSPanel `nonactivating_panel` / Windows
//! `focusable=false`), so showing it never takes focus from the frontmost app. On macOS the panel
//! still becomes key window and would swallow a CGEvent ⌘V unless it hides (or resigns key, when
//! pinned) first.

use std::time::Duration;

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::transform::{self, PasteFormat, TransformError};
use super::write::write_png_image;
use super::{write_html_text, write_plain_text, write_to_clipboard, ImageStore, WritebackGuard};
use crate::core::{AppError, Result};
use crate::db::items::{find_item_by_id, increment_item_use_count, require_item};
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};
use crate::i18n::commands::Key as CommandKey;
use crate::settings::SettingsStore;
use crate::window;

/// Wait after hiding / resigning the shelf (and before taking key back). Both are dispatched
/// through `run_on_main_thread`, and from the context menu the main thread is still closing the
/// menu: without the wait the paste keys can reach the shelf's webview before it orders out.
const PANEL_SETTLE: Duration = Duration::from_millis(50);

/// Pause between two pastes of a multi-item paste, so the target app consumes each paste before
/// the clipboard is overwritten by the next item.
pub(crate) const MULTI_PASTE_GAP: Duration = Duration::from_millis(180);

/// How long "paste as" waits for keys still held from the shortcut that opened its menu
/// (⌥ / Alt+Enter), so the target app gets a plain ⌘V / Ctrl+V and not Ctrl+Alt+V (AltGr+V).
const PASTE_AS_MODIFIER_TIMEOUT: Duration = Duration::from_secs(2);

/// Pastes one history item into the frontmost app ("click an item → paste it").
pub async fn paste_item(
    app: &AppHandle,
    pool: &SqlitePool,
    store: &ImageStore,
    guard: &WritebackGuard,
    id: &str,
    plain: bool,
) -> Result<()> {
    if window::text_editor::is_open() {
        return window::text_editor::focus(app);
    }

    let item = require_item(pool, id).await?;

    let settings = app.state::<SettingsStore>().snapshot();
    let write_plain = should_write_plain_for_paste(
        plain,
        item.kind,
        settings.clipboard.content.paste_plain,
        settings.clipboard.content.paste_files_as_path,
    );

    write_to_clipboard(store, guard, &item, write_plain)?;
    mark_reused_if_enabled(app, pool, id, item.kind).await?;

    release_shelf(app, window::is_clipboard_window_pinned()).await;
    crate::keystroke::simulate_paste()?;

    if window::is_clipboard_window_pinned() {
        restore_pinned_shelf(app).await;
    }

    Ok(())
}

/// "Paste as…": converts text items, or images with recognized text, to `format` (see
/// [`super::transform`]) and pastes the result: plain text, plus HTML for rich text. `ids` is one
/// card or a multi-selection, in paste order. The
/// history keeps the original items; the converted text is a writeback, so it is not stored, and
/// the paste counts as a use of each original.
pub async fn paste_items_as(
    app: &AppHandle,
    pool: &SqlitePool,
    guard: &WritebackGuard,
    ids: &[String],
    format: PasteFormat,
) -> Result<()> {
    if window::text_editor::is_open() {
        return window::text_editor::focus(app);
    }

    let mut items = Vec::with_capacity(ids.len());
    let mut link_titles = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(item) = find_item_by_id(pool, id).await? else {
            log::warn!("paste as: clipboard item {id} not found, skipped");
            continue;
        };
        link_titles.push(if format == PasteFormat::MarkdownLink {
            link_preview_title(pool, &item.content).await
        } else {
            None
        });
        items.push(item);
    }
    if items.is_empty() {
        return Err(AppError::Clipboard(
            "no clipboard items to paste".to_owned(),
        ));
    }
    let used: Vec<(String, ClipboardKind)> = items
        .iter()
        .map(|item| (item.id.clone(), item.kind))
        .collect();

    let sensitive = items.iter().any(|item| item.is_sensitive);

    let converted = transform::transform_in_background(items, format, link_titles)
        .await
        .map_err(transform_error)?;

    if !crate::keystroke::wait_modifiers_released(PASTE_AS_MODIFIER_TIMEOUT).await {
        return Err(AppError::user(CommandKey::PasteAsKeysHeld));
    }

    match &converted.html {
        Some(html) => write_html_text(guard, &converted.text, html, sensitive)?,
        None => write_plain_text(guard, &converted.text, sensitive)?,
    }
    transform::remember_last_format(format);
    for (id, kind) in &used {
        mark_reused_if_enabled(app, pool, id, *kind).await?;
    }

    let pinned = window::is_clipboard_window_pinned();
    release_shelf(app, pinned).await;
    crate::keystroke::simulate_paste()?;

    if pinned {
        restore_pinned_shelf(app).await;
    }

    Ok(())
}

/// Pastes the QR code of a link item as an image. The history keeps the link; the image is a
/// writeback, so it is not stored, and the paste counts as a use of the link.
pub async fn paste_item_qr(
    app: &AppHandle,
    pool: &SqlitePool,
    guard: &WritebackGuard,
    id: &str,
) -> Result<()> {
    if window::text_editor::is_open() {
        return window::text_editor::focus(app);
    }

    let item = require_item(pool, id).await?;
    if item.sub_kind != Some(ClipboardSubKind::Url) {
        return Err(AppError::user(CommandKey::PasteAsUnavailable));
    }
    let png = super::qr::qr_png(&item.content)?;

    if !crate::keystroke::wait_modifiers_released(PASTE_AS_MODIFIER_TIMEOUT).await {
        return Err(AppError::user(CommandKey::PasteAsKeysHeld));
    }

    write_png_image(guard, png, item.is_sensitive)?;
    mark_reused_if_enabled(app, pool, id, item.kind).await?;

    let pinned = window::is_clipboard_window_pinned();
    release_shelf(app, pinned).await;
    crate::keystroke::simulate_paste()?;

    if pinned {
        restore_pinned_shelf(app).await;
    }

    Ok(())
}

/// The stored link-preview title of `url`, when a preview was fetched; never fetches.
pub(super) async fn link_preview_title(pool: &SqlitePool, url: &str) -> Option<String> {
    let hash = crate::db::link_previews::url_hash(url);
    match crate::db::link_previews::find_preview(pool, &hash).await {
        Ok(Some(row)) if row.status == "ok" => row.title,
        Ok(_) => None,
        Err(err) => {
            log::warn!("read link preview for paste as link failed: {err}");
            None
        }
    }
}

/// The user-readable cause of a failed conversion.
pub(super) fn transform_error(err: TransformError) -> AppError {
    let key = match err {
        TransformError::Unsupported => CommandKey::PasteAsUnavailable,
        TransformError::TooLarge => CommandKey::PasteAsTooLarge,
        TransformError::TooComplex => CommandKey::PasteAsTooComplex,
        TransformError::Busy | TransformError::Failed => CommandKey::PasteAsFailed,
    };

    AppError::user(key)
}

/// Pastes several items in the order given (multi-select). Text-only selections are joined with
/// newlines and pasted once; anything else (images, files, mixed) is pasted one item after another.
pub async fn paste_items(
    app: &AppHandle,
    pool: &SqlitePool,
    store: &ImageStore,
    guard: &WritebackGuard,
    ids: &[String],
    plain: bool,
) -> Result<()> {
    if window::text_editor::is_open() {
        return window::text_editor::focus(app);
    }

    let mut items = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(item) = find_item_by_id(pool, id).await? {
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
        mark_reused_if_enabled(app, pool, &item.id, item.kind).await?;
    }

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
        write_to_clipboard(store, guard, item, *write_plain)?;

        if index == 0 {
            release_shelf(app, pinned).await;
        }

        crate::keystroke::simulate_paste()?;

        if index + 1 < batches.len() {
            tokio::time::sleep(MULTI_PASTE_GAP).await;
        }
    }

    if pinned {
        restore_pinned_shelf(app).await;
    }

    Ok(())
}

/// Counts a copy / paste from history as a reuse when the setting says so.
pub(crate) async fn mark_reused_if_enabled(
    app: &AppHandle,
    pool: &SqlitePool,
    id: &str,
    kind: ClipboardKind,
) -> Result<()> {
    let settings = app.state::<SettingsStore>().snapshot();
    if !settings.clipboard.content.update_on_reuse {
        return Ok(());
    }

    increment_item_use_count(pool, id, chrono::Utc::now()).await?;
    super::updated::emit_updated(app, super::updated::ClipboardUpdated::reused(id, kind));

    Ok(())
}

/// Gets the shelf out of the paste's way: a pinned shelf stays visible but gives key focus back
/// to the frontmost app's window (macOS; the Windows shelf never takes focus), any other shelf
/// hides. Then waits [`PANEL_SETTLE`].
async fn release_shelf(app: &AppHandle, pinned: bool) {
    if pinned {
        #[cfg(target_os = "macos")]
        if let Err(err) = window::macos::resign_clipboard_panel_key(app) {
            log::warn!("resign clipboard panel key before paste failed: {err:?}");
        }
    } else if let Err(err) = window::hide_window_for_paste(app) {
        log::warn!("hide clipboard window before paste failed: {err:?}");
    }

    tokio::time::sleep(PANEL_SETTLE).await;
}

/// A pinned shelf takes key focus back after the paste, so the user can keep using the keyboard;
/// it waits [`PANEL_SETTLE`] first so the target app consumes ⌘V, or making the panel key would
/// pull it back. macOS only: the Windows shelf never takes focus.
async fn restore_pinned_shelf(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        tokio::time::sleep(PANEL_SETTLE).await;
        if let Err(err) = window::macos::make_clipboard_panel_key(app) {
            log::warn!("restore clipboard panel key after paste failed: {err:?}");
        }
    }

    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Joins text items into one plain-text item (one line per item, plain text preferred over
/// HTML / RTF source) for a single combined paste, sensitive when any of them is. `items` must be
/// non-empty.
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
    combined.is_sensitive = items.iter().any(|item| item.is_sensitive);

    combined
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{build_item, ClipboardPayload, TextPayload};

    fn text_item(store: &ImageStore, text: &str, html: Option<&str>) -> ClipboardItem {
        let payload = ClipboardPayload::Text(TextPayload {
            text: text.to_owned(),
            html: html.map(str::to_owned),
            rtf: None,
            editor_mode: None,
        });
        build_item(store, &payload).unwrap().unwrap()
    }

    #[test]
    fn combine_text_items_joins_plain_text_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = ImageStore::for_test(dir.path().join("clipboard-images"));
        let first = text_item(&store, "one", Some("<b>one</b>"));
        let second = text_item(&store, "two", None);

        let combined = combine_text_items(&[first, second]);

        assert_eq!(combined.content, "one\ntwo");
        assert_eq!(combined.sub_kind, None);
        assert_eq!(combined.search_text, None);
    }

    #[test]
    fn combine_text_items_is_sensitive_when_any_item_is() {
        let dir = tempfile::tempdir().unwrap();
        let store = ImageStore::for_test(dir.path().join("clipboard-images"));
        let ordinary = text_item(&store, "one", None);
        let mut secret = text_item(&store, "two", None);
        secret.is_sensitive = true;

        assert!(combine_text_items(&[ordinary.clone(), secret]).is_sensitive);
        assert!(!combine_text_items(&[ordinary.clone(), ordinary]).is_sensitive);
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
}
