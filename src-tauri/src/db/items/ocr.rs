//! Text recognition queue and results: which image / files rows wait for OCR, claiming one,
//! storing or skipping its text, and dropping recognized text when an item turns sensitive.

use anyhow::Context;
use sqlx::{SqliteConnection, SqlitePool};

use super::find_item_by_id;
use crate::core::Result;
use crate::db::models::ClipboardKind;

/// A row waiting for text recognition (`ocr_status IS NULL`, migration 0006).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct OcrCandidate {
    pub id: String,
    pub kind: ClipboardKind,
    /// Image file name (`kind = image`) or the newline-joined paths (`kind = files`).
    pub content: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub is_sensitive: bool,
}

/// The newest image / files row not looked at by the OCR worker yet; new copies are therefore
/// recognized before the backfill of older ones goes on.
pub async fn next_ocr_candidate(pool: &SqlitePool) -> Result<Option<OcrCandidate>> {
    let row = sqlx::query_as::<_, OcrCandidate>(
        "SELECT id, kind, content, width, height, is_sensitive FROM clipboard_items \
         WHERE ocr_status IS NULL AND kind IN ('image', 'files') \
         ORDER BY created_at DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .context("failed to read the next item for text recognition")?;
    Ok(row)
}

/// Claims a waiting row for recognition: it is marked `failed` until a result replaces it, so an
/// image that crashes the engine is not tried again. `false` when the row is gone or taken.
pub async fn claim_ocr(pool: &SqlitePool, id: &str) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE clipboard_items SET ocr_status = 'failed' WHERE id = ? AND ocr_status IS NULL",
    )
    .bind(id)
    .execute(pool)
    .await
    .context("failed to claim item for text recognition")?;
    Ok(result.rows_affected() == 1)
}

/// Puts a claimed row back in the queue (the engine turned out to be unavailable).
pub async fn release_ocr_claim(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query(
        "UPDATE clipboard_items SET ocr_status = NULL WHERE id = ? AND ocr_status = 'failed' \
         AND ocr_text IS NULL",
    )
    .bind(id)
    .execute(pool)
    .await
    .context("failed to release item for text recognition")?;
    Ok(())
}

/// Stores the recognition result of a claimed row: `text` (`None` = the image has no text) and
/// the `search_text` the search indexes with it. The FTS trigger re-indexes the row;
/// `updated_at` stays, this is metadata. A row deleted or made sensitive meanwhile is left alone.
pub async fn store_ocr_text(
    pool: &SqlitePool,
    id: &str,
    text: Option<&str>,
    search_text: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "UPDATE clipboard_items SET ocr_text = ?, search_text = ?, ocr_status = 'done' \
         WHERE id = ? AND ocr_status = 'failed' AND is_sensitive = 0",
    )
    .bind(text)
    .bind(search_text)
    .bind(id)
    .execute(pool)
    .await
    .context("failed to store recognized text")?;
    Ok(())
}

/// Records that a claimed row was left without text on purpose (sensitive, too big, not a
/// local image file, a secret in the text).
pub async fn mark_ocr_skipped(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query(
        "UPDATE clipboard_items SET ocr_status = 'skipped' WHERE id = ? AND ocr_status = 'failed'",
    )
    .bind(id)
    .execute(pool)
    .await
    .context("failed to mark item for text recognition")?;
    Ok(())
}

/// Marks an item sensitive for good (a password manager's copy matched it) and drops what was
/// recognized in it: the text, and its part of `search_text` (the file names of a files item
/// stay).
pub async fn mark_item_sensitive(conn: &mut SqliteConnection, id: &str) -> Result<()> {
    let Some(item) = find_item_by_id(&mut *conn, id).await? else {
        return Ok(());
    };
    let search_text = match (item.kind, item.ocr_text.is_some()) {
        (ClipboardKind::Image, true) => None,
        (ClipboardKind::Files, true) => {
            Some(crate::clipboard::ingest::files_search_text(&item.content))
        }
        _ => item.search_text,
    };
    sqlx::query(
        "UPDATE clipboard_items SET is_sensitive = 1, search_text = ?, ocr_text = NULL, \
         ocr_status = CASE WHEN kind = 'text' THEN ocr_status ELSE 'skipped' END WHERE id = ?",
    )
    .bind(search_text)
    .bind(id)
    .execute(&mut *conn)
    .await
    .context("failed to mark item sensitive")?;
    Ok(())
}

/// Text recognized in an item, if any (for "copy text"); never for a sensitive item.
pub async fn find_ocr_text(pool: &SqlitePool, id: &str) -> Result<Option<String>> {
    let text: Option<Option<String>> = sqlx::query_scalar(
        "SELECT ocr_text FROM clipboard_items WHERE id = ? AND is_sensitive = 0",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .context("failed to read recognized text")?;
    Ok(text.flatten().filter(|text| !text.trim().is_empty()))
}

#[cfg(test)]
mod tests;
