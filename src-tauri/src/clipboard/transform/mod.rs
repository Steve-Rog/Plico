//! "Paste as…": turns a text item into another text form at paste time (Markdown from HTML, a
//! Markdown code block, an inline code span, a Markdown link).
//!
//! Everything here is pure and local: no network, nothing executed. The result is plain text,
//! written by [`crate::clipboard::paste::paste_item_as`]; the item in the history never changes.

mod html;
pub mod language;
mod markdown;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};
use language::Language;

/// Largest HTML converted to Markdown. Copied pages and Office documents stay well below; a
/// bigger source would take long and give Markdown nobody pastes by hand.
pub const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;

/// How long a conversion may run before the paste gives up.
const TRANSFORM_TIMEOUT: Duration = Duration::from_secs(5);

/// Stack of the conversion thread: the Markdown walk recurses once per nesting level, up to
/// `html::MAX_DEPTH`.
const TRANSFORM_STACK_BYTES: usize = 16 * 1024 * 1024;

/// A form an item can be pasted as. Matches the frontend's `PasteFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteFormat {
    Markdown,
    MarkdownLink,
    CodeBlock,
    InlineCode,
}

impl PasteFormat {
    /// Fixed menu order: the entries never move, so muscle memory works.
    pub const ALL: [PasteFormat; 4] = [
        PasteFormat::Markdown,
        PasteFormat::MarkdownLink,
        PasteFormat::CodeBlock,
        PasteFormat::InlineCode,
    ];

    fn index(self) -> u8 {
        match self {
            PasteFormat::Markdown => 1,
            PasteFormat::MarkdownLink => 2,
            PasteFormat::CodeBlock => 3,
            PasteFormat::InlineCode => 4,
        }
    }
}

/// A format offered for an item; the code block carries the language its label shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOption {
    pub format: PasteFormat,
    pub language: Option<Language>,
}

/// Why an item could not be pasted as the asked format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformError {
    /// The format does not apply to this item.
    Unsupported,
    TooLarge,
    /// Nested too deep to convert safely.
    TooComplex,
    /// An earlier conversion is still running (it went past the time limit).
    Busy,
    Failed,
}

/// The last format pasted with in this session (0 = none), highlighted in the menu. Kept in
/// memory only: no setting, no data contract.
static LAST_FORMAT: AtomicU8 = AtomicU8::new(0);

/// Set while a conversion thread runs: a timed-out conversion cannot be stopped, so another one
/// is refused until it ends instead of piling up threads on the same hostile item.
static CONVERTING: AtomicBool = AtomicBool::new(false);

/// Clears [`CONVERTING`] when the conversion thread ends, panics included.
struct ConvertingGuard;

impl Drop for ConvertingGuard {
    fn drop(&mut self) {
        CONVERTING.store(false, Ordering::Release);
    }
}

/// Remembers the format of a successful "paste as".
pub fn remember_last_format(format: PasteFormat) {
    LAST_FORMAT.store(format.index(), Ordering::Relaxed);
}

/// The format last pasted with in this session, if any.
pub fn last_format() -> Option<PasteFormat> {
    let index = LAST_FORMAT.load(Ordering::Relaxed);
    PasteFormat::ALL.into_iter().find(|f| f.index() == index)
}

/// The formats that change something for `item`, in menu order. Only text items qualify.
pub fn options_for(item: &ClipboardItem) -> Vec<FormatOption> {
    if item.kind != ClipboardKind::Text {
        return Vec::new();
    }

    let plain = plain_text(item);
    if plain.trim().is_empty() {
        return Vec::new();
    }

    PasteFormat::ALL
        .into_iter()
        .filter_map(|format| {
            let applies = match format {
                PasteFormat::Markdown => item.sub_kind == Some(ClipboardSubKind::Html),
                PasteFormat::MarkdownLink => item.sub_kind == Some(ClipboardSubKind::Url),
                PasteFormat::CodeBlock => true,
                PasteFormat::InlineCode => markdown::is_single_line(plain),
            };
            applies.then(|| FormatOption {
                format,
                language: (format == PasteFormat::CodeBlock)
                    .then(|| language::detect(plain))
                    .flatten(),
            })
        })
        .collect()
}

/// Converts `item` to `format`. `link_title` is the stored link-preview title of a URL item.
pub fn transform(
    item: &ClipboardItem,
    format: PasteFormat,
    link_title: Option<&str>,
) -> Result<String, TransformError> {
    let Some(option) = options_for(item)
        .into_iter()
        .find(|option| option.format == format)
    else {
        return Err(TransformError::Unsupported);
    };

    let plain = plain_text(item);
    match format {
        PasteFormat::Markdown => {
            if item.content.len() > MAX_HTML_BYTES {
                return Err(TransformError::TooLarge);
            }
            html::to_markdown(&item.content)
        }
        PasteFormat::MarkdownLink => Ok(markdown::link(&item.content, link_title)),
        PasteFormat::CodeBlock => Ok(markdown::code_block(plain, option.language)),
        PasteFormat::InlineCode => Ok(markdown::inline_code(plain)),
    }
}

