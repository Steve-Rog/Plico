//! Drag commands: drag an item out of the shelf into other apps (OS-level drag-out).

use std::path::PathBuf;

use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, State};

use crate::clipboard::{icon_png, FileIconStore, ImageStore};
use crate::core::{AppError, Result};
use crate::db::items::find_item_by_id;
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind, Platform};
use crate::db::DatabaseState;
use crate::drag_out;
use crate::settings::{Language, SettingsStore};
use crate::window::{self, CLIPBOARD_WINDOW_LABEL};

/// Drag payload: one form per kind, then handed to the matching drag-out implementation.
enum DragPayload {
    /// File paths (Files / Image kind).
    Files(Vec<PathBuf>),
    /// Text. `plain` is always there; `html` / `rtf` one or none, by sub_kind (see ingest):
    /// - sub_kind=Html → content=HTML source, search_text=plain.
    /// - sub_kind=Rtf  → content=RTF source, search_text=plain.
    /// - otherwise     → content=plain.
    Text {
        plain: String,
        html: Option<String>,
        rtf: Option<String>,
    },
}

/// Drags an item out of the shelf as an OS drag.
///
/// Kinds:
/// - Files: the paths split from `content` by `\n`, deleted ones skipped.
/// - Image: the absolute path of `<hash>.png` from `ImageStore`, dragged as one file.
/// - Text: plain text (`public.utf8-plain-text` / `CF_UNICODETEXT`).
///
/// Platforms:
/// - macOS: `beginDraggingSession` must run on the main thread; `run_on_main_thread`,
///   fire-and-forget.
/// - Windows: `DoDragDrop` must run on the thread that owns the window (= Tauri main thread),
///   otherwise `QueryContinueDrag`
///   returns `DRAGDROP_S_CANCEL` at once; `run_on_main_thread` + `mpsc` wait for it here.
#[tauri::command]
pub async fn start_drag_clipboard_item(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    store: State<'_, ImageStore>,
    file_icon_store: State<'_, FileIconStore>,
    id: String,
) -> Result<()> {
    let pool = db.pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .ok_or_else(|| AppError::Clipboard(format!("clipboard item not found: {id}")))?;

    let lang = crate::i18n::current_language(&app);
    let payload = resolve_drag_payload(&item, &store, lang)?;

    let window = window::get_window(&app, CLIPBOARD_WINDOW_LABEL)?;

    let preview = build_preview(&item, &payload, &store, &file_icon_store, &pool).await;
    let mask_text = item.is_sensitive
        && app
            .state::<SettingsStore>()
            .snapshot()
            .clipboard
            .sensitive
            .redact_secrets;
    let ghost = ghost_source(&item, &payload, preview.clone(), lang, mask_text);
    drag_out::set_current_ghost(ghost.clone());
    let tracker =
        drag_out::tracker::DragTracker::start(&app, &window, item.id.clone(), Some(ghost))?;
    // The closure owns the tracker; if it never runs, this copy stops the poller and the overlay.
    let fallback_tracker = tracker.clone();

    #[cfg(target_os = "macos")]
    {
        let window = window.clone();
        app.run_on_main_thread(move || {
            if let Err(err) = dispatch_drag(&window, payload, preview, tracker.clone()) {
                log::error!("start drag (macos) failed: {err}");
                tracker.finish();
            }
        })
        .map_err(|err| {
            fallback_tracker.finish();
            AppError::Clipboard(format!("dispatch to main thread failed: {err}"))
        })?;
    }

    #[cfg(target_os = "windows")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let result = dispatch_drag(&window, payload, preview, tracker.clone());
            tracker.finish();
            let _ = tx.send(result);
        })
        .map_err(|err| {
            fallback_tracker.finish();
            AppError::Clipboard(format!("dispatch to main thread failed: {err}"))
        })?;

        rx.recv()
            .map_err(|err| AppError::Clipboard(format!("drag result channel closed: {err}")))??;
    }

    Ok(())
}

/// Hands the DragPayload to the matching drag_out::* implementation.
fn dispatch_drag(
    window: &tauri::WebviewWindow,
    payload: DragPayload,
    preview: Option<Vec<u8>>,
    tracker: drag_out::tracker::DragTracker,
) -> Result<()> {
    let on_end = move || tracker.finish();
    match payload {
        DragPayload::Files(paths) => drag_out::start_drag_files(window, paths, preview, on_end),
        DragPayload::Text { plain, html, rtf } => {
            drag_out::start_drag_text(window, plain, html, rtf, preview, on_end)
        }
    }
}

