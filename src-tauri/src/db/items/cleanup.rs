//! History cleanup: the scheduled trim (age and count, by last use) and the user's clear;
//! pinned, favorite and pinboard items always stay.

use anyhow::Context;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use super::image_file_name;
use crate::core::Result;
use crate::db::erase;
use crate::db::models::ClipboardKind;

/// From this many rows on, the search index is erased once for all of them instead of row by row
/// (about 12 ms each at 50,000 items, against 1.5 s for the whole index).
pub(crate) const BULK_DELETE_ROWS: i64 = 100;

/// The items the age rule removes; binds the cutoff.
macro_rules! expired_items {
    () => {
        "FROM clipboard_items \
         WHERE is_pinned = 0 AND is_favorite = 0 AND updated_at < ? \
           AND NOT EXISTS (SELECT 1 FROM clipboard_item_groups AS item_groups \
                           WHERE item_groups.item_id = clipboard_items.id)"
    };
}

/// The items the count rule removes; binds how many to keep. Among items that are not pinned,
/// favorite or in a pinboard only, the most recently used stay (updated_at: a copy made again moves
/// it, as in the list). In SQLite `LIMIT -1 OFFSET n` means "skip the first n, take all the rest".
macro_rules! excess_items {
    () => {
        "FROM clipboard_items WHERE id IN ( \
             SELECT id FROM clipboard_items \
             WHERE is_pinned = 0 AND is_favorite = 0 \
               AND NOT EXISTS (SELECT 1 FROM clipboard_item_groups AS item_groups \
                               WHERE item_groups.item_id = clipboard_items.id) \
             ORDER BY updated_at DESC, created_at DESC \
             LIMIT -1 OFFSET ? \
         )"
    };
}

/// History cleanup result: rows deleted + the image file names among them (for the caller to
/// delete).
#[derive(Debug, Default)]
pub struct CleanupOutcome {
    pub removed: u64,
    pub image_files: Vec<String>,
    pub removed_image_ids: std::collections::HashSet<String>,
}

/// History cleanup by "older than" and "at most N items", both by last use (`updated_at`): an old
/// item copied again counts as new, like its place at the top of the list. Pinned / favorite
/// items and items in a pinboard always stay. Returns the rows deleted and the deleted images'
/// file names.
/// `older_than = None` skips the age rule; `max_count = None` or `Some(0)` skips the count rule.
pub async fn cleanup_history(
    pool: &SqlitePool,
    older_than: Option<chrono::DateTime<chrono::Utc>>,
    max_count: Option<u32>,
) -> Result<CleanupOutcome> {
    let mut outcome = CleanupOutcome::default();
    let max_count = max_count.filter(|n| *n > 0);
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .context("failed to begin the history cleanup")?;

    // Items both rules remove count twice: near the limit that only picks the other way to erase.
    let mut expected: i64 = 0;
    if let Some(cutoff) = older_than {
        expected += sqlx::query_scalar::<_, i64>(concat!("SELECT COUNT(*) ", expired_items!()))
            .bind(cutoff)
            .fetch_one(&mut *tx)
            .await
            .context("failed to count expired clipboard items")?;
    }
    if let Some(max) = max_count {
        expected += sqlx::query_scalar::<_, i64>(concat!("SELECT COUNT(*) ", excess_items!()))
            .bind(i64::from(max))
            .fetch_one(&mut *tx)
            .await
            .context("failed to count clipboard items over the limit")?;
    }
    if expected == 0 {
        return Ok(outcome);
    }

    let bulk = expected >= BULK_DELETE_ROWS;
    if bulk {
        erase::begin_bulk(&mut tx).await?;
    }

    if let Some(cutoff) = older_than {
        let rows = sqlx::query_as::<_, (String, ClipboardKind, String)>(concat!(
            "DELETE ",
            expired_items!(),
            " RETURNING id, kind, content"
        ))
        .bind(cutoff)
        .fetch_all(&mut *tx)
        .await
        .context("failed to cleanup clipboard items by retention")?;
        absorb_deleted(&mut outcome, rows);
    }

    if let Some(max) = max_count {
        let rows = sqlx::query_as::<_, (String, ClipboardKind, String)>(concat!(
            "DELETE ",
            excess_items!(),
            " RETURNING id, kind, content"
        ))
        .bind(i64::from(max))
        .fetch_all(&mut *tx)
        .await
        .context("failed to cleanup clipboard items by max_count")?;
        absorb_deleted(&mut outcome, rows);
    }

    if bulk {
        erase::finish_bulk(&mut tx).await?;
    }
    tx.commit()
        .await
        .context("failed to commit the history cleanup")?;

    Ok(outcome)
}

/// Adds a batch of deleted rows to the outcome: counts them and collects their image file names.
fn absorb_deleted(outcome: &mut CleanupOutcome, rows: Vec<(String, ClipboardKind, String)>) {
    outcome.removed += rows.len() as u64;
    for (id, kind, content) in rows {
        if kind == ClipboardKind::Image {
            outcome.removed_image_ids.insert(id);
        }
        if let Some(name) = image_file_name(kind, content) {
            outcome.image_files.push(name);
        }
    }
}

/// Clears records and returns the rows deleted and image file names; items in a pinboard always
/// stay, favorites / pinned items stay unless deleted explicitly.
pub async fn clear_items(
    pool: &SqlitePool,
    delete_favorites: bool,
    delete_pinned: bool,
) -> Result<CleanupOutcome> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(
        "DELETE FROM clipboard_items \
         WHERE NOT EXISTS (SELECT 1 FROM clipboard_item_groups AS item_groups \
                           WHERE item_groups.item_id = clipboard_items.id)",
    );

    if !delete_favorites {
        qb.push(" AND is_favorite = 0");
    }
    if !delete_pinned {
        qb.push(" AND is_pinned = 0");
    }
    qb.push(" RETURNING id, kind, content");

    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .context("failed to begin clearing the history")?;
    erase::begin_bulk(&mut tx).await?;
    let rows = qb
        .build_query_as::<(String, ClipboardKind, String)>()
        .fetch_all(&mut *tx)
        .await
        .context("failed to clear clipboard items")?;
    erase::finish_bulk(&mut tx).await?;
    tx.commit()
        .await
        .context("failed to commit clearing the history")?;

    let mut outcome = CleanupOutcome::default();
    absorb_deleted(&mut outcome, rows);
    Ok(outcome)
}

#[cfg(test)]
mod tests;
