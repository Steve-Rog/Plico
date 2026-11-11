//! 拖拽相关命令：把条目作为 OS 级 drag-out 拖出剪贴板窗口到外部应用。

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

/// 拖拽载荷：按 kind 解析成统一表示，再分派到对应的 drag-out 实现。
enum DragPayload {
    /// 文件路径列表（Files / Image kind）。
    Files(Vec<PathBuf>),
    /// 文本类型。`plain` 总有；`html` / `rtf` 二选一或都无，由 sub_kind 决定（见 ingest）：
    /// - sub_kind=Html → content=HTML 源，search_text=plain。
    /// - sub_kind=Rtf  → content=RTF 源，search_text=plain。
    /// - 其它          → content=plain。
    Text {
        plain: String,
        html: Option<String>,
        rtf: Option<String>,
    },
}

/// 把指定条目作为 OS drag 拖出剪贴板窗口。
///
/// 支持 kind：
/// - Files：从 `content` 按 `\n` 切出路径列表，过滤已删除项。
/// - Image：从 `ImageStore` 解析 `<hash>.png` 绝对路径，作为单文件 drag。
/// - Text：纯文本（`public.utf8-plain-text` / `CF_UNICODETEXT`）。
///
/// 平台差异（共用）：
/// - macOS：`beginDraggingSession` 必须主线程；用 `run_on_main_thread` fire-and-forget。
/// - Windows：`DoDragDrop` 必须在拥有窗口的线程（= Tauri 主线程）跑，否则 `QueryContinueDrag`
///   立刻 `DRAGDROP_S_CANCEL`；这里用 `run_on_main_thread` + `mpsc` 同步等待。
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

/// 把 DragPayload 派发到对应的 drag_out::* 实现。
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

/// 解析为统一的拖拽载荷。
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
            // sub_kind 语义（与 write.rs / ingest.rs 一致）：Html/Rtf 时 content 是富格式源，
            // search_text 才是 OS 提供的 plain；其他 sub_kind（url/email/color/path/None）content 即 plain。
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

/// 取拖拽预览图（拖拽必须秒响应，所有分支只读缓存文件，不做现场解码 / 编码）：
/// - Image：读 [`ImageStore`] 已落盘的缩略图（最长边 300px，前端首次预览时已生成），
///   命中就是「这张图本身的缩略图」，比通用 PNG 文件图标有辨识度。
/// - Files：按首个路径的 [`crate::clipboard::get_icon_cache_key`] 查 `file_type_icons` 表，
///   命中读 [`FileIconStore`] 的缓存 PNG；未命中（罕见，仅冷启动后未浏览过该扩展名时）
///   退回 [`icon_png`] 做一次性 OS 图标抽取（默认 256px，与缓存一致），不写回 DB。
/// - Text：返回 None，由 drag_out 平台层基于文本内容现场渲染（保证有辨识度），
///   避免用「来源 app 图标」这种所有文本长一样的兜底。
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
                // 缩略图缺失（首次拖拽 + 前端尚未浏览过）：回退 OS 图标，不阻塞拖拽启动。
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

/// 读 `<thumbnails>/<hash[..2]>/<hash>.png` 字节。首次拖拽且前端未浏览过时缩略图可能不存在，
/// 此时返回 None 让上层走 icon 回退——不要在这里同步生成（解码大图会卡住拖拽启动）。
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

/// 按文件路径的 cache_key + 当前平台查 `file_type_icons`，命中则读对应 PNG。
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
