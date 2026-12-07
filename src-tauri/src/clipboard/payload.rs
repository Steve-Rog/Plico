//! The typed result of one clipboard read.
//!
//! Only the raw read and the kind (text / image / files), mapped to [`crate::db::ClipboardKind`].
//! A non-PNG image stays in its clipboard format ([`RawImage`]) until the image worker converts it.
//! Sub-kind detection (url / email / color / path), image storage and thumbnails live elsewhere.

/// Clipboard content sorted by kind. Read priority: files > image > text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardPayload {
    Text(TextPayload),
    Image(ImagePayload),
    /// A non-PNG image, still in its clipboard format; converted to PNG off the watcher thread.
    RawImage(RawImage),
    /// File paths (bare paths: the library already removed the `file://` prefix and decoded them).
    Files(Vec<String>),
}

/// Text payload. One copy can carry several rich-text forms; all are kept here and
/// the ingest step decides what goes into `content` and `search_text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPayload {
    /// Plain-text form, always read; with rich text it is the fallback / search text.
    pub text: String,
    /// HTML form, only when the clipboard has a non-empty one.
    pub html: Option<String>,
    /// RTF form, only when the clipboard has a non-empty one.
    pub rtf: Option<String>,
    /// Language id the copying editor gave (VS Code `mode`), see `editor_hint`.
    pub editor_mode: Option<String>,
}

/// Image payload. `bytes` are always PNG: the clipboard's own bytes when the source is PNG
/// (passed through), or a [`RawImage`] re-encoded by `image_convert`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePayload {
    /// PNG bytes, for the dedup hash and for storage; never sent to the frontend.
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// A clipboard image that is not PNG, as read from the clipboard (no decoding yet).
///
/// Decoding it and encoding PNG can take seconds for big images, so the watcher only copies these
/// bytes and the image worker does the conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawImage {
    pub bytes: Vec<u8>,
    pub format: RawImageFormat,
}

/// How the bytes of a [`RawImage`] are laid out; only that format's decoder reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawImageFormat {
    /// PNG bytes whose header could not be read (the PNG fast path did not take them).
    Png,
    /// A TIFF file (macOS `public.tiff`).
    #[cfg_attr(
        not(target_os = "macos"),
        allow(dead_code, reason = "used only on macOS")
    )]
    Tiff,
    /// A BMP file (Windows: the clipboard bitmap read through `CF_BITMAP` with a file header
    /// added, when there is a `CF_DIB` but no `CF_DIBV5`).
    #[cfg_attr(
        not(target_os = "windows"),
        allow(dead_code, reason = "used only on Windows")
    )]
    Bmp,
    /// A Windows `CF_DIBV5` block: a BMP without its 14-byte file header.
    #[cfg_attr(
        not(target_os = "windows"),
        allow(dead_code, reason = "used only on Windows")
    )]
    DibV5,
}
