//! "Paste as…": turns items into another form at paste time (Markdown from HTML, rich text from
//! Markdown, a link without tracking or as Markdown, the text recognized in an image, text on one
//! line, with clean spacing or in another case, a Markdown code block, an inline code span,
//! indented or compact JSON, colored code, laid-out SQL, indented XML, code without prompts or
//! line numbers). Several selected items are converted together.
//!
//! Everything here is pure and local: no network, nothing executed. The result is written by
//! [`crate::clipboard::paste::paste_items_as`]; the items in the history never change.

pub mod highlight;
mod html;
mod json;
pub mod language;
mod link;
mod markdown;
mod rich;
mod text;
mod tidy;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};
use language::Language;

/// Largest source converted (HTML, or the text of all selected items, recognized text included).
/// Copied pages and Office documents stay well below; a bigger source would take long and give
/// text nobody pastes by hand.
pub const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;

/// How long a conversion may run before the paste gives up.
const TRANSFORM_TIMEOUT: Duration = Duration::from_secs(5);

/// How long a card preview may take, the wait for the previous one included: shorter than a paste,
/// nobody looks at a card longer than this for an excerpt.
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(2);

/// Stack of the conversion thread: the Markdown walk recurses once per nesting level, up to
/// `html::MAX_DEPTH`.
const TRANSFORM_STACK_BYTES: usize = 16 * 1024 * 1024;

/// A form an item can be pasted as. Matches the frontend's `PasteFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteFormat {
    Markdown,
    RichText,
    MarkdownLink,
    CodeBlock,
    InlineCode,
    JsonPretty,
    JsonCompact,
    ColoredCode,
    SqlFormatted,
    XmlIndented,
    WithoutPrompts,
    CleanLink,
    ImageText,
    SingleLine,
    CleanText,
    Uppercase,
    Lowercase,
    Capitalized,
}

impl PasteFormat {
    /// Fixed menu order: the entries never move, so muscle memory works. Formatted text, links,
    /// images and ordinary text come first, the code forms last. Code has none of the ordinary
    /// text forms, so there its own forms still start the menu.
    pub const ALL: [PasteFormat; 18] = [
        PasteFormat::Markdown,
        PasteFormat::RichText,
        PasteFormat::CleanLink,
        PasteFormat::MarkdownLink,
        PasteFormat::ImageText,
        PasteFormat::SingleLine,
        PasteFormat::CleanText,
        PasteFormat::Uppercase,
        PasteFormat::Lowercase,
        PasteFormat::Capitalized,
        PasteFormat::ColoredCode,
        PasteFormat::CodeBlock,
        PasteFormat::InlineCode,
        PasteFormat::JsonPretty,
        PasteFormat::JsonCompact,
        PasteFormat::SqlFormatted,
        PasteFormat::XmlIndented,
        PasteFormat::WithoutPrompts,
    ];

    fn index(self) -> u8 {
        match self {
            PasteFormat::Markdown => 1,
            PasteFormat::MarkdownLink => 2,
            PasteFormat::CodeBlock => 3,
            PasteFormat::InlineCode => 4,
            PasteFormat::RichText => 5,
            PasteFormat::JsonPretty => 6,
            PasteFormat::JsonCompact => 7,
            PasteFormat::SqlFormatted => 8,
            PasteFormat::XmlIndented => 9,
            PasteFormat::WithoutPrompts => 10,
            PasteFormat::ColoredCode => 11,
            PasteFormat::CleanLink => 12,
            PasteFormat::ImageText => 13,
            PasteFormat::SingleLine => 14,
            PasteFormat::CleanText => 15,
            PasteFormat::Uppercase => 16,
            PasteFormat::Lowercase => 17,
            PasteFormat::Capitalized => 18,
        }
    }
}

/// A format offered for an item; the code block and colored code carry the language their label
/// shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOption {
    pub format: PasteFormat,
    pub language: Option<Language>,
}

/// A converted paste: the text, and for rich text the HTML written next to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    pub text: String,
    pub html: Option<String>,
}

