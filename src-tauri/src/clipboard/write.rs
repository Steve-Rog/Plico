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
//! Sensitive items are written with the privacy markers of password managers
//! ([`privacy_markers`]): they paste as usual, but Win+V history, its cloud sync and other
//! clipboard managers leave them out.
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
/// watcher from storing it as a new item, like any writeback. `sensitive`: the text comes from a
/// sensitive item.
pub fn write_plain_text(guard: &WritebackGuard, text: &str, sensitive: bool) -> Result<()> {
    let ctx = ClipboardContext::new().map_err(AppError::clipboard)?;
    suppress_plain(guard, text);
    set_formats(
        &ctx,
        vec![ClipboardContent::Text(text.to_owned())],
        sensitive,
    )
}

/// Writes HTML with its plain-text fallback (no item behind it: "paste as rich text"). Both are
/// suppressed, like the formats of a stored HTML item. `sensitive`: see [`write_plain_text`].
pub fn write_html_text(
    guard: &WritebackGuard,
    text: &str,
    html: &str,
    sensitive: bool,
) -> Result<()> {
    let ctx = ClipboardContext::new().map_err(AppError::clipboard)?;
    suppress_html(guard, html);
    suppress_plain(guard, text);
    set_formats(
        &ctx,
        vec![
            ClipboardContent::Text(text.to_owned()),
            ClipboardContent::Html(html.to_owned()),
        ],
        sensitive,
    )
}

/// Writes a PNG with no item behind it (the QR code of a link), kept out of the history like any
/// writeback. `sensitive`: see [`write_plain_text`].
pub(super) fn write_png_image(guard: &WritebackGuard, png: Vec<u8>, sensitive: bool) -> Result<()> {
    let ctx = ClipboardContext::new().map_err(AppError::clipboard)?;
    let hash = png_hash(&png);

    write_png(&ctx, guard, &hash, sensitive, png)
}

/// The hash the watcher gives an image with these PNG bytes.
fn png_hash(png: &[u8]) -> String {
    content_hash(
        ClipboardKind::Image,
        &format!("{}.png", super::blob::blake3_hex(png)),
    )
}

/// The formats that tell the system and other programs not to record this clipboard content,
/// with their data. On Windows each holds a DWORD 0: "no" for the two `Can…` flags, ignored for
/// the first, whose presence is enough. On macOS the type's presence is enough too.
fn privacy_markers() -> Vec<(&'static str, Vec<u8>)> {
    #[cfg(target_os = "windows")]
    const MARKERS: [&str; 3] = [
        "ExcludeClipboardContentFromMonitorProcessing",
        "CanIncludeInClipboardHistory",
        "CanUploadToCloudClipboard",
    ];
    #[cfg(target_os = "macos")]
    const MARKERS: [&str; 1] = ["org.nspasteboard.ConcealedType"];

    MARKERS
        .into_iter()
        .map(|name| (name, vec![0_u8; 4]))
        .collect()
}

/// Replaces the clipboard content with `formats` in one change, so no other program can see a
/// sensitive content before its markers. The markers come last: apps that take the first format
/// they know still find the content first.
fn set_formats(
    ctx: &ClipboardContext,
    formats: Vec<ClipboardContent>,
    sensitive: bool,
) -> Result<()> {
    ctx.set(with_markers(formats, sensitive))
        .map_err(AppError::clipboard)
}

fn with_markers(mut formats: Vec<ClipboardContent>, sensitive: bool) -> Vec<ClipboardContent> {
    if sensitive {
        formats.extend(
            privacy_markers()
                .into_iter()
                .map(|(name, data)| ClipboardContent::Other(name.to_owned(), data)),
        );
    }

    formats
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
            set_formats(
                ctx,
                vec![ClipboardContent::Text(content)],
                item.is_sensitive,
            )?;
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
            set_formats(
                ctx,
                vec![ClipboardContent::Text(plain), ClipboardContent::Html(html)],
                item.is_sensitive,
            )?;
        }
        Some(ClipboardSubKind::Rtf) => {
            guard.suppress(content_hash(ClipboardKind::Text, &content));
            let plain = item.search_text.clone().unwrap_or_else(|| content.clone());
            suppress_plain(guard, &plain);
            set_formats(
                ctx,
                vec![
                    ClipboardContent::Text(plain),
                    ClipboardContent::Rtf(content),
                ],
                item.is_sensitive,
            )?;
        }
        // url / email / color / path and no sub_kind all use the plain-text channel.
        _ => {
            suppress_plain(guard, &content);
            set_formats(
                ctx,
                vec![ClipboardContent::Text(content)],
                item.is_sensitive,
            )?;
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

    write_png(ctx, guard, &item.content_hash, item.is_sensitive, bytes)
}