/// Resolves the item to one drag payload.
fn resolve_drag_payload(
    item: &ClipboardItem,
    store: &ImageStore,
    lang: Language,
) -> Result<DragPayload> {
    use crate::i18n::commands::Key;

    match item.kind {
        ClipboardKind::Files => {
            let paths: Vec<PathBuf> = item
                .content
                .split('\n')
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.exists())
                .collect();

            if paths.is_empty() {
                return Err(AppError::Clipboard(
                    crate::i18n::commands::label(lang, Key::DragSourceFilesMissing).to_string(),
                ));
            }
            Ok(DragPayload::Files(paths))
        }
        ClipboardKind::Image => {
            let path = store.origin_path(&item.content);
            if !path.exists() {
                return Err(AppError::Clipboard(
                    crate::i18n::commands::label(lang, Key::DragImageMissing).to_string(),
                ));
            }
            Ok(DragPayload::Files(vec![path]))
        }
        ClipboardKind::Text => {
            if item.content.is_empty() {
                return Err(AppError::Clipboard(
                    crate::i18n::commands::label(lang, Key::DragTextEmpty).to_string(),
                ));
            }
            // sub_kind (same as write.rs / ingest.rs): for Html/Rtf, content is the rich source
            // and search_text the OS plain text; for other sub_kinds (url/email/color/path/None)
            // content is the plain text.
            let (plain, html, rtf) = match item.sub_kind {
                Some(ClipboardSubKind::Html) => (
                    item.search_text
                        .clone()
                        .unwrap_or_else(|| item.content.clone()),
                    Some(item.content.clone()),
                    None,
                ),
                Some(ClipboardSubKind::Rtf) => (
                    item.search_text
                        .clone()
                        .unwrap_or_else(|| item.content.clone()),
                    None,
                    Some(item.content.clone()),
                ),
                _ => (item.content.clone(), None, None),
            };
            Ok(DragPayload::Text { plain, html, rtf })
        }
    }
}

/// The drag preview image (the drag must start at once, so every branch only reads cached files,
/// nothing is decoded / encoded):
/// - Image: the thumbnail [`ImageStore`] already wrote (longest side 300 px, made on the first
///   preview);
///   a hit is the image's own thumbnail, more telling than a generic PNG file icon.
/// - Files: looks up `file_type_icons` by the first path's
///   [`crate::clipboard::get_icon_cache_key`];
///   a hit reads [`FileIconStore`]'s cached PNG; a miss (rare: an extension not shown since start)
///   falls back to a one-off OS icon extraction with [`icon_png`] (256 px, like the cache), not
///   written to the DB.
/// - Text: None; the drag_out platform layer draws it from the text (so it is recognizable),
///   instead of falling back to the source app icon, which looks the same for every text.
async fn build_preview(
    item: &ClipboardItem,
    payload: &DragPayload,
    image_store: &ImageStore,
    file_icon_store: &FileIconStore,
    pool: &SqlitePool,
) -> Option<Vec<u8>> {
    match payload {
        DragPayload::Text { .. } => None,
        DragPayload::Files(paths) => {
            if matches!(item.kind, ClipboardKind::Image) {
                if let Some(bytes) = read_image_thumbnail(image_store, &item.content) {
                    return Some(shrink_drag_preview(bytes));
                }
                // No thumbnail (first drag, never previewed): fall back to the OS icon, do not
                // delay the drag.
            }
            read_cached_file_icon(pool, file_icon_store, &paths[0])
                .await
                .or_else(|| icon_png(&paths[0], None))
        }
    }
}

/// What the dragged card looks like next to the pointer: its type name and color (as on the shelf
/// cards), plus the start of the text or the thumbnail. With `mask_text` the text is shown masked,
/// as on the card of a sensitive item.
fn ghost_source(
    item: &ClipboardItem,
    payload: &DragPayload,
    preview: Option<Vec<u8>>,
    lang: Language,
    mask_text: bool,
) -> drag_out::tracker::GhostSource {
    let (title, tint) = match (item.sub_kind, item.kind) {
        (Some(ClipboardSubKind::Html), _) => ("HTML", 0x2563C9),
        (Some(ClipboardSubKind::Rtf), _) => ("RTF", 0x6D4FC2),
        (Some(ClipboardSubKind::Url), _) => (
            match lang {
                Language::ZhCN => "链接",
                _ => "Link",
            },
            0x1F8070,
        ),
        (Some(ClipboardSubKind::Email), _) => ("Email", 0x0E7499),
        (Some(ClipboardSubKind::Color), _) => (
            match lang {
                Language::ItIT => "Colore",
                Language::EnUS => "Color",
                Language::ZhCN => "颜色",
            },
            0x2F7D3A,
        ),
        (Some(ClipboardSubKind::Path), _) => (
            match lang {
                Language::ItIT => "Percorso",
                Language::EnUS => "Path",
                Language::ZhCN => "路径",
            },
            0x7A6018,
        ),
        (None, ClipboardKind::Image) => (
            match lang {
                Language::ItIT => "Immagine",
                Language::EnUS => "Image",
                Language::ZhCN => "图片",
            },
            0xC0386B,
        ),
        (None, ClipboardKind::Files) => (
            match lang {
                Language::ZhCN => "文件",
                _ => "File",
            },
            0xA8641A,
        ),
        (None, ClipboardKind::Text) => (
            match lang {
                Language::ItIT => "Testo",
                Language::EnUS => "Text",
                Language::ZhCN => "文本",
            },
            0x4F5BD5,
        ),
    };

    drag_out::tracker::GhostSource {
        title: title.to_owned(),
        tint,
        text: match payload {
            DragPayload::Text { plain, .. } => Some(ghost_text(plain, mask_text)),
            DragPayload::Files(_) => None,
        },
        png: preview,
    }
}

