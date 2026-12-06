//! Clipboard writeback: writes a [`ClipboardItem`] back to the system clipboard by kind
//! (text / html / rtf / image / files).
//!
//! Timing: [`ClipboardContext`] is `!Send`, so callers must finish within a synchronous section
//! that does not cross an await (as the `write_to_clipboard` and paste commands do).
//!
//! Loop suppression: before writing, the `content_hash` of what is written is registered in
//! [`WritebackGuard`]; when the OS watcher reads the same content back it is not stored, so
//! "click paste → a new item appears" never happens.
//! The hash must equal the one [`crate::clipboard::ingest::build_item`] computes on the watcher
//! path:
//! - plain text: the watcher trims the input before hashing. The OS still gets all whitespace;
//! - HTML / RTF: the watcher hashes the rich source or its normalized plain fallback;
//! - files: the watcher hashes the paths joined by `\n`, same as our `item.content`;
//! - image: the watcher hashes the PNG bytes again → file name → hash. This assumes the OS
//!   pasteboard keeps the pixels and clipboard-rs re-encodes PNG deterministically. True for
//!   almost every copy; in rare cases suppression misses once (at most one extra row).
//!
//! Plain mode (`plain = true`): `sub_kind` is ignored and `search_text` (the OS plain text) is
//! written, falling back to `content`. Used by "paste as plain text".

use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext};

use super::guard::WritebackGuard;
use super::storage::ImageStore;
use crate::core::{AppError, Result};
use crate::db::items::content_hash;
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};

/// Writes `item` back to the system clipboard; `plain = true` writes plain text only (no HTML/RTF).
pub fn write_to_clipboard(
    store: &ImageStore,
    guard: &WritebackGuard,
    item: &ClipboardItem,
    plain: bool,
) -> Result<()> {
    let ctx = ClipboardContext::new().map_err(AppError::clipboard)?;

    match item.kind {
        ClipboardKind::Text => write_text(&ctx, guard, item, plain)?,
        ClipboardKind::Image => write_image(&ctx, store, guard, item)?,
        // files + plain: the paths are written as text, for "paste as path".
        ClipboardKind::Files if plain => write_files_as_text(&ctx, guard, item)?,
        ClipboardKind::Files => write_files(&ctx, guard, item)?,
    }
    Ok(())
}

/// Writes `text` as plain text (no item behind it: "copy text" of an image). The guard keeps the
/// watcher from storing it as a new item, like any writeback.
pub fn write_plain_text(guard: &WritebackGuard, text: &str) -> Result<()> {
    let ctx = ClipboardContext::new().map_err(AppError::clipboard)?;
    suppress_plain(guard, text);
    ctx.set(vec![ClipboardContent::Text(text.to_owned())])
        .map_err(AppError::clipboard)
}

/// Writes HTML with its plain-text fallback (no item behind it: "paste as rich text"). Both are
/// suppressed, like the formats of a stored HTML item.
pub fn write_html_text(guard: &WritebackGuard, text: &str, html: &str) -> Result<()> {
    let ctx = ClipboardContext::new().map_err(AppError::clipboard)?;
    suppress_html(guard, html);
    suppress_plain(guard, text);
    ctx.set(vec![
        ClipboardContent::Text(text.to_owned()),
        ClipboardContent::Html(html.to_owned()),
    ])
    .map_err(AppError::clipboard)
}

/// Matches the watcher hash without changing the text written to the clipboard.
fn suppress_plain(guard: &WritebackGuard, text: &str) {
    guard.suppress(content_hash(ClipboardKind::Text, text.trim()));
}

/// Expects `html` back from the watcher, also in the wrapped form Windows returns for it.
fn suppress_html(guard: &WritebackGuard, html: &str) {
    #[cfg(target_os = "windows")]
    if let Some(wrapped) = super::cf_html::windows_readback(html) {
        guard.suppress(content_hash(ClipboardKind::Text, &wrapped));
    }
    guard.suppress(content_hash(ClipboardKind::Text, html));
}

