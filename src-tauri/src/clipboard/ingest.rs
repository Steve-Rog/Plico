//! Turns a read [`ClipboardPayload`] into a storable [`ClipboardItem`]:
//! runs sub-kind detection ([`super::detect`]) and stores images ([`super::storage`]).
//!
//! Text storage (one of HTML / RTF / plain, in the user's capture order):
//! - `content` holds the **source** (HTML/RTF markup, or plain text), for rendering and writeback;
//! - `search_text` holds **plain text** (HTML without tags / the OS plain text of RTF), for FTS
//!   search and plain-text paste;
//! - plain text without rich text gets url/email/color/path `sub_kind` detection.
//!
//! Images: original + thumbnail on disk, `content` holds the file name `<sha256>.png`, and
//! `content_hash` is still [`content_hash(Image, file_name)`]; `file_name` comes from the PNG
//! bytes' hash, so deduplication follows the bytes. A [`ClipboardPayload::RawImage`] (TIFF / DIB)
//! is converted to PNG here first, which is slow: the watcher calls this on its image worker.

use chrono::{DateTime, Utc};

use super::detect::{detect_plain_text_sub_kind, detect_text_sub_kind};
use super::image_convert::raw_to_png;
use super::payload::{ClipboardPayload, ImagePayload, TextPayload};
use super::secrets::contains_secret;
use super::storage::ImageStore;
use crate::core::Result;
use crate::db::items::content_hash;
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind, Platform};
use crate::settings::{Capture, CaptureKind, Sensitive};

/// Longest list summary, in characters (Unicode scalars, not bytes).
/// Longer text is cut: the list only renders the summary; preview and writeback read `content`.
pub const SUMMARY_MAX_CHARS: usize = 256;

/// List summary from plain text: trimmed, then cut to [`SUMMARY_MAX_CHARS`] characters.
/// Empty input gives `None`. HTML/RTF use it too, with the OS plain text (rich text is not parsed).
pub(super) fn make_summary(plain: &str) -> Option<String> {
    let trimmed = plain.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(SUMMARY_MAX_CHARS).collect())
}

/// Intermediate result: the core fields of a record; [`build_item`] fills in the rest.
struct Draft {
    kind: ClipboardKind,
    sub_kind: Option<ClipboardSubKind>,
    content: String,
    search_text: Option<String>,
    summary: Option<String>,
    file_types: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
    size: Option<i64>,
}

/// `content` of a files item: the paths joined by newlines (one source for dedup hash and FTS).
fn files_to_content(files: &[String]) -> String {
    files.join("\n")
}