/// Most characters the ghost can show; the ghost lives until the next drag, so the whole text (it
/// can be megabytes) is not kept.
const GHOST_TEXT_MAX_CHARS: usize = 160;

/// Start of the text for the ghost, masked for a sensitive item.
fn ghost_text(plain: &str, mask: bool) -> String {
    let start: String = plain.trim().chars().take(GHOST_TEXT_MAX_CHARS).collect();
    if mask {
        return crate::commands::clipboard::mask_sensitive_text(&start);
    }

    start
}

/// Widest drag ghost, px. The ghost hangs off the pointer, so a big one hides the pinboard tab the
/// card is being dropped on.
const DRAG_PREVIEW_MAX_WIDTH: u32 = 120;

/// Scales a thumbnail down for use as the drag ghost; the original bytes are kept when it is
/// already small or cannot be decoded.
fn shrink_drag_preview(bytes: Vec<u8>) -> Vec<u8> {
    let Ok(image) = image::load_from_memory(&bytes) else {
        return bytes;
    };
    if image.width() <= DRAG_PREVIEW_MAX_WIDTH {
        return bytes;
    }

    let height = (u64::from(image.height()) * u64::from(DRAG_PREVIEW_MAX_WIDTH)
        / u64::from(image.width()))
    .max(1) as u32;
    let small = image.thumbnail(DRAG_PREVIEW_MAX_WIDTH, height);
    let mut out = std::io::Cursor::new(Vec::new());
    match small.write_to(&mut out, image::ImageFormat::Png) {
        Ok(()) => out.into_inner(),
        Err(_) => bytes,
    }
}

/// Reads the `<thumbnails>/<hash[..2]>/<hash>.png` bytes. On a first drag of an image never
/// previewed the thumbnail may not exist:
/// then None makes the caller use the icon fallback. Do not make it here synchronously (decoding
/// a big image would stall the drag start).
fn read_image_thumbnail(store: &ImageStore, file_name: &str) -> Option<Vec<u8>> {
    let path = store.thumbnail_path(file_name);
    match std::fs::read(&path) {
        Ok(b) => Some(b),
        Err(err) => {
            log::debug!("thumbnail miss for drag preview {}: {err}", path.display());
            None
        }
    }
}

/// Looks up `file_type_icons` by the path's cache_key + current platform; a hit reads its PNG.
async fn read_cached_file_icon(
    pool: &SqlitePool,
    store: &FileIconStore,
    path: &std::path::Path,
) -> Option<Vec<u8>> {
    let cache_key = crate::clipboard::get_icon_cache_key(path);
    let platform = current_platform();
    let icon_file = match crate::db::file_icons::get_icon(pool, &cache_key, platform).await {
        Ok(Some(name)) => name,
        Ok(None) => return None,
        Err(err) => {
            log::warn!("query file_type_icons failed for drag preview: {err}");
            return None;
        }
    };
    let icon_path = store.icon_path(&icon_file);
    match std::fs::read(&icon_path) {
        Ok(b) => Some(b),
        Err(err) => {
            log::warn!(
                "read cached file icon failed {}: {err}",
                icon_path.display()
            );
            None
        }
    }
}

fn current_platform() -> Platform {
    #[cfg(target_os = "macos")]
    {
        Platform::Macos
    }
    #[cfg(target_os = "windows")]
    {
        Platform::Windows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let buf = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(buf)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn large_drag_previews_are_scaled_down_keeping_the_ratio() {
        let small = shrink_drag_preview(png(600, 300));
        let decoded = image::load_from_memory(&small).unwrap();

        assert_eq!(decoded.width(), DRAG_PREVIEW_MAX_WIDTH);
        assert_eq!(decoded.height(), DRAG_PREVIEW_MAX_WIDTH / 2);
    }

    #[test]
    fn ghost_text_is_cut_and_masked_for_sensitive_items() {
        let long = "x".repeat(10_000);
        assert_eq!(
            ghost_text(&long, false).chars().count(),
            GHOST_TEXT_MAX_CHARS
        );

        let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
        let masked = ghost_text(secret, true);
        assert_ne!(masked, secret);
        assert!(masked.contains('*'));
        assert_eq!(ghost_text(secret, false), secret);
    }

    #[test]
    fn small_or_undecodable_previews_are_left_alone() {
        let tiny = png(80, 40);

        assert_eq!(shrink_drag_preview(tiny.clone()), tiny);
        assert_eq!(shrink_drag_preview(vec![1, 2, 3]), vec![1, 2, 3]);
    }
}