fn write_text(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    item: &ClipboardItem,
    plain: bool,
) -> Result<()> {
    // In plain mode the OS plain text comes first; without it, content (which is plain text for
    // plain items).
    let (content, sub_kind) = if plain {
        let text = item
            .search_text
            .clone()
            .unwrap_or_else(|| item.content.clone());
        (text, None)
    } else {
        (item.content.clone(), item.sub_kind)
    };

    match sub_kind {
        // Plain mode writes only the Text flavor, so leftover HTML/RTF is cleared from the clipboard.
        None if plain => {
            suppress_plain(guard, &content);
            ctx.set(vec![ClipboardContent::Text(content)])
                .map_err(AppError::clipboard)?;
        }
        // HTML / RTF must also write a plain-text fallback: clipboard-rs set_html / set_rich_text
        // clear the contents first, so alone they leave only the rich format and most apps that
        // read plain/text refuse to paste.
        // set(Vec<ClipboardContent>) writes several formats at once (without clearing each other).
        Some(ClipboardSubKind::Html) => {
            let plain = item.search_text.clone().unwrap_or_else(|| content.clone());
            suppress_plain(guard, &plain);
            // Items stored before the CF_HTML fix may still carry the header: written back as
            // is, they would come back as new content (a duplicate).
            let html = super::cf_html::strip_header(&content).into_owned();
            suppress_html(guard, &html);
            ctx.set(vec![
                ClipboardContent::Text(plain),
                ClipboardContent::Html(html),
            ])
            .map_err(AppError::clipboard)?;
        }
        Some(ClipboardSubKind::Rtf) => {
            guard.suppress(content_hash(ClipboardKind::Text, &content));
            let plain = item.search_text.clone().unwrap_or_else(|| content.clone());
            suppress_plain(guard, &plain);
            ctx.set(vec![
                ClipboardContent::Text(plain),
                ClipboardContent::Rtf(content),
            ])
            .map_err(AppError::clipboard)?;
        }
        // url / email / color / path and no sub_kind all use the plain-text channel.
        _ => {
            suppress_plain(guard, &content);
            ctx.set_text(content).map_err(AppError::clipboard)?;
        }
    }
    Ok(())
}

fn write_image(
    ctx: &ClipboardContext,
    store: &ImageStore,
    guard: &WritebackGuard,
    item: &ClipboardItem,
) -> Result<()> {
    let path = store.origin_path(&item.content)?;
    let bytes = std::fs::read(&path).map_err(|err| {
        log::error!("read image {path:?} failed: {err}");
        AppError::Clipboard(err.to_string())
    })?;

    write_png(ctx, guard, item, bytes)
}

/// macOS: a stored PNG goes on the pasteboard as it is. Re-encoding it would give other bytes, a
/// hash the guard does not know, and a duplicate card for every paste of an image captured as the
/// copying app's own PNG. A stored file that is not a PNG (an EcoPaste import keeps its files as
/// they were) is decoded and written again.
#[cfg(target_os = "macos")]
fn write_png(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    item: &ClipboardItem,
    bytes: Vec<u8>,
) -> Result<()> {
    if super::read::png_dimensions(&bytes).is_none() {
        return write_reencoded(ctx, guard, item, &bytes);
    }

    guard.suppress(item.content_hash.clone());
    ctx.set(vec![ClipboardContent::Other(
        super::read::PNG_FORMAT.to_owned(),
        bytes,
    )])
    .map_err(AppError::clipboard)?;
    Ok(())
}

/// Windows: `set_image` writes the bitmap the apps need next to the PNG.
#[cfg(target_os = "windows")]
fn write_png(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    item: &ClipboardItem,
    bytes: Vec<u8>,
) -> Result<()> {
    write_reencoded(ctx, guard, item, &bytes)
}

/// Decodes the stored image and writes it with `set_image`, which encodes a PNG again; the
/// watcher reads that PNG back, so its hash is suppressed too, or the paste would add a duplicate
/// card.
fn write_reencoded(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    item: &ClipboardItem,
    bytes: &[u8],
) -> Result<()> {
    use clipboard_rs::{common::RustImage, RustImageData};

    let image = RustImageData::from_bytes(bytes).map_err(AppError::clipboard)?;
    let encoded = image.to_png().map_err(AppError::clipboard)?;
    let written = content_hash(
        ClipboardKind::Image,
        &format!("{}.png", super::blob::blake3_hex(encoded.get_bytes())),
    );

    guard.suppress(item.content_hash.clone());
    if written != item.content_hash {
        guard.suppress(written);
    }
    ctx.set_image(image).map_err(AppError::clipboard)?;
    Ok(())
}