/// `search_text` of a files item: the file names, one per line, from its `content`. The text
/// recognized in an image file is appended to it later by the OCR worker.
pub(crate) fn files_search_text(content: &str) -> String {
    content
        .split('\n')
        .filter(|path| !path.is_empty())
        .map(|path| {
            std::path::Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(path)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Text payload → draft. The priority comes from the user's settings:
/// - html: `content` = HTML source (`get_html()` as is, sanitized by DOMPurify in the frontend),
///   `sub_kind` = Html;
/// - rtf: `content` = RTF source (`get_rich_text()` as is), `sub_kind` = Rtf;
/// - both use the plain text the OS provides alongside (`get_text()`) as `search_text`:
///   rich-text copies always carry a plain-text form, so HTML/RTF need no parsing here;
/// - plain: when picked by the order, `content` = plain text, `sub_kind` = url/email/color/path
///   detection, `search_text` = the same text (FTS always indexes search_text).
///
/// The trimmed plain text always decides "is there anything to show": empty plain text gives
/// `None` even when an HTML/RTF source exists (a source with only styles or blank nodes means
/// nothing to the user and the list cannot render it).
fn draft_from_text(text: &TextPayload, capture: &Capture, plain_only: bool) -> Option<Draft> {
    if !capture.text && !capture.html && !capture.rtf {
        return None;
    }

    let plain = normalized_plain_text(&text.text)?;

    // A rich source over the text limit (HTML with inline base64 images, …) is passed over for
    // the next form instead of losing the whole copy.
    let within_limit = |source: &&String| !exceeds_limit(source.len(), capture.max_text_bytes());
    let html = non_empty(&text.html).filter(within_limit);
    let rtf = non_empty(&text.rtf).filter(within_limit);

    if !plain_only {
        for kind in capture.ordered_kinds() {
            if !capture.is_enabled(kind) {
                continue;
            }

            match kind {
                CaptureKind::Html => {
                    if let Some(html) = html {
                        return Some(Draft {
                            kind: ClipboardKind::Text,
                            sub_kind: Some(ClipboardSubKind::Html),
                            content: html.clone(),
                            search_text: Some(plain.to_owned()),
                            summary: make_summary(plain),
                            file_types: None,
                            width: None,
                            height: None,
                            size: Some(count_text_bytes(html)),
                        });
                    }
                }
                CaptureKind::Rtf => {
                    if let Some(rtf) = rtf {
                        return Some(Draft {
                            kind: ClipboardKind::Text,
                            sub_kind: Some(ClipboardSubKind::Rtf),
                            content: rtf.clone(),
                            search_text: Some(plain.to_owned()),
                            summary: make_summary(plain),
                            file_types: None,
                            width: None,
                            height: None,
                            size: Some(count_text_bytes(rtf)),
                        });
                    }
                }
                CaptureKind::Text => {
                    return Some(draft_plain_text(plain, detect_text_sub_kind(plain)));
                }
                CaptureKind::Files | CaptureKind::Image => {}
            }
        }

        return None;
    }

    if !capture.text {
        return None;
    }

    Some(draft_plain_text(plain, detect_text_sub_kind(plain)))
}

/// Normalizes plain clipboard text and skips copies consisting only of whitespace.
pub(crate) fn normalized_plain_text(text: &str) -> Option<&str> {
    let plain = text.trim();
    (!plain.is_empty()).then_some(plain)
}

/// Builds the persisted fields of a plain-text copy.
fn draft_plain_text(plain: &str, sub_kind: Option<ClipboardSubKind>) -> Draft {
    Draft {
        kind: ClipboardKind::Text,
        sub_kind,
        content: plain.to_owned(),
        search_text: Some(plain.to_owned()),
        summary: make_summary(plain),
        file_types: None,
        width: None,
        height: None,
        size: Some(count_text_bytes(plain)),
    }
}

/// Stored fields of a text item whose text the user edited: the same derivation as a captured
/// plain-text copy, so an edited item is classified and searched exactly like a copied one.
pub(crate) struct EditedText {
    pub content: String,
    pub sub_kind: Option<ClipboardSubKind>,
    pub search_text: Option<String>,
    pub summary: Option<String>,
    pub size: Option<i64>,
    /// The edited text contains a key or token, like a captured secret (masked, never previewed).
    pub contains_secret: bool,
    /// The language guessed again from the new text (the editor's hint no longer applies).
    pub code_language: Option<String>,
}

/// Derives the stored fields for `text` typed in the editor.
pub(crate) fn edited_text_fields(text: &str) -> EditedText {
    let draft = draft_plain_text(text, detect_text_sub_kind(text));
    let contains_secret = contains_secret(text);
    let code_language = if contains_secret {
        None
    } else {
        code_language(text, None, draft.sub_kind)
    };

    EditedText {
        content: draft.content,
        sub_kind: draft.sub_kind,
        search_text: draft.search_text,
        summary: draft.summary,
        size: draft.size,
        contains_secret,
        code_language,
    }
}

fn non_empty(value: &Option<String>) -> Option<&String> {
    value.as_ref().filter(|s| !s.trim().is_empty())
}

/// Text size is always the UTF-8 byte length of the stored content.
fn count_text_bytes(text: &str) -> i64 {
    text.len() as i64
}

/// Whether a byte count exceeds the limit derived from the MB setting; `None` means no limit.
pub(crate) fn exceeds_limit(size: usize, limit: Option<u64>) -> bool {
    limit.is_some_and(|limit| size as u64 > limit)
}

/// Stores the image original and describes it as an image draft; `None` when the PNG is over the
/// image size limit (checked before anything is written).
fn image_draft(
    store: &ImageStore,
    capture: &Capture,
    image: &ImagePayload,
) -> Result<Option<Draft>> {
    if exceeds_limit(image.bytes.len(), capture.max_image_bytes()) {
        log::info!(
            "clipboard image skipped because size {} exceeds limit {:?}",
            image.bytes.len(),
            capture.max_image_bytes()
        );
        return Ok(None);
    }

    let stored = store.store(image)?;

    Ok(Some(Draft {
        kind: ClipboardKind::Image,
        sub_kind: None,
        content: stored.file_name,
        search_text: None,
        summary: None,
        file_types: None,
        width: Some(stored.width),
        height: Some(stored.height),
        size: Some(stored.size),
    }))
}

/// Turns a payload into a record to store, with the default capture switches.
#[cfg(test)]
pub fn build_item(store: &ImageStore, payload: &ClipboardPayload) -> Result<Option<ClipboardItem>> {
    build_item_with_settings(
        store,
        payload,
        &Capture::default(),
        &Sensitive::default(),
        false,
    )
}

/// Turns a payload into a record to store, applying the content-type and privacy settings.
pub fn build_item_with_settings(
    store: &ImageStore,
    payload: &ClipboardPayload,
    capture: &Capture,
    sensitive: &Sensitive,
    plain_only: bool,
) -> Result<Option<ClipboardItem>> {
    let mut is_sensitive = false;
    let draft = match payload {
        ClipboardPayload::Text(text) => {
            if contains_secret(&text.text) {
                if !sensitive.collect_secrets {
                    return Ok(None);
                }

                is_sensitive = true;
            }

            draft_from_text(text, capture, plain_only)
        }
        ClipboardPayload::Files(files) => {
            if !capture.files {
                return Ok(None);
            }

            let content = files_to_content(files);
            if content.trim().is_empty() {
                None
            } else {
                // The kind of each path: d=directory, f=file
                let file_types: Vec<&str> = files
                    .iter()
                    .map(|p| {
                        if std::path::Path::new(p).is_dir() {
                            "d"
                        } else {
                            "f"
                        }
                    })
                    .collect();
                let file_types_str = file_types.join(",");

                // File names go into search_text for FTS; the list name is derived from the paths
                // in content by the commands, so summary stays empty.
                let basenames = files_search_text(&content);

                Some(Draft {
                    kind: ClipboardKind::Files,
                    sub_kind: None,
                    content,
                    search_text: Some(basenames),
                    summary: None,
                    file_types: Some(file_types_str),
                    width: None,
                    height: None,
                    size: None,
                })
            }
        }
        ClipboardPayload::Image(image) => {
            if !capture.image {
                return Ok(None);
            }

            image_draft(store, capture, image)?
        }
        ClipboardPayload::RawImage(raw) => {
            if !capture.image {
                return Ok(None);
            }
            let Some(image) = raw_to_png(raw)? else {
                return Ok(None);
            };

            image_draft(store, capture, &image)?
        }
    };

    let Some(draft) = draft else {
        return Ok(None);
    };
    if draft.kind == ClipboardKind::Text
        && exceeds_limit(draft.content.len(), capture.max_text_bytes())
    {
        log::info!(
            "clipboard text skipped because size {} exceeds limit {:?}",
            draft.content.len(),
            capture.max_text_bytes()
        );
        return Ok(None);
    }

    let code_language = match payload {
        ClipboardPayload::Text(text) if !is_sensitive => {
            code_language(&text.text, text.editor_mode.as_deref(), draft.sub_kind)
        }
        _ => None,
    };

    Ok(Some(make_item(
        draft,
        is_sensitive,
        code_language,
        Utc::now(),
    )))
}

/// Builds an attributed card from validated LAN text without consulting filesystem paths.
/// A new received card has zero uses until it is used on this device. A sensitive one is stored
/// like a captured secret: masked, with no link preview and no code language.
pub(crate) fn build_received_text(
    plain: &str,
    is_sensitive: bool,
    received_at: DateTime<Utc>,
    device_id: &str,
    device_name: &str,
) -> ClipboardItem {
    let sub_kind = detect_plain_text_sub_kind(plain);
    let draft = draft_plain_text(plain, sub_kind);
    let code_language = if is_sensitive {
        None
    } else {
        code_language(plain, None, sub_kind)
    };
    let item = make_item(draft, is_sensitive, code_language, received_at);
    ClipboardItem {
        source_device_id: Some(device_id.to_owned()),
        source_device_name: Some(device_name.to_owned()),
        use_count: 0,
        ..item
    }
}

/// Applies the shared defaults for a new history card.
fn make_item(
    draft: Draft,
    is_sensitive: bool,
    code_language: Option<String>,
    now: DateTime<Utc>,
) -> ClipboardItem {
    ClipboardItem {
        id: uuid::Uuid::new_v4().to_string(),
        content_hash: content_hash(draft.kind, &draft.content),
        kind: draft.kind,
        sub_kind: draft.sub_kind,
        group_id: None,
        source_app_id: None,
        source_device_id: None,
        source_device_name: None,
        content: draft.content,
        search_text: draft.search_text,
        summary: draft.summary,
        file_types: draft.file_types,
        size: draft.size,
        width: draft.width,
        height: draft.height,
        use_count: 1,
        is_favorite: false,
        is_pinned: false,
        is_sensitive,
        platform: Platform::current(),
        note: None,
        created_at: now,
        updated_at: now,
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
        code_language,
        code_language_name: None,
        code_lines: None,
    }
}

/// The language tag of copied code: what the copying editor said, else the local guess. Links,
/// emails, colors and paths are not code.
fn code_language(
    text: &str,
    editor_mode: Option<&str>,
    sub_kind: Option<ClipboardSubKind>,
) -> Option<String> {
    use crate::clipboard::transform::language;

    if matches!(
        sub_kind,
        Some(
            ClipboardSubKind::Url
                | ClipboardSubKind::Email
                | ClipboardSubKind::Color
                | ClipboardSubKind::Path
        )
    ) {
        return None;
    }

    let found = match editor_mode.and_then(language::from_editor_mode) {
        Some(said) => said,
        None => language::detect(text),
    };

    found.map(|language| language.tag.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::payload::{RawImage, RawImageFormat};

    fn text_payload(text: &str, html: Option<&str>, rtf: Option<&str>) -> ClipboardPayload {
        ClipboardPayload::Text(TextPayload {
            text: text.to_owned(),
            html: html.map(str::to_owned),
            rtf: rtf.map(str::to_owned),
            editor_mode: None,
        })
    }

    /// build_item needs an ImageStore; non-image cases never touch images, so a temp dir is fine.
    fn store() -> (TempDir, ImageStore) {
        let dir = TempDir::new();
        let store = ImageStore::for_test(dir.path().join("resources").join("clipboard-images"));
        (dir, store)
    }

    #[test]
    fn code_language_prefers_the_editor_then_the_guess() {
        let (_d, s) = store();
        let with_mode = |text: &str, mode: Option<&str>| {
            let payload = ClipboardPayload::Text(TextPayload {
                text: text.to_owned(),
                html: None,
                rtf: None,
                editor_mode: mode.map(str::to_owned),
            });
            build_item(&s, &payload).unwrap().unwrap().code_language
        };
        let rust = "fn main() {\n    let mut x = 1;\n    println!(\"{x}\");\n}";

        assert_eq!(with_mode("x = 1", Some("ruby")).as_deref(), Some("ruby"));
        assert_eq!(with_mode(rust, Some("plaintext")), None);
        assert_eq!(with_mode(rust, Some("unknown-id")).as_deref(), Some("rust"));
        assert_eq!(with_mode(rust, None).as_deref(), Some("rust"));
        assert_eq!(with_mode("https://example.com", Some("rust")), None);
        assert_eq!(with_mode("See you at 10 tomorrow.", None), None);
    }

    #[test]
    fn plain_text_runs_subtype_detection() {
        let (_d, s) = store();
        let item = build_item(&s, &text_payload("https://example.com", None, None))
            .unwrap()
            .unwrap();
        assert_eq!(item.kind, ClipboardKind::Text);
        assert_eq!(item.sub_kind, Some(ClipboardSubKind::Url));
        assert_eq!(item.content, "https://example.com");
        assert_eq!(item.search_text.as_deref(), Some("https://example.com"));
        assert_eq!(item.size, Some(19));
    }

    #[test]
    fn html_keeps_source_as_content_and_plain_as_search() {
        let (_d, s) = store();
        let item = build_item(
            &s,
            &text_payload("Hello World", Some("<b>Hello</b> World"), None),
        )
        .unwrap()
        .unwrap();
        assert_eq!(item.sub_kind, Some(ClipboardSubKind::Html));
        assert_eq!(item.content, "<b>Hello</b> World");
        // The plain text the OS provides is preferred as search text.
        assert_eq!(item.search_text.as_deref(), Some("Hello World"));
        assert_eq!(item.size, Some(18));
    }

    #[test]
    fn plain_only_stores_html_payload_as_plain_text() {
        let (_d, s) = store();
        let item = build_item_with_settings(
            &s,
            &text_payload("Hello World", Some("<b>Hello</b> World"), None),
            &Capture::default(),
            &Sensitive::default(),
            true,
        )
        .unwrap()
        .unwrap();

        assert_eq!(item.sub_kind, None);
        assert_eq!(item.content, "Hello World");
        assert_eq!(item.search_text.as_deref(), Some("Hello World"));
        assert_eq!(item.summary.as_deref(), Some("Hello World"));
    }

    #[test]
    fn html_without_os_plain_is_skipped() {
        // Without OS plain text the whole item is dropped: the list can only render the summary
        // (made from plain text), so an empty plain text means a card with nothing to show.
        let (_d, s) = store();
        let item = build_item(&s, &text_payload("", Some("<p>only html</p>"), None)).unwrap();
        assert!(item.is_none());
    }

    #[test]
    fn rtf_uses_os_plain_text_for_search() {
        let (_d, s) = store();
        let item = build_item(
            &s,
            &text_payload("plain repr", None, Some(r"{\rtf1 plain repr}")),
        )
        .unwrap()
        .unwrap();
        assert_eq!(item.sub_kind, Some(ClipboardSubKind::Rtf));
        assert_eq!(item.content, r"{\rtf1 plain repr}");
        assert_eq!(item.search_text.as_deref(), Some("plain repr"));
        assert_eq!(item.size, Some(18));
    }

    #[test]
    fn text_size_uses_utf8_bytes() {
        let (_d, s) = store();
        let item = build_item(&s, &text_payload("你好", None, None))
            .unwrap()
            .unwrap();

        assert_eq!(item.size, Some(6));
    }

    #[test]
    fn text_limit_allows_equal_size_and_skips_larger_content() {
        let (_d, s) = store();
        let capture = Capture {
            max_text_mb: 1,
            ..Capture::default()
        };
        let exact = "a".repeat(1024 * 1024);
        let larger = format!("{exact}a");

        let exact_item = build_item_with_settings(
            &s,
            &text_payload(&exact, None, None),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap();
        let larger_item = build_item_with_settings(
            &s,
            &text_payload(&larger, None, None),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap();

        assert!(exact_item.is_some());
        assert!(larger_item.is_none());
    }

    #[test]
    fn text_limit_zero_is_unlimited() {
        let (_d, s) = store();
        let capture = Capture {
            max_text_mb: 0,
            ..Capture::default()
        };
        let text = "a".repeat(1024 * 1024 + 1);
        let item = build_item_with_settings(
            &s,
            &text_payload(&text, None, None),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap();

        assert!(item.is_some());
    }

    #[test]
    fn rich_text_over_limit_falls_back_to_plain_text() {
        let (_d, s) = store();
        let capture = Capture {
            max_text_mb: 1,
            ..Capture::default()
        };
        let html = format!("<p>{}</p>", "a".repeat(1024 * 1024));
        let rtf = format!(r"{{\rtf1 {}}}", "a".repeat(1024 * 1024));
        let item = build_item_with_settings(
            &s,
            &text_payload("visible", Some(&html), Some(&rtf)),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap()
        .expect("the plain text is within the limit");

        assert_eq!(item.sub_kind, None);
        assert_eq!(item.content, "visible");
    }

    #[test]
    fn rich_text_over_limit_falls_back_to_rtf_within_it() {
        let (_d, s) = store();
        let capture = Capture {
            max_text_mb: 1,
            ..Capture::default()
        };
        let html = format!("<p>{}</p>", "a".repeat(1024 * 1024));
        let item = build_item_with_settings(
            &s,
            &text_payload("visible", Some(&html), Some(r"{\rtf1 visible}")),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap()
        .expect("the RTF is within the limit");

        assert_eq!(item.sub_kind, Some(ClipboardSubKind::Rtf));
    }

    #[test]
    fn plain_only_limit_uses_plain_text_bytes() {
        let (_d, s) = store();
        let capture = Capture {
            max_text_mb: 1,
            ..Capture::default()
        };
        let html = format!("<p>{}</p>", "a".repeat(1024 * 1024));
        let item = build_item_with_settings(
            &s,
            &text_payload("visible", Some(&html), None),
            &capture,
            &Sensitive::default(),
            true,
        )
        .unwrap();

        assert!(item.is_some());
    }

    #[test]
    fn disabled_plain_text_yields_none() {
        let (_d, s) = store();
        let capture = Capture {
            text: false,
            ..Capture::default()
        };
        let item = build_item_with_settings(
            &s,
            &text_payload("hello", None, None),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap();
        assert!(item.is_none());
    }

    #[test]
    fn disabled_html_falls_back_to_plain_text_payload() {
        let (_d, s) = store();
        let capture = Capture {
            html: false,
            ..Capture::default()
        };
        let item = build_item_with_settings(
            &s,
            &text_payload("Hello World", Some("<b>Hello</b> World"), None),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(item.sub_kind, None);
        assert_eq!(item.content, "Hello World");
    }

    #[test]
    fn disabled_rtf_falls_back_to_plain_text_payload() {
        let (_d, s) = store();
        let capture = Capture {
            rtf: false,
            ..Capture::default()
        };
        let item = build_item_with_settings(
            &s,
            &text_payload("plain repr", None, Some(r"{\rtf1 plain repr}")),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(item.sub_kind, None);
        assert_eq!(item.content, "plain repr");
    }

    #[test]
    fn custom_capture_order_can_prefer_plain_text_over_html() {
        let (_d, s) = store();
        let capture = Capture {
            order: vec![
                CaptureKind::Text,
                CaptureKind::Html,
                CaptureKind::Rtf,
                CaptureKind::Image,
                CaptureKind::Files,
            ],
            ..Capture::default()
        };
        let item = build_item_with_settings(
            &s,
            &text_payload("Hello World", Some("<b>Hello</b> World"), None),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(item.sub_kind, None);
        assert_eq!(item.content, "Hello World");
    }

    #[test]
    fn disabled_html_still_allows_enabled_rtf_payload() {
        let (_d, s) = store();
        let capture = Capture {
            html: false,
            ..Capture::default()
        };
        let item = build_item_with_settings(
            &s,
            &text_payload(
                "plain repr",
                Some("<b>plain repr</b>"),
                Some(r"{\rtf1 plain repr}"),
            ),
            &capture,
            &Sensitive::default(),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(item.sub_kind, Some(ClipboardSubKind::Rtf));
        assert_eq!(item.content, r"{\rtf1 plain repr}");
        assert_eq!(item.search_text.as_deref(), Some("plain repr"));
    }

    #[test]
    fn collect_secrets_marks_token_text_sensitive() {
        let (_d, s) = store();
        let item = build_item_with_settings(
            &s,
            &text_payload("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890", None, None),
            &Capture::default(),
            &Sensitive {
                ignore_concealed: true,
                collect_secrets: true,
                redact_secrets: false,
            },
            false,
        )
        .unwrap()
        .unwrap();

        assert_eq!(item.kind, ClipboardKind::Text);
        assert_eq!(item.content, "sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890");
        assert!(item.is_sensitive);
    }

    #[test]
    fn collect_secrets_disabled_skips_token_text() {
        let (_d, s) = store();
        let item = build_item_with_settings(
            &s,
            &text_payload("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890", None, None),
            &Capture::default(),
            &Sensitive {
                ignore_concealed: true,
                collect_secrets: false,
                redact_secrets: true,
            },
            false,
        )
        .unwrap();

        assert!(item.is_none());
    }

    #[test]
    fn redact_secrets_marks_token_text_sensitive() {
        let (_d, s) = store();
        let item = build_item_with_settings(
            &s,
            &text_payload("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890", None, None),
            &Capture::default(),
            &Sensitive {
                ignore_concealed: true,
                collect_secrets: true,
                redact_secrets: true,
            },
            false,
        )
        .unwrap()
        .unwrap();

        assert_eq!(item.kind, ClipboardKind::Text);
        assert_eq!(item.content, "sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890");
        assert!(item.is_sensitive);
    }

    #[test]
    fn default_sensitive_settings_collect_and_mark_token_text() {
        let (_d, s) = store();
        let item = build_item_with_settings(
            &s,
            &text_payload("sk-abcdefghijklmnopqrstuvwxyzABCDE1234567890", None, None),
            &Capture::default(),
            &Sensitive::default(),
            false,
        )
        .unwrap()
        .unwrap();

        assert!(item.is_sensitive);
    }

    #[test]
    fn sensitive_settings_keep_plain_text_unmarked() {
        let (_d, s) = store();
        let item = build_item_with_settings(
            &s,
            &text_payload("hello clipboard", None, None),
            &Capture::default(),
            &Sensitive {
                ignore_concealed: true,
                collect_secrets: true,
                redact_secrets: true,
            },
            false,
        )
        .unwrap()
        .unwrap();

        assert_eq!(item.content, "hello clipboard");
        assert!(!item.is_sensitive);
    }

    #[test]
    fn files_join_with_newline() {
        let (_d, s) = store();
        let payload = ClipboardPayload::Files(vec!["/a/b.txt".to_owned(), "/c/d".to_owned()]);
        let item = build_item(&s, &payload).unwrap().unwrap();
        assert_eq!(item.kind, ClipboardKind::Files);
        assert_eq!(item.content, "/a/b.txt\n/c/d");
        assert_eq!(
            item.content_hash,
            content_hash(ClipboardKind::Files, "/a/b.txt\n/c/d")
        );
    }

    #[test]
    fn files_are_not_filtered_by_text_limit() {
        let (_d, s) = store();
        let capture = Capture {
            max_text_mb: 1,
            ..Capture::default()
        };
        let payload = ClipboardPayload::Files(vec!["/a/b.txt".to_owned()]);
        let item =
            build_item_with_settings(&s, &payload, &capture, &Sensitive::default(), false).unwrap();

        assert!(item.is_some());
    }

    #[test]
    fn image_is_stored_and_recorded() {
        let (_d, s) = store();
        let payload = ClipboardPayload::Image(ImagePayload {
            bytes: sample_png(20, 10),
            width: 20,
            height: 10,
        });
        let item = build_item(&s, &payload).unwrap().unwrap();
        assert_eq!(item.kind, ClipboardKind::Image);
        assert!(item.content.ends_with(".png"));
        assert_eq!(item.width, Some(20));
        assert_eq!(item.height, Some(10));
        assert!(item.size.unwrap() > 0);
        assert_eq!(
            item.content_hash,
            content_hash(ClipboardKind::Image, &item.content)
        );
        // The original image really is on disk.
        assert!(s.origin_path(&item.content).unwrap().exists());
    }

    #[test]
    fn raw_image_is_converted_stored_and_matches_the_png_item() {
        let (_d, s) = store();
        let png = sample_png(20, 10);
        let tiff = {
            let mut out = std::io::Cursor::new(Vec::new());
            image::load_from_memory(&png)
                .unwrap()
                .write_to(&mut out, image::ImageFormat::Tiff)
                .unwrap();
            out.into_inner()
        };
        let raw = ClipboardPayload::RawImage(RawImage {
            bytes: tiff,
            format: RawImageFormat::Tiff,
        });

        let item = build_item(&s, &raw).unwrap().unwrap();
        let png_item = build_item(
            &s,
            &ClipboardPayload::Image(ImagePayload {
                bytes: png,
                width: 20,
                height: 10,
            }),
        )
        .unwrap()
        .unwrap();

        assert_eq!(item.kind, ClipboardKind::Image);
        assert_eq!((item.width, item.height), (Some(20), Some(10)));
        assert!(s.origin_path(&item.content).unwrap().exists());
        // Same pixels, same PNG encoding: the same image deduplicates whichever format it came in.
        assert_eq!(item.content_hash, png_item.content_hash);
    }

    #[test]
    fn raw_image_over_the_limit_and_disabled_raw_image_yield_none() {
        let (_d, s) = store();
        let noisy = image::RgbaImage::from_fn(1024, 512, |x, y| {
            let n = x
                .wrapping_mul(2_654_435_761)
                .wrapping_add(y.wrapping_mul(40_503));
            image::Rgba([n as u8, (n >> 8) as u8, (n >> 16) as u8, 255])
        });
        let mut tiff = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(noisy)
            .write_to(&mut tiff, image::ImageFormat::Tiff)
            .unwrap();
        let raw = ClipboardPayload::RawImage(RawImage {
            bytes: tiff.into_inner(),
            format: RawImageFormat::Tiff,
        });

        let limited = Capture {
            max_image_mb: 1,
            ..Capture::default()
        };
        let disabled = Capture {
            image: false,
            ..Capture::default()
        };
        let sensitive = Sensitive::default();

        assert!(
            build_item_with_settings(&s, &raw, &limited, &sensitive, false)
                .unwrap()
                .is_none()
        );
        assert!(
            build_item_with_settings(&s, &raw, &disabled, &sensitive, false)
                .unwrap()
                .is_none()
        );
        assert!(build_item(&s, &raw).unwrap().is_some());
    }

    #[test]
    fn disabled_image_yields_none() {
        let (_d, s) = store();
        let capture = Capture {
            image: false,
            ..Capture::default()
        };
        let payload = ClipboardPayload::Image(ImagePayload {
            bytes: sample_png(20, 10),
            width: 20,
            height: 10,
        });
        let item =
            build_item_with_settings(&s, &payload, &capture, &Sensitive::default(), false).unwrap();
        assert!(item.is_none());
    }

    #[test]
    fn image_limit_skips_before_writing_origin() {
        let (_d, s) = store();
        let capture = Capture {
            max_image_mb: 1,
            ..Capture::default()
        };
        let bytes = vec![1; 1024 * 1024 + 1];
        let payload = ClipboardPayload::Image(ImagePayload {
            bytes: bytes.clone(),
            width: 20,
            height: 10,
        });
        let item =
            build_item_with_settings(&s, &payload, &capture, &Sensitive::default(), false).unwrap();

        assert!(item.is_none());
        assert!(!s
            .origin_path(&format!("{}.png", blake3::hash(&bytes).to_hex()))
            .unwrap()
            .exists());
    }

    #[test]
    fn disabled_files_yields_none() {
        let (_d, s) = store();
        let capture = Capture {
            files: false,
            ..Capture::default()
        };
        let payload = ClipboardPayload::Files(vec!["/a/b.txt".to_owned()]);
        let item =
            build_item_with_settings(&s, &payload, &capture, &Sensitive::default(), false).unwrap();
        assert!(item.is_none());
    }

    #[test]
    fn blank_text_yields_none() {
        let (_d, s) = store();
        assert!(build_item(&s, &text_payload("  \n\t", None, None))
            .unwrap()
            .is_none());
    }

    // ---- test helpers ----

    fn sample_png(w: u32, h: u32) -> Vec<u8> {
        use std::io::Cursor;
        let buf = image::RgbaImage::from_pixel(w, h, image::Rgba([1, 2, 3, 255]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(buf)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("plico-ingest-{}", uuid::Uuid::new_v4()));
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
