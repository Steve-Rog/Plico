//! The typed result of one clipboard read.
//!
//! Only the raw read and the kind (text / image / files), mapped to [`crate::db::ClipboardKind`].
//! Sub-kind detection (url / email / color / path), image storage and thumbnails live elsewhere.

/// Clipboard content sorted by kind. Read priority: files > image > text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardPayload {
    Text(TextPayload),
    Image(ImagePayload),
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
}

/// Image payload. `bytes` are always PNG: the clipboard's own bytes when the source is PNG
/// (passed through), a PNG re-encoded by the library when the source is TIFF/DIB and similar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImagePayload {
    /// PNG bytes, for the dedup hash and for storage; never sent to the frontend.
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}