/// Writes the files of `item` that still exist. Files moved or deleted since the copy are left
/// out; when none is left the error says so in the user's language.
fn write_files(ctx: &ClipboardContext, guard: &WritebackGuard, item: &ClipboardItem) -> Result<()> {
    let paths = existing_paths(&item.content);
    if paths.is_empty() {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::PasteFilesMissing).to_owned(),
        ));
    }

    // The watcher reads back only the paths written, which is a shorter list when some are gone.
    let written = paths.join("\n");
    if written == item.content {
        guard.suppress(item.content_hash.clone());
    } else {
        let total = item
            .content
            .split('\n')
            .filter(|path| !path.is_empty())
            .count();
        log::info!(
            "paste files: {} of {total} paths no longer exist and were left out",
            total - paths.len()
        );
        guard.suppress(content_hash(ClipboardKind::Files, &written));
    }
    ctx.set_files(paths).map_err(AppError::clipboard)?;
    Ok(())
}

/// The paths of a files item's `content` (one per line) that exist on disk. A path whose state
/// cannot be read (no permission to look, a share that does not answer) is kept: the target app
/// decides, rather than a file dropped from the paste by mistake.
fn existing_paths(content: &str) -> Vec<String> {
    content
        .split('\n')
        .filter(|path| !path.is_empty() && std::path::Path::new(path).try_exists().unwrap_or(true))
        .map(str::to_owned)
        .collect()
}