impl Converted {
    fn text(text: String) -> Self {
        Self { text, html: None }
    }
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

/// Held by the conversion thread of a card preview: at most one runs, next to at most one paste.
static PREVIEW_SLOT: Semaphore = Semaphore::const_new(1);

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

/// The formats that change something for `items` (one card, or a multi-selection in paste
/// order), in menu order. Text items qualify, and images with recognized text for
/// [`PasteFormat::ImageText`] only; a selection of both has no form. Several items are joined
/// first: blank lines between Markdown parts and recognized texts, a line break between links,
/// text or code lines; a code span and JSON apply to one item only. Spacing and case forms are
/// for ordinary text: not for code, nor for a link, color or path (an email address can only
/// become lowercase). Runs on every menu open: a source over [`MAX_SOURCE_BYTES`] skips the text
/// checks and keeps only the formats its kind allows, which [`transform`] then refuses as too
/// large.
pub fn options_for(items: &[ClipboardItem]) -> Vec<FormatOption> {
    if !items.is_empty() && items.iter().all(|item| recognized_text(item).is_some()) {
        return vec![FormatOption {
            format: PasteFormat::ImageText,
            language: None,
        }];
    }
    if items.is_empty() || items.iter().any(|item| item.kind != ClipboardKind::Text) {
        return Vec::new();
    }
    if items.iter().all(|item| plain_text(item).trim().is_empty()) {
        return Vec::new();
    }

    let single = items.len() == 1;
    let is_html = |item: &ClipboardItem| item.sub_kind == Some(ClipboardSubKind::Html);
    let is_rich = |item: &ClipboardItem| {
        matches!(
            item.sub_kind,
            Some(ClipboardSubKind::Html | ClipboardSubKind::Rtf)
        )
    };
    let large = items.iter().map(|item| item.content.len()).sum::<usize>() > MAX_SOURCE_BYTES;
    let joined = if large {
        String::new()
    } else {
        join_plain(items, "\n")
    };
    // A secret is never named or colored: it would add an HTML copy of it to the clipboard.
    let sensitive = items.iter().any(|item| item.is_sensitive);
    let stored = stored_language(items);
    let language = (!sensitive)
        .then(|| stored.or_else(|| language::detect(&joined)))
        .flatten();
    let json = single && !large && json::is_json(&joined);
    let writing = !large && !json && stored.is_none() && !language::looks_like_code(&joined);
    let has_case = writing && items.iter().all(|item| !is_literal(item));
    let is_email = |item: &ClipboardItem| item.sub_kind == Some(ClipboardSubKind::Email);
    let prose = has_case && !items.iter().any(is_email);
    let tidy_sql = single && !large && language == Some(language::SQL);
    let tidy_xml = single && !large && language == Some(language::XML);

    PasteFormat::ALL
        .into_iter()
        .filter_map(|format| {
            let applies = match format {
                PasteFormat::Markdown => items.iter().any(is_html),
                PasteFormat::RichText => {
                    !large
                        && !items.iter().any(is_rich)
                        && rich::looks_like_markdown(&joined, language.is_some())
                }
                PasteFormat::MarkdownLink => items
                    .iter()
                    .all(|item| item.sub_kind == Some(ClipboardSubKind::Url)),
                PasteFormat::ColoredCode => {
                    !large
                        && language.is_some_and(highlight::supports)
                        && joined.len() <= highlight::MAX_HIGHLIGHT_BYTES
                }
                PasteFormat::CodeBlock => true,
                PasteFormat::InlineCode => single && markdown::is_single_line(&joined),
                PasteFormat::JsonPretty => json && json::is_one_line(&joined),
                PasteFormat::JsonCompact => {
                    json && json::compact(&joined).len() < joined.trim().len()
                }
                PasteFormat::SqlFormatted => tidy_sql && tidy::sql(&joined).is_some(),
                PasteFormat::XmlIndented => tidy_xml && tidy::xml(&joined).is_some(),
                PasteFormat::WithoutPrompts => !large && tidy::without_prompts(&joined).is_some(),
                PasteFormat::CleanLink => {
                    items
                        .iter()
                        .all(|item| item.sub_kind == Some(ClipboardSubKind::Url))
                        && clean_links(items).is_some()
                }
                PasteFormat::ImageText => false,
                PasteFormat::SingleLine => writing && text::single_line(&joined).is_some(),
                PasteFormat::CleanText => prose && text::clean(&joined).is_some(),
                PasteFormat::Uppercase => prose && text::uppercase(&joined).is_some(),
                PasteFormat::Lowercase => has_case && text::lowercase(&joined).is_some(),
                PasteFormat::Capitalized => prose && capitalized(items).is_some(),
            };
            applies.then(|| FormatOption {
                format,
                language: matches!(format, PasteFormat::CodeBlock | PasteFormat::ColoredCode)
                    .then_some(language)
                    .flatten(),
            })
        })
        .collect()
}

/// Converts `items` to `format`. `link_titles` holds the stored link-preview title of each URL
/// item, in the same order.
pub fn transform(
    items: &[ClipboardItem],
    format: PasteFormat,
    link_titles: &[Option<String>],
) -> Result<Converted, TransformError> {
    let source = |item: &ClipboardItem| recognized_text(item).unwrap_or(&item.content).len();
    if items.iter().map(source).sum::<usize>() > MAX_SOURCE_BYTES {
        return Err(TransformError::TooLarge);
    }

    let Some(option) = options_for(items)
        .into_iter()
        .find(|option| option.format == format)
    else {
        return Err(TransformError::Unsupported);
    };

    let joined = join_plain(items, "\n");
    let converted = match format {
        PasteFormat::Markdown => {
            let mut parts = Vec::with_capacity(items.len());
            for item in items {
                if item.sub_kind == Some(ClipboardSubKind::Html) {
                    let source = crate::clipboard::cf_html::strip_header(&item.content);
                    parts.push(html::to_markdown(&source)?);
                } else {
                    parts.push(plain_text(item).trim().to_owned());
                }
            }
            Converted::text(parts.join("\n\n"))
        }
        PasteFormat::RichText => {
            let source = join_plain(items, "\n\n");
            let html = rich::to_html(&source);
            Converted {
                text: source,
                html: Some(html),
            }
        }
        PasteFormat::MarkdownLink => Converted::text(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    let title = link_titles.get(index).and_then(Option::as_deref);
                    markdown::link(&item.content, title)
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        PasteFormat::ColoredCode => {
            let language = option.language.ok_or(TransformError::Unsupported)?;
            let html =
                highlight::to_inline_html(&joined, language).ok_or(TransformError::Failed)?;
            Converted {
                text: joined,
                html: Some(html),
            }
        }
        PasteFormat::CodeBlock => Converted::text(markdown::code_block(&joined, option.language)),
        PasteFormat::InlineCode => Converted::text(markdown::inline_code(&joined)),
        PasteFormat::JsonPretty => {
            Converted::text(json::pretty(&joined).ok_or(TransformError::TooLarge)?)
        }
        PasteFormat::JsonCompact => Converted::text(json::compact(&joined)),
        PasteFormat::SqlFormatted => {
            Converted::text(tidy::sql(&joined).ok_or(TransformError::Failed)?)
        }
        PasteFormat::XmlIndented => {
            Converted::text(tidy::xml(&joined).ok_or(TransformError::Failed)?)
        }
        PasteFormat::WithoutPrompts => {
            Converted::text(tidy::without_prompts(&joined).ok_or(TransformError::Failed)?)
        }
        PasteFormat::CleanLink => {
            Converted::text(clean_links(items).ok_or(TransformError::Failed)?)
        }
        PasteFormat::ImageText => Converted::text(
            items
                .iter()
                .filter_map(recognized_text)
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("\n\n"),
        ),
        PasteFormat::SingleLine => {
            Converted::text(text::single_line(&joined).ok_or(TransformError::Failed)?)
        }
        PasteFormat::CleanText => {
            Converted::text(text::clean(&joined).ok_or(TransformError::Failed)?)
        }
        PasteFormat::Uppercase => {
            Converted::text(text::uppercase(&joined).ok_or(TransformError::Failed)?)
        }
        PasteFormat::Lowercase => {
            Converted::text(text::lowercase(&joined).ok_or(TransformError::Failed)?)
        }
        PasteFormat::Capitalized => {
            Converted::text(capitalized(items).ok_or(TransformError::Failed)?)
        }
    };

    Ok(converted)
}

/// Runs [`transform`] for a paste, on its own thread with a time limit. The limit does not stop
/// the thread: until it ends, a new conversion is refused ([`CONVERTING`]).
pub async fn transform_in_background(
    items: Vec<ClipboardItem>,
    format: PasteFormat,
    link_titles: Vec<Option<String>>,
) -> Result<Converted, TransformError> {
    if CONVERTING
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        log::warn!("paste-as {format:?} refused: an earlier conversion is still running");
        return Err(TransformError::Busy);
    }

    transform_on_thread(
        items,
        format,
        link_titles,
        TRANSFORM_TIMEOUT,
        ConvertingGuard,
    )
    .await
}

/// Runs [`transform`] on one item to show its result on a card. It never touches [`CONVERTING`],
/// so a preview cannot make a paste fail with [`TransformError::Busy`]; previews wait for each
/// other instead ([`PREVIEW_SLOT`]).
pub async fn preview_in_background(
    item: ClipboardItem,
    format: PasteFormat,
    link_title: Option<String>,
) -> Result<Converted, TransformError> {
    preview_in_slot(&PREVIEW_SLOT, PREVIEW_TIMEOUT, item, format, link_title).await
}

/// [`preview_in_background`] with its slot and its time limit, which covers both the wait for the
/// slot and the conversion.
async fn preview_in_slot(
    slot: &'static Semaphore,
    limit: Duration,
    item: ClipboardItem,
    format: PasteFormat,
    link_title: Option<String>,
) -> Result<Converted, TransformError> {
    let started = Instant::now();
    let Ok(Ok(permit)) = tokio::time::timeout(limit, slot.acquire()).await else {
        log::warn!("paste-as {format:?} preview refused: an earlier preview is still running");
        return Err(TransformError::Busy);
    };

    let left = limit.saturating_sub(started.elapsed());
    transform_on_thread(vec![item], format, vec![link_title], left, permit).await
}

/// Runs [`transform`] on its own thread (a big stack for deep HTML) with a time limit, so a
/// hostile document can neither overflow the async runtime's stack nor hang the caller. The limit
/// does not stop the thread: `running` is dropped only when the thread ends, panics included, or
/// when it cannot start.
async fn transform_on_thread(
    items: Vec<ClipboardItem>,
    format: PasteFormat,
    link_titles: Vec<Option<String>>,
    limit: Duration,
    running: impl Send + 'static,
) -> Result<Converted, TransformError> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("plico-paste-as".into())
        .stack_size(TRANSFORM_STACK_BYTES)
        .spawn(move || {
            let _running = running;
            let _ = sender.send(transform(&items, format, &link_titles));
        });
    if let Err(err) = spawned {
        log::warn!("start paste-as thread failed: {err}");
        return Err(TransformError::Failed);
    }

