//! Short plain-text excerpts a card shows on demand: the result of a "Paste as" format before
//! pasting it, and the clear text of a sensitive card while the user holds it. Both only read: no
//! use count, date, last format, clipboard or event changes, and the text is never logged.

use sqlx::SqlitePool;

use super::ingest::make_summary;
use super::paste::{link_preview_title, transform_error};
use super::transform::{self, PasteFormat};
use super::view::preview_text;
use crate::core::{AppError, Result};
use crate::db::items::require_item;
use crate::db::models::ClipboardKind;
use crate::i18n::commands::Key as CommandKey;

/// What "Paste as" `format` would paste for one item, cut like a list summary. For a format that
/// also writes HTML (rich text, colored code) it is the plain text pasted next to it.
///
/// With `redact` on a sensitive item is refused, not masked: each format cuts the lines in other
/// places, so several masked previews together would show more of the secret than one does. The
/// caller turns `redact` off only when the user asked to read that card.
pub async fn paste_format_excerpt(
    pool: &SqlitePool,
    id: &str,
    format: PasteFormat,
    redact: bool,
) -> Result<String> {
    let item = require_item(pool, id).await?;
    if redact && item.is_sensitive {
        return Err(AppError::user(CommandKey::PreviewSensitiveMasked));
    }

    let link_title = if format == PasteFormat::MarkdownLink {
        link_preview_title(pool, &item.content).await
    } else {
        None
    };
    let converted = transform::preview_in_background(item, format, link_title)
        .await
        .map_err(transform_error)?;

    Ok(make_summary(&converted.text).unwrap_or_default())
}

/// The clear text of a sensitive text item, cut like a list summary. Any other item is refused:
/// its card already shows its text.
pub async fn sensitive_excerpt(pool: &SqlitePool, id: &str) -> Result<String> {
    let item = require_item(pool, id).await?;
    if item.kind != ClipboardKind::Text || !item.is_sensitive {
        log::warn!("item {id} is not a sensitive text, clear read refused");
        return Err(AppError::user(CommandKey::ItemNotFound));
    }

    Ok(make_summary(&preview_text(&item, false)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::ingest::SUMMARY_MAX_CHARS;
    use crate::db::items::{find_item_by_id, insert_item};
    use crate::db::models::{ClipboardItem, ClipboardSubKind};
    use crate::db::test_support::memory_pool;

    /// A pool holding one text item with id `a`.
    async fn pool_with(content: &str, change: impl FnOnce(&mut ClipboardItem)) -> SqlitePool {
        let pool = memory_pool().await;
        let mut item = ClipboardItem::fixture("a").with_content(ClipboardKind::Text, content);
        change(&mut item);
        insert_item(&pool, &item).await.unwrap();
        pool
    }

    fn message(result: Result<String>) -> String {
        result.unwrap_err().to_string()
    }

    #[tokio::test]
    async fn previews_a_format_and_changes_nothing() {
        let pool = pool_with("ciao a tutti", |_| {}).await;
        let before = find_item_by_id(&pool, "a").await.unwrap().unwrap();

        let text = paste_format_excerpt(&pool, "a", PasteFormat::Uppercase, true).await;

        assert_eq!(text.unwrap(), "CIAO A TUTTI");
        let after = find_item_by_id(&pool, "a").await.unwrap().unwrap();
        assert_eq!(format!("{before:?}"), format!("{after:?}"));
    }

    #[tokio::test]
    async fn preview_never_returns_html() {
        let pool = pool_with("<p><b>Hello</b> world</p>", |item| {
            item.sub_kind = Some(ClipboardSubKind::Html);
            item.search_text = Some("Hello world".to_owned());
        })
        .await;
        let markdown = paste_format_excerpt(&pool, "a", PasteFormat::Markdown, true).await;
        assert_eq!(markdown.unwrap(), "**Hello** world");

        let pool = pool_with("# Title", |_| {}).await;
        let rich = paste_format_excerpt(&pool, "a", PasteFormat::RichText, true).await;
        assert_eq!(rich.unwrap(), "# Title");
    }

    #[tokio::test]
    async fn preview_is_cut_by_characters() {
        let pool = pool_with(&"è ".repeat(SUMMARY_MAX_CHARS), |_| {}).await;
        let text = paste_format_excerpt(&pool, "a", PasteFormat::Uppercase, true)
            .await
            .unwrap();
        assert_eq!(text.chars().count(), SUMMARY_MAX_CHARS);
    }

    #[tokio::test]
    async fn preview_refuses_a_masked_item_and_a_format_that_does_not_apply() {
        let pool = pool_with("fake secret words", |item| item.is_sensitive = true).await;
        let masked = message(paste_format_excerpt(&pool, "a", PasteFormat::CodeBlock, true).await);
        assert_eq!(
            masked,
            crate::i18n::text(CommandKey::PreviewSensitiveMasked)
        );
        // Redaction off: the card is in clear too.
        assert!(
            paste_format_excerpt(&pool, "a", PasteFormat::CodeBlock, false)
                .await
                .is_ok()
        );

        let unsupported =
            message(paste_format_excerpt(&pool, "a", PasteFormat::MarkdownLink, false).await);
        assert_eq!(
            unsupported,
            crate::i18n::text(CommandKey::PasteAsUnavailable)
        );
    }

    #[tokio::test]
    async fn reads_a_sensitive_text_in_clear() {
        let pool = pool_with("  fake secret words\n", |item| item.is_sensitive = true).await;
        assert_eq!(
            sensitive_excerpt(&pool, "a").await.unwrap(),
            "fake secret words"
        );

        let pool = pool_with("<b>fake secret</b>", |item| {
            item.is_sensitive = true;
            item.sub_kind = Some(ClipboardSubKind::Html);
            item.search_text = Some("fake secret".to_owned());
        })
        .await;
        assert_eq!(sensitive_excerpt(&pool, "a").await.unwrap(), "fake secret");

        let pool = pool_with(&"x".repeat(SUMMARY_MAX_CHARS * 2), |item| {
            item.is_sensitive = true;
        })
        .await;
        let text = sensitive_excerpt(&pool, "a").await.unwrap();
        assert_eq!(text.len(), SUMMARY_MAX_CHARS);
    }

    #[tokio::test]
    async fn clear_read_refuses_other_items() {
        let not_found = crate::i18n::text(CommandKey::ItemNotFound);

        let ordinary = pool_with("una nota", |_| {}).await;
        assert_eq!(message(sensitive_excerpt(&ordinary, "a").await), not_found);
        assert_eq!(message(sensitive_excerpt(&ordinary, "b").await), not_found);

        let image = pool_with("shot.png", |item| {
            item.kind = ClipboardKind::Image;
            item.is_sensitive = true;
        })
        .await;
        assert_eq!(message(sensitive_excerpt(&image, "a").await), not_found);
    }
}