/// macOS: a stored PNG goes on the pasteboard as it is. Re-encoding it would give other bytes, a
/// hash the guard does not know, and a duplicate card for every paste of an image captured as the
/// copying app's own PNG. A stored file that is not a PNG (an EcoPaste import keeps its files as
/// they were) is decoded and written again.
#[cfg(target_os = "macos")]
fn write_png(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    hash: &str,
    sensitive: bool,
    bytes: Vec<u8>,
) -> Result<()> {
    if super::read::png_dimensions(&bytes).is_none() {
        return write_reencoded(ctx, guard, hash, sensitive, &bytes);
    }

    guard.suppress(hash.to_owned());
    set_formats(
        ctx,
        vec![ClipboardContent::Other(
            super::read::PNG_FORMAT.to_owned(),
            bytes,
        )],
        sensitive,
    )
}

/// Windows: `set_image` writes the bitmap the apps need next to the PNG.
#[cfg(target_os = "windows")]
fn write_png(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    hash: &str,
    sensitive: bool,
    bytes: Vec<u8>,
) -> Result<()> {
    write_reencoded(ctx, guard, hash, sensitive, &bytes)
}

/// Decodes the stored image and writes it with `set_image`, which encodes a PNG again; the
/// watcher reads that PNG back, so its hash is suppressed too, or the paste would add a duplicate
/// card.
fn write_reencoded(
    ctx: &ClipboardContext,
    guard: &WritebackGuard,
    hash: &str,
    sensitive: bool,
    bytes: &[u8],
) -> Result<()> {
    use clipboard_rs::{common::RustImage, RustImageData};

    let image = RustImageData::from_bytes(bytes).map_err(AppError::clipboard)?;
    let encoded = image.to_png().map_err(AppError::clipboard)?;
    let written = png_hash(encoded.get_bytes());

    guard.suppress(hash.to_owned());
    if written != hash {
        guard.suppress(written);
    }

    #[cfg(target_os = "windows")]
    if sensitive {
        return set_private_image(&image, encoded.get_bytes());
    }

    #[cfg(target_os = "macos")]
    if sensitive {
        return set_formats(ctx, vec![ClipboardContent::Image(image)], true);
    }

    ctx.set_image(image).map_err(AppError::clipboard)
}

/// Writes an image and the privacy markers in one clipboard change. `clipboard_rs` closes the
/// clipboard after an image, so markers added next to it would be lost. The bitmap is a plain
/// 24-bit `CF_DIB` on white, from which Windows makes the other bitmap formats; the PNG keeps transparency.
#[cfg(target_os = "windows")]
fn set_private_image(image: &clipboard_rs::RustImageData, png: &[u8]) -> Result<()> {
    use clipboard_rs::common::RustImage;
    use clipboard_win::{formats, raw, register_format};

    /// A BMP file is this header followed by the DIB.
    const BMP_FILE_HEADER: usize = 14;

    let register = |name: &str| {
        register_format(name)
            .map(|format| format.get())
            .ok_or_else(|| AppError::Clipboard(format!("cannot register clipboard format {name}")))
    };
    let mut bmp = std::io::Cursor::new(Vec::new());
    let pixels = image
        .get_dynamic_image()
        .map_err(AppError::clipboard)?
        .to_rgba8();
    let mut flat =
        image::RgbaImage::from_pixel(pixels.width(), pixels.height(), image::Rgba([255; 4]));
    image::imageops::overlay(&mut flat, &pixels, 0, 0);
    image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(flat).to_rgb8())
        .write_to(&mut bmp, image::ImageFormat::Bmp)
        .map_err(AppError::clipboard)?;
    let png_format = register(super::read::PNG_FORMAT)?;
    let markers = privacy_markers()
        .into_iter()
        .map(|(name, data)| Ok((register(name)?, data)))
        .collect::<Result<Vec<_>>>()?;

    let _open = clipboard_win::Clipboard::new_attempts(10).map_err(AppError::clipboard)?;
    raw::empty().map_err(AppError::clipboard)?;
    // Markers first here: if a later write fails, what is on the clipboard is already private.
    for (format, data) in &markers {
        raw::set_without_clear(*format, data).map_err(AppError::clipboard)?;
    }
    raw::set_without_clear(png_format, png).map_err(AppError::clipboard)?;
    raw::set_without_clear(formats::CF_DIB, &bmp.get_ref()[BMP_FILE_HEADER..])
        .map_err(AppError::clipboard)
}

