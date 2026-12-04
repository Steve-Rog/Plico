//! "Paste as…": turns text items into another form at paste time (Markdown from HTML, rich text
//! from Markdown, a Markdown code block, an inline code span, a Markdown link, indented or
//! compact JSON, colored code, laid-out SQL, indented XML, code without prompts or line
//! numbers). Several selected items are converted together.
//!
//! Everything here is pure and local: no network, nothing executed. The result is written by
//! [`crate::clipboard::paste::paste_items_as`]; the items in the history never change.

pub mod highlight;
mod html;
mod json;
pub mod language;
mod markdown;
mod rich;
mod tidy;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};
use language::Language;

/// Largest source converted (HTML, or the text of all selected items). Copied pages and Office
/// documents stay well below; a bigger source would take long and give text nobody pastes by
/// hand.
pub const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;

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
}

impl PasteFormat {
    /// Fixed menu order: the entries never move, so muscle memory works.
    pub const ALL: [PasteFormat; 11] = [
        PasteFormat::Markdown,
        PasteFormat::RichText,
        PasteFormat::MarkdownLink,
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
/// order), in menu order. Only text items qualify. Several items are joined first: blank lines
/// between Markdown parts, a line break between links or code lines; a code span and JSON apply
/// to one item only. Runs on every menu open: a source over [`MAX_SOURCE_BYTES`] skips the text
/// checks and keeps only the formats its kind allows, which [`transform`] then refuses as too
/// large.
pub fn options_for(items: &[ClipboardItem]) -> Vec<FormatOption> {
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
    let language = (!sensitive)
        .then(|| stored_language(items).or_else(|| language::detect(&joined)))
        .flatten();
    let json = single && !large && json::is_json(&joined);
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
    let total: usize = items.iter().map(|item| item.content.len()).sum();
    if total > MAX_SOURCE_BYTES {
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
    };

    Ok(converted)
}

/// Runs [`transform`] on its own thread (a big stack for deep HTML) with a time limit, so a
/// hostile document can neither overflow the async runtime's stack nor hang the paste. The limit
/// does not stop the thread: until it ends, a new conversion is refused ([`CONVERTING`]).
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

    let (sender, receiver) = tokio::sync::oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("plico-paste-as".into())
        .stack_size(TRANSFORM_STACK_BYTES)
        .spawn(move || {
            let _converting = ConvertingGuard;
            let _ = sender.send(transform(&items, format, &link_titles));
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

/// The plain text of a text item: the OS plain text for HTML / RTF, the content otherwise.
fn plain_text(item: &ClipboardItem) -> &str {
    match item.sub_kind {
        Some(ClipboardSubKind::Html | ClipboardSubKind::Rtf) => {
            item.search_text.as_deref().unwrap_or(&item.content)
        }
        _ => &item.content,
    }
}

/// The plain text of all `items`, in order, joined with `separator`; one item is not copied
/// around its own edges.
fn join_plain(items: &[ClipboardItem], separator: &str) -> String {
    if let [item] = items {
        return plain_text(item).to_owned();
    }

    items
        .iter()
        .map(|item| plain_text(item).trim_matches(['\n', '\r']))
        .collect::<Vec<_>>()
        .join(separator)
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
            vec![PasteFormat::CodeBlock]
        );
        assert_eq!(
            formats(&[item("# Title\n\nText", None)]),
            vec![PasteFormat::RichText, PasteFormat::CodeBlock]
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
            vec![PasteFormat::Markdown, PasteFormat::CodeBlock]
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
            transform_in_background(code, PasteFormat::InlineCode, Vec::new()).await,
            Err(TransformError::Busy)
        );
        CONVERTING.store(false, Ordering::Release);
    }
}