/// Runs [`transform`] on its own thread (a big stack for deep HTML) with a time limit, so a
/// hostile document can neither overflow the async runtime's stack nor hang the paste. The limit
/// does not stop the thread: until it ends, a new conversion is refused ([`CONVERTING`]).
pub async fn transform_in_background(
    item: ClipboardItem,
    format: PasteFormat,
    link_title: Option<String>,
) -> Result<String, TransformError> {
    if CONVERTING
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        log::warn!("paste-as {format:?} refused: an earlier conversion is still running");
        return Err(TransformError::Busy);
    }

    let (sender, receiver) = tokio::sync::oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("plico-paste-as".into())
        .stack_size(TRANSFORM_STACK_BYTES)
        .spawn(move || {
            let _converting = ConvertingGuard;
            let _ = sender.send(transform(&item, format, link_title.as_deref()));
        });
    if let Err(err) = spawned {
        CONVERTING.store(false, Ordering::Release);
        log::warn!("start paste-as thread failed: {err}");
        return Err(TransformError::Failed);
    }

    match tokio::time::timeout(TRANSFORM_TIMEOUT, receiver).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => {
            log::warn!("paste-as {format:?} thread ended without a result");
            Err(TransformError::Failed)
        }
        Err(_) => {
            log::warn!("paste-as {format:?} timed out");
            Err(TransformError::Failed)
        }
    }
}

/// The plain text of a text item: the OS plain text for HTML / RTF, the content otherwise.
fn plain_text(item: &ClipboardItem) -> &str {
    match item.sub_kind {
        Some(ClipboardSubKind::Html | ClipboardSubKind::Rtf) => {
            item.search_text.as_deref().unwrap_or(&item.content)
        }
        _ => &item.content,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{build_item, ClipboardPayload, ImageStore, TextPayload};

    fn item(text: &str, html: Option<&str>) -> ClipboardItem {
        let dir = tempfile::tempdir().unwrap();
        let store = ImageStore::for_test(dir.path().join("clipboard-images"));
        let payload = ClipboardPayload::Text(TextPayload {
            text: text.to_owned(),
            html: html.map(str::to_owned),
            rtf: None,
        });
        build_item(&store, &payload).unwrap().unwrap()
    }

    fn formats(item: &ClipboardItem) -> Vec<PasteFormat> {
        options_for(item).into_iter().map(|o| o.format).collect()
    }

    #[test]
    fn offers_only_formats_that_change_something() {
        assert_eq!(
            formats(&item("Hello world", Some("<b>Hello</b> world"))),
            vec![
                PasteFormat::Markdown,
                PasteFormat::CodeBlock,
                PasteFormat::InlineCode
            ]
        );
        assert_eq!(
            formats(&item("https://example.com", None)),
            vec![
                PasteFormat::MarkdownLink,
                PasteFormat::CodeBlock,
                PasteFormat::InlineCode
            ]
        );
        assert_eq!(
            formats(&item("line one\nline two", None)),
            vec![PasteFormat::CodeBlock]
        );
    }

    #[test]
    fn code_block_option_carries_the_language() {
        let options = options_for(&item("SELECT * FROM users WHERE id = 1", None));
        let block = options
            .iter()
            .find(|o| o.format == PasteFormat::CodeBlock)
            .unwrap();
        assert_eq!(block.language, Some(language::SQL));
    }

    #[test]
    fn transforms_each_format() {
        let html = item("Hello world", Some("<p><b>Hello</b> world</p>"));
        assert_eq!(
            transform(&html, PasteFormat::Markdown, None).unwrap(),
            "**Hello** world"
        );
        assert_eq!(
            transform(&html, PasteFormat::InlineCode, None).unwrap(),
            "`Hello world`"
        );

        let url = item("https://example.com", None);
        assert_eq!(
            transform(&url, PasteFormat::MarkdownLink, Some("Example")).unwrap(),
            "[Example](https://example.com)"
        );
        assert_eq!(
            transform(&url, PasteFormat::Markdown, None),
            Err(TransformError::Unsupported)
        );
    }

    #[test]
    fn refuses_html_over_the_limit() {
        let big = format!("<p>{}</p>", "a".repeat(MAX_HTML_BYTES));
        let mut html = item("visible", Some("<p>visible</p>"));
        html.content = big;
        assert_eq!(
            transform(&html, PasteFormat::Markdown, None),
            Err(TransformError::TooLarge)
        );
    }

    #[test]
    fn remembers_the_last_format() {
        remember_last_format(PasteFormat::CodeBlock);
        assert_eq!(last_format(), Some(PasteFormat::CodeBlock));
    }

    #[tokio::test]
    async fn background_transform_returns_the_result() {
        let code = item("let x = 1;", None);
        assert_eq!(
            transform_in_background(code.clone(), PasteFormat::InlineCode, None)
                .await
                .unwrap(),
            "`let x = 1;`"
        );

        CONVERTING.store(true, Ordering::Release);
        assert_eq!(
            transform_in_background(code, PasteFormat::InlineCode, None).await,
            Err(TransformError::Busy)
        );
        CONVERTING.store(false, Ordering::Release);
    }
}