    match tokio::time::timeout(limit, receiver).await {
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

/// The language stored at capture (the copying editor's, or the guess then), when every item has
/// the same one.
fn stored_language(items: &[ClipboardItem]) -> Option<Language> {
    let (first, rest) = items.split_first()?;
    let tag = first.code_language.as_deref()?;
    if rest
        .iter()
        .any(|item| item.code_language.as_deref() != Some(tag))
    {
        return None;
    }

    language::from_tag(tag)
}

/// The text recognized in an image or an image file, when "copy text" offers it too: never for a
/// sensitive item.
fn recognized_text(item: &ClipboardItem) -> Option<&str> {
    item.ocr_text
        .as_deref()
        .filter(|text| item.offers_recognized_text() && !text.trim().is_empty())
}

/// Whether the text is a value, not writing: changing its case or its spaces breaks it.
fn is_literal(item: &ClipboardItem) -> bool {
    matches!(
        item.sub_kind,
        Some(ClipboardSubKind::Url | ClipboardSubKind::Color | ClipboardSubKind::Path)
    )
}

/// The links of `items` without tracking parameters, one per line; `None` when none has any.
fn clean_links(items: &[ClipboardItem]) -> Option<String> {
    let cleaned: Vec<Option<String>> = items
        .iter()
        .map(|item| link::without_tracking(&item.content))
        .collect();
    if cleaned.iter().all(Option::is_none) {
        return None;
    }

    let links = items.iter().zip(cleaned);
    let lines: Vec<String> = links
        .map(|(item, clean)| clean.unwrap_or_else(|| item.content.trim().to_owned()))
        .collect();
    Some(lines.join("\n"))
}

/// `items` joined like [`join_plain`], each starting with a capital letter (see
/// [`text::capitalized`]); `None` when none changes.
fn capitalized(items: &[ClipboardItem]) -> Option<String> {
    let texts: Vec<&str> = items.iter().map(plain_text).collect();
    let converted: Vec<Option<String>> = texts.iter().map(|text| text::capitalized(text)).collect();
    if converted.iter().all(Option::is_none) {
        return None;
    }

    let parts: Vec<&str> = converted
        .iter()
        .zip(texts)
        .map(|(converted, text)| converted.as_deref().unwrap_or(text))
        .collect();
    Some(join_texts(&parts, "\n"))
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

/// The plain text of all `items`, in order, joined with `separator`.
fn join_plain(items: &[ClipboardItem], separator: &str) -> String {
    let texts: Vec<&str> = items.iter().map(plain_text).collect();
    join_texts(&texts, separator)
}

/// `texts` joined with `separator`, without the line breaks at their edges; a single text stays
/// as it is.
fn join_texts(texts: &[&str], separator: &str) -> String {
    if let [text] = texts {
        return (*text).to_owned();
    }

    texts
        .iter()
        .map(|text| text.trim_matches(['\n', '\r']))
        .collect::<Vec<_>>()
        .join(separator)
}

#[cfg(test)]
mod tests {
    use tokio::sync::SemaphorePermit;

    use super::*;
    use crate::clipboard::{build_item, ClipboardPayload, ImageStore, TextPayload};

    fn item(text: &str, html: Option<&str>) -> ClipboardItem {
        let dir = tempfile::tempdir().unwrap();
        let store = ImageStore::for_test(dir.path().join("clipboard-images"));
        let payload = ClipboardPayload::Text(TextPayload {
            text: text.to_owned(),
            html: html.map(str::to_owned),
            rtf: None,
            editor_mode: None,
        });
        build_item(&store, &payload).unwrap().unwrap()
    }

    fn formats(items: &[ClipboardItem]) -> Vec<PasteFormat> {
        options_for(items).into_iter().map(|o| o.format).collect()
    }

    fn text(items: &[ClipboardItem], format: PasteFormat) -> String {
        transform(items, format, &[]).unwrap().text
    }

    #[test]
    fn offers_only_formats_that_change_something() {
        assert_eq!(
            formats(&[item("Hello world", Some("<b>Hello</b> world"))]),
            vec![
                PasteFormat::Markdown,
                PasteFormat::Uppercase,
                PasteFormat::Lowercase,
                PasteFormat::CodeBlock,
                PasteFormat::InlineCode
            ]
        );
        assert_eq!(
            formats(&[item("https://example.com", None)]),
            vec![
                PasteFormat::MarkdownLink,
                PasteFormat::CodeBlock,
                PasteFormat::InlineCode
            ]
        );
        assert_eq!(
            formats(&[item("line one\nline two", None)]),
            vec![
                PasteFormat::SingleLine,
                PasteFormat::Uppercase,
                PasteFormat::Capitalized,
                PasteFormat::CodeBlock
            ]
        );
        assert_eq!(
            formats(&[item("# Title\n\nText", None)]),
            vec![
                PasteFormat::RichText,
                PasteFormat::SingleLine,
                PasteFormat::Uppercase,
                PasteFormat::Lowercase,
                PasteFormat::CodeBlock
            ]
        );
        assert_eq!(
            formats(&[item("{\"a\": 1}", None)]),
            vec![
                PasteFormat::ColoredCode,
                PasteFormat::CodeBlock,
                PasteFormat::InlineCode,
                PasteFormat::JsonPretty,
                PasteFormat::JsonCompact
            ]
        );
        assert_eq!(
            formats(&[item("{\n  \"a\": 1\n}", None)]),
            vec![
                PasteFormat::ColoredCode,
                PasteFormat::CodeBlock,
                PasteFormat::JsonCompact
            ]
        );
    }

    #[test]
    fn code_block_option_carries_the_language() {
        let options = options_for(&[item("SELECT * FROM users WHERE id = 1", None)]);
        let block = options
            .iter()
            .find(|o| o.format == PasteFormat::CodeBlock)
            .unwrap();
        assert_eq!(block.language, Some(language::SQL));
    }

    #[test]
    fn transforms_each_format() {
        let html = [item("Hello world", Some("<p><b>Hello</b> world</p>"))];
        assert_eq!(text(&html, PasteFormat::Markdown), "**Hello** world");
        assert_eq!(text(&html, PasteFormat::InlineCode), "`Hello world`");

        let url = [item("https://example.com", None)];
        assert_eq!(
            transform(&url, PasteFormat::MarkdownLink, &[Some("Example".into())])
                .unwrap()
                .text,
            "[Example](https://example.com)"
        );
        assert_eq!(
            transform(&url, PasteFormat::Markdown, &[]),
            Err(TransformError::Unsupported)
        );

        let markdown = [item("# Title", None)];
        let rich = transform(&markdown, PasteFormat::RichText, &[]).unwrap();
        assert_eq!(rich.text, "# Title");
        assert!(rich.html.unwrap().contains("<h1>Title</h1>"));

        let json = [item("{\"a\":[1,2]}", None)];
        assert_eq!(
            text(&json, PasteFormat::JsonPretty),
            "{\n  \"a\": [\n    1,\n    2\n  ]\n}"
        );
    }

    #[test]
    fn joins_a_multi_selection() {
        let mixed = [
            item("Intro", Some("<h2>Intro</h2>")),
            item("plain line", None),
        ];
        assert_eq!(
            formats(&mixed),
            vec![
                PasteFormat::Markdown,
                PasteFormat::SingleLine,
                PasteFormat::Uppercase,
                PasteFormat::Lowercase,
                PasteFormat::Capitalized,
                PasteFormat::CodeBlock
            ]
        );
        assert_eq!(
            text(&mixed, PasteFormat::Markdown),
            "## Intro\n\nplain line"
        );

        let code = [item("let a = 1;\n", None), item("let b = 2;", None)];
        assert_eq!(
            text(&code, PasteFormat::CodeBlock),
            "```\nlet a = 1;\nlet b = 2;\n```"
        );

        let links = [item("https://a.dev", None), item("https://b.dev", None)];
        assert_eq!(
            transform(&links, PasteFormat::MarkdownLink, &[Some("A".into()), None])
                .unwrap()
                .text,
            "[A](https://a.dev)\n<https://b.dev>"
        );

        let notes = [item("# One", None), item("- a\n- b", None)];
        let rich = transform(&notes, PasteFormat::RichText, &[]).unwrap();
        assert_eq!(rich.text, "# One\n\n- a\n- b");
    }

    fn image(recognized: Option<&str>) -> ClipboardItem {
        let mut item =
            ClipboardItem::fixture("shot").with_content(ClipboardKind::Image, "shot.png");
        item.has_ocr_text = recognized.is_some();
        item.ocr_text = recognized.map(str::to_owned);
        item
    }

    const WRITING_FORMS: [PasteFormat; 5] = [
        PasteFormat::SingleLine,
        PasteFormat::CleanText,
        PasteFormat::Uppercase,
        PasteFormat::Lowercase,
        PasteFormat::Capitalized,
    ];

    #[test]
    fn converts_ordinary_text() {
        let note = [item("è  una nota\nsu Roma 👋", None)];
        assert_eq!(
            formats(&note),
            [&WRITING_FORMS[..], &[PasteFormat::CodeBlock]].concat()
        );
        for (format, expected) in [
            (PasteFormat::SingleLine, "è  una nota su Roma 👋"),
            (PasteFormat::CleanText, "è una nota\nsu Roma 👋"),
            (PasteFormat::Uppercase, "È  UNA NOTA\nSU ROMA 👋"),
            (PasteFormat::Lowercase, "è  una nota\nsu roma 👋"),
            (PasteFormat::Capitalized, "È  una nota\nsu Roma 👋"),
        ] {
            assert_eq!(text(&note, format), expected);
        }

        let rich = [item("ciao  a tutti", Some("<p>ciao  a tutti</p>"))];
        assert_eq!(text(&rich, PasteFormat::CleanText), "ciao a tutti");
        assert_eq!(formats(&[item("你好，世界", None)]).len(), 2);
    }

    #[test]
    fn keeps_writing_forms_away_from_code_and_values() {
        for code in [
            "fn main() {\n    let mut x = 1;\n    println!(\"{x}\");\n}",
            "{\n  \"name\":  \"a\"\n}",
            "select id from users\nwhere id = 1",
        ] {
            let mut code = item(code, None);
            assert!(!formats(&[code.clone()])
                .iter()
                .any(|f| WRITING_FORMS.contains(f)));
            code.is_sensitive = true;
            assert!(!formats(&[code]).iter().any(|f| WRITING_FORMS.contains(f)));
        }
        // A path only counts as one when it exists, so its sub-kind is set by hand.
        let mut path = item("/srv/Dati/a  b.txt", None);
        path.sub_kind = Some(ClipboardSubKind::Path);
        for value in [
            item("https://example.com/Page", None),
            item("#ff00Aa", None),
            path,
        ] {
            assert!(!formats(&[value]).iter().any(|f| WRITING_FORMS.contains(f)));
        }

        let email = [item("Mario.Rossi@Example.com", None)];
        assert_eq!(
            formats(&email),
            vec![
                PasteFormat::Lowercase,
                PasteFormat::CodeBlock,
                PasteFormat::InlineCode
            ]
        );
    }

    #[test]
    fn code_forms_come_after_every_other_form() {
        let first_code = PasteFormat::ALL
            .iter()
            .position(|format| *format == PasteFormat::ColoredCode)
            .unwrap();
        let (others, code) = PasteFormat::ALL.split_at(first_code);

        assert_eq!(code.len(), 8);
        assert!(!others.contains(&PasteFormat::CodeBlock));
        assert!(WRITING_FORMS.iter().all(|format| others.contains(format)));
    }

    #[test]
    fn every_format_has_its_own_index() {
        let indexes: std::collections::HashSet<u8> = PasteFormat::ALL
            .iter()
            .map(|format| format.index())
            .collect();
        assert_eq!(indexes.len(), PasteFormat::ALL.len());
        assert!(!indexes.contains(&0));
    }

    #[test]
    fn cleans_links() {
        let tracked = item("https://example.com/a?id=1&utm_source=x", None);
        let plain = item("https://example.com/b?id=2", None);
        assert_eq!(
            formats(std::slice::from_ref(&tracked))[..2],
            [PasteFormat::CleanLink, PasteFormat::MarkdownLink]
        );
        assert!(!formats(std::slice::from_ref(&plain)).contains(&PasteFormat::CleanLink));
        assert_eq!(
            text(&[tracked.clone(), plain], PasteFormat::CleanLink),
            "https://example.com/a?id=1\nhttps://example.com/b?id=2"
        );

        let mixed = [tracked, item("una nota", None)];
        assert!(!formats(&mixed).contains(&PasteFormat::CleanLink));
        assert_eq!(
            transform(&mixed, PasteFormat::CleanLink, &[]),
            Err(TransformError::Unsupported)
        );
    }

    #[test]
    fn pastes_the_text_of_images() {
        let shot = image(Some("Perché no?\n你好 👋\n"));
        assert_eq!(
            formats(std::slice::from_ref(&shot)),
            vec![PasteFormat::ImageText]
        );
        assert_eq!(
            text(std::slice::from_ref(&shot), PasteFormat::ImageText),
            "Perché no?\n你好 👋"
        );
        assert_eq!(
            text(&[shot.clone(), image(Some("due"))], PasteFormat::ImageText),
            "Perché no?\n你好 👋\n\ndue"
        );

        let mut file = image(Some("scan"));
        file.kind = ClipboardKind::Files;
        assert_eq!(formats(&[file]), vec![PasteFormat::ImageText]);

        assert!(formats(&[shot.clone(), image(None)]).is_empty());
        assert!(formats(&[shot.clone(), item("nota", None)]).is_empty());
        assert!(formats(&[image(Some("  \n"))]).is_empty());
        assert!(!formats(&[item("nota", None)]).contains(&PasteFormat::ImageText));

        // As both SELECTs load a sensitive image.
        let mut secret = shot;
        secret.is_sensitive = true;
        secret.has_ocr_text = false;
        assert_eq!(
            transform(&[secret], PasteFormat::ImageText, &[]),
            Err(TransformError::Unsupported)
        );
    }

    #[test]
    fn converts_a_multi_selection_of_text() {
        let notes = [item("prima nota\n", None), item("seconda  nota", None)];
        assert_eq!(
            text(&notes, PasteFormat::SingleLine),
            "prima nota seconda  nota"
        );
        assert_eq!(
            text(&notes, PasteFormat::CleanText),
            "prima nota\nseconda nota"
        );
        assert_eq!(
            text(&notes, PasteFormat::Capitalized),
            "Prima nota\nSeconda  nota"
        );
        assert_eq!(
            text(&notes, PasteFormat::Uppercase),
            "PRIMA NOTA\nSECONDA  NOTA"
        );
    }

    #[test]
    fn offers_no_writing_form_for_empty_or_oversized_text() {
        let mut note = item("nota", None);
        note.content = "  \n ".to_owned();
        assert!(formats(&[note.clone()]).is_empty());

        note.content = "una riga\n".repeat(MAX_SOURCE_BYTES / 9 + 1);
        assert_eq!(formats(&[note.clone()]), vec![PasteFormat::CodeBlock]);
        for format in WRITING_FORMS {
            assert_eq!(
                transform(&[note.clone()], format, &[]),
                Err(TransformError::TooLarge)
            );
        }

        let huge = image(Some(&"a".repeat(MAX_SOURCE_BYTES + 1)));
        assert_eq!(
            transform(&[huge], PasteFormat::ImageText, &[]),
            Err(TransformError::TooLarge)
        );
    }

    #[test]
    fn refuses_sources_over_the_limit() {
        let big = format!("<p>{}</p>", "a".repeat(MAX_SOURCE_BYTES));
        let mut html = item("visible", Some("<p>visible</p>"));
        html.content = big;
        assert_eq!(
            transform(&[html], PasteFormat::Markdown, &[]),
            Err(TransformError::TooLarge)
        );
    }

    #[test]
    fn colored_code_needs_a_language() {
        let code = [item(
            "fn main() {\n    let mut x = 1;\n    println!(\"{x}\");\n}",
            None,
        )];
        let colored = options_for(&code)
            .into_iter()
            .find(|o| o.format == PasteFormat::ColoredCode)
            .unwrap();
        assert_eq!(colored.language, Some(language::RUST));

        let pasted = transform(&code, PasteFormat::ColoredCode, &[]).unwrap();
        assert_eq!(pasted.text, code[0].content);
        assert!(pasted.html.unwrap().contains("<pre style="));

        let prose = [item("line one\nline two", None)];
        assert!(!formats(&prose).contains(&PasteFormat::ColoredCode));
    }

    #[test]
    fn offers_tidying_for_sql_xml_and_prompts() {
        let sql = [item("select id from users where id = 1", None)];
        assert!(formats(&sql).contains(&PasteFormat::SqlFormatted));
        assert_eq!(
            text(&sql, PasteFormat::SqlFormatted),
            "select\n  id\nfrom\n  users\nwhere\n  id = 1"
        );

        let xml = [item("<?xml version=\"1.0\"?><a><b/></a>", None)];
        assert!(formats(&xml).contains(&PasteFormat::XmlIndented));

        let shell = [item("$ cargo build\n$ cargo test", None)];
        assert!(formats(&shell).contains(&PasteFormat::WithoutPrompts));
        assert_eq!(
            text(&shell, PasteFormat::WithoutPrompts),
            "cargo build\ncargo test"
        );

        let prose = [item("Just a sentence.", None)];
        assert!(!formats(&prose).iter().any(|f| matches!(
            f,
            PasteFormat::SqlFormatted | PasteFormat::XmlIndented | PasteFormat::WithoutPrompts
        )));
    }

    #[test]
    fn remembers_the_last_format() {
        remember_last_format(PasteFormat::CodeBlock);
        assert_eq!(last_format(), Some(PasteFormat::CodeBlock));
    }

    #[tokio::test]
    async fn background_transform_returns_the_result() {
        let code = vec![item("let x = 1;", None)];
        assert_eq!(
            transform_in_background(code.clone(), PasteFormat::InlineCode, Vec::new())
                .await
                .unwrap()
                .text,
            "`let x = 1;`"
        );

        CONVERTING.store(true, Ordering::Release);
        assert_eq!(
            transform_in_background(code.clone(), PasteFormat::InlineCode, Vec::new()).await,
            Err(TransformError::Busy)
        );
        // The other way round a running paste does not stop a preview either.
        assert_eq!(
            preview_in_background(code[0].clone(), PasteFormat::InlineCode, None)
                .await
                .unwrap()
                .text,
            "`let x = 1;`"
        );
        CONVERTING.store(false, Ordering::Release);

        // A paste works while a preview runs, even one stuck past its time limit.
        let preview = PREVIEW_SLOT.acquire().await.unwrap();
        assert!(
            transform_in_background(code, PasteFormat::InlineCode, Vec::new())
                .await
                .is_ok()
        );
        drop(preview);
    }

    #[tokio::test]
    async fn previews_run_one_at_a_time() {
        static SLOT: Semaphore = Semaphore::const_new(1);
        let preview = |limit| {
            let code = item("let x = 1;", None);
            preview_in_slot(&SLOT, limit, code, PasteFormat::InlineCode, None)
        };

        let running = SLOT.acquire().await.unwrap();
        assert_eq!(
            preview(Duration::from_millis(20)).await,
            Err(TransformError::Busy)
        );

        let (waited, ()) = tokio::join!(preview(PREVIEW_TIMEOUT), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            drop(running);
        });
        assert_eq!(waited.unwrap().text, "`let x = 1;`");
    }

    #[tokio::test]
    async fn the_slot_is_free_only_when_the_thread_ends() {
        static SLOT: Semaphore = Semaphore::const_new(1);
        /// Keeps the thread alive, like a conversion past its limit, until the test lets it end.
        struct Stuck(
            std::sync::mpsc::Receiver<()>,
            #[expect(dead_code, reason = "held until the thread ends")] SemaphorePermit<'static>,
        );
        impl Drop for Stuck {
            fn drop(&mut self) {
                let _ = self.0.recv();
            }
        }

        let (finish, wait) = std::sync::mpsc::channel();
        let stuck = Stuck(wait, SLOT.acquire().await.unwrap());
        let code = vec![item("let x = 1;", None)];
        let _ = transform_on_thread(
            code,
            PasteFormat::InlineCode,
            Vec::new(),
            Duration::ZERO,
            stuck,
        )
        .await;
        assert_eq!(SLOT.available_permits(), 0);

        finish.send(()).unwrap();
        let freed = tokio::time::timeout(Duration::from_secs(5), SLOT.acquire()).await;
        assert!(freed.is_ok());
    }
}