/// Writes a files item's paths as text (one path per line).
/// Shares `content_hash` suppression with `write_files`: the OS watcher never reads back exactly
/// the original text in a loop.
fn write_files_as_text(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    item: &ClipboardItem,
) -> Result<()> {
    let text = item.content.clone();

    suppress_plain(guard, &text);
    ctx.set_text(text).map_err(AppError::clipboard)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::payload::ImagePayload;
    use super::super::read::ClipboardReader;
    use super::*;
    use crate::clipboard::{build_item, ImageStore, WritebackGuard};
    use crate::db::models::Platform;
    use chrono::Utc;

    #[test]
    fn existing_paths_leave_out_moved_or_deleted_files() {
        let dir = std::env::temp_dir().join(format!("plico-write-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let kept = dir.join("kept.txt");
        std::fs::write(&kept, "x").unwrap();
        let gone = dir.join("gone.txt");
        let content = format!("{}\n{}\n", gone.display(), kept.display());

        let paths = existing_paths(&content);
        std::fs::remove_dir_all(&dir).ok();

        assert_eq!(paths, vec![kept.display().to_string()]);
        assert!(existing_paths(&gone.display().to_string()).is_empty());
    }

    fn text_item(
        content: &str,
        sub: Option<ClipboardSubKind>,
        search: Option<&str>,
    ) -> ClipboardItem {
        ClipboardItem {
            id: uuid::Uuid::new_v4().to_string(),
            kind: ClipboardKind::Text,
            sub_kind: sub,
            group_id: None,
            source_app_id: None,
            content_hash: content_hash(ClipboardKind::Text, content),
            content: content.to_owned(),
            search_text: search.map(str::to_owned),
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
            ocr_text: None,
            ocr_status: None,
            has_ocr_text: false,
            code_language: None,
            code_language_name: None,
            code_lines: None,
        }
    }

    fn temp_store() -> (TempDir, ImageStore) {
        let dir = TempDir::new();
        let store = ImageStore::for_test(dir.path().join("resources").join("clipboard-images"));
        (dir, store)
    }

    #[test]
    fn padded_plain_writeback_matches_the_ingested_fingerprint() {
        let (_dir, store) = temp_store();
        let guard = WritebackGuard::new();
        let original = " \n  Edited or converted clipboard text \t ";
        suppress_plain(&guard, original);
        let payload = crate::clipboard::ClipboardPayload::Text(crate::clipboard::TextPayload {
            text: original.to_owned(),
            html: None,
            rtf: None,
            editor_mode: None,
        });
        let captured = build_item(&store, &payload).unwrap().unwrap();

        assert_eq!(captured.content, original.trim());
        assert!(guard.should_skip(&captured.content_hash));
    }

    // Touches the real clipboard: write plain text → reading back gives the same string, and the
    // guard has this hash registered.
    #[test]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    fn writes_plain_text_and_arms_guard() {
        let _serial = crate::clipboard::test_lock::serial();
        let (_dir, store) = temp_store();
        let guard = WritebackGuard::new();

        let item = text_item("hello write", None, None);
        write_to_clipboard(&store, &guard, &item, false).unwrap();

        let reader = ClipboardReader::new().unwrap();
        let payload = reader
            .read_with_capture(&crate::settings::Capture::default())
            .unwrap()
            .expect("should read");
        let read_item = build_item(&store, &payload).unwrap().unwrap();
        assert_eq!(read_item.content, "hello write");
        assert!(guard.should_skip(&read_item.content_hash));
    }

    // Plain mode: HTML is dropped, search_text is written.
    #[test]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    fn plain_mode_strips_html() {
        let _serial = crate::clipboard::test_lock::serial();
        let (_dir, store) = temp_store();
        let guard = WritebackGuard::new();

        let item = text_item(
            "<b>Hello</b> World",
            Some(ClipboardSubKind::Html),
            Some("Hello World"),
        );
        write_to_clipboard(&store, &guard, &item, true).unwrap();

        let reader = ClipboardReader::new().unwrap();
        let payload = reader
            .read_with_capture(&crate::settings::Capture::default())
            .unwrap()
            .expect("should read");
        let read_item = build_item(&store, &payload).unwrap().unwrap();
        assert_eq!(read_item.kind, ClipboardKind::Text);
        assert_eq!(read_item.sub_kind, None);
        assert_eq!(read_item.content, "Hello World");
    }

    // Image round trip: PNG on disk → clipboard → read back → the stored file name matches (dedup
    // hash hit).
    #[test]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    fn round_trip_image_matches_hash() {
        let _serial = crate::clipboard::test_lock::serial();
        let (_dir, store) = temp_store();
        let guard = WritebackGuard::new();

        // Store an original first (like an image item in the history). An RGB PNG, as browsers
        // and screenshot tools write: re-encoding it (RGBA) would change its bytes and hash.
        let png = {
            use std::io::Cursor;
            let buf = image::RgbImage::from_pixel(48, 32, image::Rgb([4, 5, 6]));
            let mut out = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(buf)
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        };
        let stored = store
            .store(&ImagePayload {
                bytes: png,
                width: 48,
                height: 32,
            })
            .unwrap();
        let item = ClipboardItem {
            id: uuid::Uuid::new_v4().to_string(),
            kind: ClipboardKind::Image,
            sub_kind: None,
            group_id: None,
            source_app_id: None,
            content_hash: content_hash(ClipboardKind::Image, &stored.file_name),
            content: stored.file_name.clone(),
            search_text: None,
            summary: None,
            file_types: None,
            size: Some(stored.size),
            width: Some(stored.width),
            height: Some(stored.height),
            use_count: 1,
            is_favorite: false,
            is_pinned: false,
            is_sensitive: false,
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
            ocr_text: None,
            ocr_status: None,
            has_ocr_text: false,
            code_language: None,
            code_language_name: None,
            code_lines: None,
        };

        write_to_clipboard(&store, &guard, &item, false).unwrap();

        let reader = ClipboardReader::new().unwrap();
        let payload = reader
            .read_with_capture(&crate::settings::Capture::default())
            .unwrap()
            .expect("should read image");
        let read_item = build_item(&store, &payload).unwrap().unwrap();
        assert_eq!(read_item.kind, ClipboardKind::Image);
        // macOS writes the stored bytes as they are: same hash. Windows writes a PNG encoded
        // again, whose hash the guard also holds. Either way the paste adds no card.
        #[cfg(target_os = "macos")]
        assert_eq!(read_item.content_hash, item.content_hash);
        assert!(guard.should_skip(&read_item.content_hash));
    }

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("plico-write-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }
}