/// Writes the files of `item` that still exist. Files moved or deleted since the copy are left
/// out; when none is left the error says so in the user's language.
fn write_files(ctx: &ClipboardContext, guard: &WritebackGuard, item: &ClipboardItem) -> Result<()> {
    let paths = existing_paths(&item.content);
    if paths.is_empty() {
        return Err(AppError::user(
            crate::i18n::commands::Key::PasteFilesMissing,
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
    if item.is_sensitive {
        return set_formats(ctx, vec![ClipboardContent::Files(paths)], true);
    }
    ctx.set_files(paths).map_err(AppError::clipboard)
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
    set_formats(ctx, vec![ClipboardContent::Text(text)], item.is_sensitive)
}

#[cfg(test)]
mod tests {
    use super::super::payload::ImagePayload;
    use super::super::read::ClipboardReader;
    use super::*;
    use crate::clipboard::{build_item, ImageStore, WritebackGuard};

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

    /// Names and data of the formats other than the content itself.
    fn extra_formats(formats: &[ClipboardContent]) -> Vec<(&str, &[u8])> {
        formats
            .iter()
            .filter_map(|format| match format {
                ClipboardContent::Other(name, data) => Some((name.as_str(), data.as_slice())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_sensitive_content_gets_the_privacy_markers() {
        let text = || vec![ClipboardContent::Text("synthetic".to_owned())];

        assert!(extra_formats(&with_markers(text(), false)).is_empty());

        let marked = with_markers(text(), true);
        assert!(matches!(marked[0], ClipboardContent::Text(_)));
        #[cfg(target_os = "windows")]
        assert_eq!(
            extra_formats(&marked),
            [
                (
                    "ExcludeClipboardContentFromMonitorProcessing",
                    [0; 4].as_slice()
                ),
                ("CanIncludeInClipboardHistory", [0; 4].as_slice()),
                ("CanUploadToCloudClipboard", [0; 4].as_slice()),
            ]
        );
        #[cfg(target_os = "macos")]
        assert_eq!(
            extra_formats(&marked)[0].0,
            "org.nspasteboard.ConcealedType"
        );
    }

    fn text_item(
        content: &str,
        sub: Option<ClipboardSubKind>,
        search: Option<&str>,
    ) -> ClipboardItem {
        ClipboardItem {
            sub_kind: sub,
            search_text: search.map(str::to_owned),
            ..ClipboardItem::fixture(&uuid::Uuid::new_v4().to_string())
                .with_content(ClipboardKind::Text, content)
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
            size: Some(stored.size),
            width: Some(stored.width),
            height: Some(stored.height),
            ..ClipboardItem::fixture(&uuid::Uuid::new_v4().to_string())
                .with_content(ClipboardKind::Image, &stored.file_name)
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

    // A pasted QR code reads back as an image and adds no card.
    #[test]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    fn a_qr_code_is_written_as_an_image_and_arms_guard() {
        let _serial = crate::clipboard::test_lock::serial();
        let (_dir, store) = temp_store();
        let guard = WritebackGuard::new();

        let png = crate::clipboard::qr::qr_png("https://example.com").unwrap();
        write_png_image(&guard, png, false).unwrap();

        let payload = ClipboardReader::new()
            .unwrap()
            .read_with_capture(&crate::settings::Capture::default())
            .unwrap()
            .expect("should read image");
        let read_item = build_item(&store, &payload).unwrap().unwrap();
        assert_eq!(read_item.kind, ClipboardKind::Image);
        assert!(guard.should_skip(&read_item.content_hash));
    }

    // Every kind of sensitive item pastes as before and carries the markers Plico itself honors.
    #[test]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    fn sensitive_items_are_written_concealed_and_readable() {
        let _serial = crate::clipboard::test_lock::serial();
        let (dir, store) = temp_store();
        let guard = WritebackGuard::new();
        let reader = ClipboardReader::new().unwrap();

        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(48, 32, image::Rgba([4, 5, 6, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let stored = store
            .store(&ImagePayload {
                bytes: png.into_inner(),
                width: 48,
                height: 32,
            })
            .unwrap();
        let file = dir.path().join("synthetic.txt");
        std::fs::write(&file, "x").unwrap();
        let fixture = |kind, content: &str| {
            ClipboardItem::fixture(&uuid::Uuid::new_v4().to_string()).with_content(kind, content)
        };
        let html = text_item(
            "<b>synthetic</b>",
            Some(ClipboardSubKind::Html),
            Some("synthetic"),
        );
        let rtf = text_item(
            r"{\rtf1 synthetic}",
            Some(ClipboardSubKind::Rtf),
            Some("synthetic"),
        );
        let cases = [
            (text_item("synthetic", None, None), false),
            (html.clone(), false),
            (html, true),
            (rtf, false),
            (fixture(ClipboardKind::Image, &stored.file_name), false),
            (
                fixture(ClipboardKind::Files, &file.display().to_string()),
                false,
            ),
            (
                fixture(ClipboardKind::Files, &file.display().to_string()),
                true,
            ),
        ];

        for (mut item, plain) in cases {
            for sensitive in [true, false] {
                item.is_sensitive = sensitive;
                write_to_clipboard(&store, &guard, &item, plain).unwrap();

                let what = format!("{:?} {:?} plain={plain}", item.kind, item.sub_kind);
                assert_eq!(reader.is_concealed(), sensitive, "{what}");
                let payload = reader
                    .read_with_capture(&crate::settings::Capture::default())
                    .unwrap()
                    .unwrap_or_else(|| panic!("{what}: nothing to paste"));
                let back = build_item(&store, &payload).unwrap().unwrap();
                assert!(guard.should_skip(&back.content_hash), "{what}");

                #[cfg(target_os = "windows")]
                if item.kind == ClipboardKind::Image {
                    use clipboard_win::{formats, is_format_avail};
                    assert!(
                        is_format_avail(formats::CF_DIB) && is_format_avail(formats::CF_BITMAP)
                    );
                }
            }
        }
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
