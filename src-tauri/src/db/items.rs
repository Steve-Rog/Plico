use anyhow::Context;
use blake3::Hasher;
use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime, TimeDelta, TimeZone, Utc};
use sqlx::{QueryBuilder, Sqlite, SqliteExecutor, SqlitePool};

use crate::core::Result;
use crate::db::models::{
    ClipboardDateFilter, ClipboardGroupFilter, ClipboardItem, ClipboardItemQuery,
    ClipboardItemSort, ClipboardKind, ClipboardTypeFilter,
};

const SELECT_ITEM: &str = "SELECT id, kind, sub_kind, group_id, source_app_id, content, \
     content_hash, search_text, summary, file_types, size, width, height, use_count, is_favorite, is_pinned, \
     is_sensitive, platform, note, created_at, updated_at, \
     ocr_text, ocr_status, (ocr_text IS NOT NULL AND is_sensitive = 0) AS has_ocr_text, \
     code_language, \
     (SELECT group_concat(item_groups.group_id, ',') FROM clipboard_item_groups AS item_groups \
      WHERE item_groups.item_id = clipboard_items.id) AS group_ids \
     FROM clipboard_items";

/// Slim SELECT for list / single-item refreshes: text items get `content` emptied and no item
/// carries `search_text` (it can hold a whole document or the text recognized in an image),
/// the frontend renders `summary`. HTML/RTF/long plain text can be huge (a whole document),
/// and sending it over IPC into the DOM is the most expensive step; for image/files `content`
/// is a
/// file name / path list and stays. Preview/writeback use [`find_item_by_id`] for the full content.
///
/// The LEFT JOIN on `clipboard_apps` also brings the source app name / icon file name back,
/// so the frontend needs no extra app lookup.
const LIST_SELECT_ITEM: &str = "SELECT clipboard_items.id, clipboard_items.kind, \
     clipboard_items.sub_kind, clipboard_items.group_id, clipboard_items.source_app_id, \
     CASE WHEN clipboard_items.kind = 'text' \
          AND (clipboard_items.sub_kind IS NOT 'url' OR clipboard_items.is_sensitive) THEN '' \
          ELSE clipboard_items.content END AS content, \
     clipboard_items.content_hash, \
     NULL AS search_text, \
     clipboard_items.summary, clipboard_items.file_types, clipboard_items.size, \
     clipboard_items.width, clipboard_items.height, clipboard_items.use_count, \
     clipboard_items.is_favorite, clipboard_items.is_pinned, \
     clipboard_items.is_sensitive, \
     clipboard_items.platform, clipboard_items.note, \
     clipboard_items.created_at, clipboard_items.updated_at, \
     (clipboard_items.ocr_text IS NOT NULL AND clipboard_items.is_sensitive = 0) AS has_ocr_text, \
     clipboard_items.code_language, \
     clipboard_apps.name AS source_app_name, \
     clipboard_apps.icon_file AS source_app_icon_file, \
     (SELECT group_concat(item_groups.group_id, ',') FROM clipboard_item_groups AS item_groups \
      WHERE item_groups.item_id = clipboard_items.id) AS group_ids \
     FROM clipboard_items \
     LEFT JOIN clipboard_apps ON clipboard_apps.id = clipboard_items.source_app_id";

/// Result of a deduplicated insert: `id` is the row in effect (the existing row on a hit, the new
/// one otherwise),
/// `deduplicated` says whether existing content matched (then only `use_count + 1`, no new row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsertResult {
    pub id: String,
    pub deduplicated: bool,
}

/// Dedup fingerprint: `blake3("<kind>:<content>")`.
/// The `kind` prefix keeps text and files with the same string from counting as duplicates.
/// Text hashes its content string; for image/files `content` is a stored reference / path list,
/// and a caller holding the raw bytes may hash those for `content_hash` instead.
pub fn content_hash(kind: ClipboardKind, content: &str) -> String {
    let mut hasher = Hasher::new();
    hasher.update(kind_tag(kind).as_bytes());
    hasher.update(b":");
    hasher.update(content.as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn kind_tag(kind: ClipboardKind) -> &'static str {
    match kind {
        ClipboardKind::Text => "text",
        ClipboardKind::Image => "image",
        ClipboardKind::Files => "files",
    }
}

/// Main insert entry: deduplicated by `item.content_hash`.
/// An existing record → [`increment_item_use_count`] bumps it and sets `updated_at` to `used_at`
/// (when the content was copied: an image converted later still sorts where it was copied), no
/// new row;
/// otherwise [`insert_item`] inserts it. Returns the row id in effect and whether it was a dedup.
pub async fn upsert_item(
    pool: &SqlitePool,
    item: &ClipboardItem,
    used_at: DateTime<Utc>,
) -> Result<UpsertResult> {
    if let Some(existing) = find_item_by_content_hash(pool, &item.content_hash).await? {
        increment_item_use_count(pool, &existing.id, used_at).await?;
        if item.is_sensitive && !existing.is_sensitive {
            mark_item_sensitive(pool, &existing.id).await?;
        }
        // Rows from before migration 0007 learn their language when copied again.
        if existing.code_language.is_none() && item.code_language.is_some() {
            if let Err(err) =
                set_code_language(pool, &existing.id, item.code_language.as_deref()).await
            {
                log::warn!("set code language of a repeated copy failed: {err:?}");
            }
        }
        return Ok(UpsertResult {
            id: existing.id,
            deduplicated: true,
        });
    }

    insert_item(pool, item).await?;
    Ok(UpsertResult {
        id: item.id.clone(),
        deduplicated: false,
    })
}

/// Sets the programming language of an item; metadata, so `updated_at` stays.
async fn set_code_language(pool: &SqlitePool, id: &str, language: Option<&str>) -> Result<()> {
    sqlx::query("UPDATE clipboard_items SET code_language = ? WHERE id = ?")
        .bind(language)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to set the code language")?;
    Ok(())
}

/// The latest record with this `content_hash` (uses the `idx_clipboard_items_content_hash`
/// index).
pub async fn find_item_by_content_hash(
    pool: &SqlitePool,
    hash: &str,
) -> Result<Option<ClipboardItem>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_ITEM);
    qb.push(" WHERE content_hash = ")
        .push_bind(hash.to_owned())
        .push(" ORDER BY created_at DESC LIMIT 1");

    let item = qb
        .build_query_as::<ClipboardItem>()
        .fetch_optional(pool)
        .await
        .context("failed to find clipboard item by content_hash")?;
    Ok(item)
}

/// Inserts a clipboard record (no dedup; use [`upsert_item`] for that).
pub async fn insert_item(pool: &SqlitePool, item: &ClipboardItem) -> Result<()> {
    sqlx::query(
        "INSERT INTO clipboard_items \
         (id, kind, sub_kind, group_id, source_app_id, content, content_hash, search_text, \
          summary, file_types, size, width, height, use_count, is_favorite, is_pinned, is_sensitive, platform, note, \
          created_at, updated_at, ocr_text, ocr_status, code_language) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(item.id.as_str())
    .bind(item.kind)
    .bind(item.sub_kind)
    .bind(item.group_id.as_deref())
    .bind(item.source_app_id.as_deref())
    .bind(item.content.as_str())
    .bind(item.content_hash.as_str())
    .bind(item.search_text.as_deref())
    .bind(item.summary.as_deref())
    .bind(item.file_types.as_deref())
    .bind(item.size)
    .bind(item.width)
    .bind(item.height)
    .bind(item.use_count)
    .bind(item.is_favorite)
    .bind(item.is_pinned)
    .bind(item.is_sensitive)
    .bind(item.platform)
    .bind(item.note.as_deref())
    .bind(item.created_at)
    .bind(item.updated_at)
    .bind(item.ocr_text.as_deref())
    .bind(item.ocr_status.as_deref())
    .bind(item.code_language.as_deref())
    .execute(pool)
    .await
    .context("failed to insert clipboard item")?;
    Ok(())
}

/// Light query returning only items: production uses [`query_items_page`] (which adds the total);
/// this one is for unit test assertions.
#[cfg(test)]
pub async fn query_items(pool: &SqlitePool, q: &ClipboardItemQuery) -> Result<Vec<ClipboardItem>> {
    fetch_items(pool, q, SearchFilter::new(q, &Local::now())).await
}

/// List + total in one go, for the commands' [`ClipboardItemPage`]:
/// one IPC gives "this page / total under the filter / whether more pages exist".
/// `keyword` by length: ≥3 characters use FTS5 (trigram tokens), 1–2 use `LIKE '%kw%'`
/// (for short words: the trigram index needs 3 characters and never matches 1–2).
/// The date chip's period is taken in the process's local time zone, at the time of the call.
pub async fn query_items_page(
    pool: &SqlitePool,
    q: &ClipboardItemQuery,
) -> Result<(Vec<ClipboardItem>, i64)> {
    query_items_page_at(pool, q, &Local::now()).await
}

/// [`query_items_page`] with the clock and time zone of the date chip given by the caller.
async fn query_items_page_at<Tz: TimeZone>(
    pool: &SqlitePool,
    q: &ClipboardItemQuery,
    now: &DateTime<Tz>,
) -> Result<(Vec<ClipboardItem>, i64)> {
    let search = SearchFilter::new(q, now);
    if q.copy_order {
        let mut tx = pool.begin().await.context("begin copy order page")?;
        let items = fetch_items(&mut *tx, q, search.clone()).await?;
        let total = fetch_items_count(&mut *tx, q, search).await?;
        tx.commit().await.context("finish copy order page")?;
        return Ok((items, total));
    }

    let items = fetch_items(pool, q, search.clone()).await?;
    let total = fetch_items_count(pool, q, search).await?;
    Ok((items, total))
}

pub struct HistoryLocation {
    pub index: i64,
    pub offset: i64,
    pub total: i64,
    pub items: Vec<ClipboardItem>,
}

/// Finds a card in unfiltered copy order and loads two pages around it. The raw TEXT key
/// uses the same SQLite comparison as ORDER BY, including equal timestamps from imports.
pub async fn locate_history_item(pool: &SqlitePool, id: &str) -> Result<Option<HistoryLocation>> {
    const PAGE_SIZE: i64 = 30;

    let mut tx = pool.begin().await.context("begin history lookup")?;
    let created_at: Option<String> =
        sqlx::query_scalar("SELECT created_at FROM clipboard_items WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .context("find history card")?;
    let Some(created_at) = created_at else {
        return Ok(None);
    };

    let (index, total): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(CASE WHEN (created_at, id) > (?, ?) THEN 1 END), COUNT(*) \
         FROM clipboard_items",
    )
    .bind(created_at)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .context("count history card position")?;

    let offset = index.saturating_sub(PAGE_SIZE / 2).max(0) / PAGE_SIZE * PAGE_SIZE;
    let query = ClipboardItemQuery {
        copy_order: true,
        limit: PAGE_SIZE * 2,
        offset,
        ..Default::default()
    };
    let items = fetch_items(&mut *tx, &query, SearchFilter::new(&query, &Local::now())).await?;
    tx.commit().await.context("finish history lookup")?;

    Ok(Some(HistoryLocation {
        index,
        offset,
        total,
        items,
    }))
}

/// Finds one record by `id`; `None` when missing.
pub async fn find_item_by_id(pool: &SqlitePool, id: &str) -> Result<Option<ClipboardItem>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_ITEM);
    qb.push(" WHERE id = ").push_bind(id.to_owned());

    let item = qb
        .build_query_as::<ClipboardItem>()
        .fetch_optional(pool)
        .await
        .context("failed to find clipboard item by id")?;
    Ok(item)
}

/// [`find_item_by_id`] for callers that need the item: a missing one (deleted meanwhile, e.g. from
/// another window) is a user-readable error; the id goes to the log only.
pub async fn require_item(pool: &SqlitePool, id: &str) -> Result<ClipboardItem> {
    find_item_by_id(pool, id).await?.ok_or_else(|| {
        log::warn!("clipboard item not found: {id}");
        crate::core::AppError::user(crate::i18n::commands::Key::ItemNotFound)
    })
}

/// The list-view copy of one record by `id`, cut like [`fetch_items`] with [`LIST_SELECT_ITEM`]:
/// text items get `content` emptied and no item carries `search_text`; the frontend renders
/// `summary`.
/// Used when the frontend fetches one item after `clipboard://updated`, so an event-driven
/// refresh never refetches the page
/// with whole HTML/RTF. Writeback / preview, which need the full `content`, use
/// [`find_item_by_id`].
pub async fn find_item_for_list_by_id(
    pool: &SqlitePool,
    id: &str,
) -> Result<Option<ClipboardItem>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(LIST_SELECT_ITEM);
    qb.push(" WHERE clipboard_items.id = ")
        .push_bind(id.to_owned());

    let item = qb
        .build_query_as::<ClipboardItem>()
        .fetch_optional(pool)
        .await
        .context("failed to find clipboard item (list view) by id")?;
    Ok(item)
}

/// [`find_item_for_list_by_id`] for several ids in one query (the Paste Stack panel); the
/// result is in database order, the caller orders it.
pub async fn find_items_for_list_by_ids(
    pool: &SqlitePool,
    ids: &[String],
) -> Result<Vec<ClipboardItem>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let ids_json = serde_json::to_string(ids).context("failed to encode item ids")?;
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(LIST_SELECT_ITEM);
    qb.push(" WHERE clipboard_items.id IN (SELECT value FROM json_each(")
        .push_bind(ids_json)
        .push("))");

    let items = qb
        .build_query_as::<ClipboardItem>()
        .fetch_all(pool)
        .await
        .context("failed to find clipboard items (list view) by ids")?;
    Ok(items)
}

/// Toggles `is_favorite` and returns the new state.
pub async fn toggle_item_favorite(pool: &SqlitePool, id: &str) -> Result<bool> {
    let new_value: bool = sqlx::query_scalar(
        "UPDATE clipboard_items SET is_favorite = NOT is_favorite WHERE id = ? RETURNING is_favorite",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .context("failed to toggle clipboard item favorite")?;
    Ok(new_value)
}

/// Sets `is_favorite` to true, idempotent (no change for a favorite). Used by auto-favorite.
pub async fn mark_item_favorite(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query("UPDATE clipboard_items SET is_favorite = 1 WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await
        .context("failed to mark clipboard item favorite")?;
    Ok(())
}

/// Toggles `is_pinned` (pin to the top / unpin) and returns the new state.
pub async fn toggle_item_pinned(pool: &SqlitePool, id: &str) -> Result<bool> {
    let new_value: bool = sqlx::query_scalar(
        "UPDATE clipboard_items SET is_pinned = NOT is_pinned WHERE id = ? RETURNING is_pinned",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .context("failed to toggle clipboard item pinned")?;
    Ok(new_value)
}

/// Updates the note; `None` clears it.
pub async fn update_item_note(pool: &SqlitePool, id: &str, note: Option<&str>) -> Result<()> {
    sqlx::query("UPDATE clipboard_items SET note = ? WHERE id = ?")
        .bind(note)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to update clipboard item note")?;
    Ok(())
}

/// File names of all stored images (image items keep the file name in `content`).
pub async fn image_file_names(pool: &SqlitePool) -> Result<std::collections::HashSet<String>> {
    let names: Vec<String> =
        sqlx::query_scalar("SELECT content FROM clipboard_items WHERE kind = ?")
            .bind(ClipboardKind::Image)
            .fetch_all(pool)
            .await
            .context("failed to list image file names")?;
    Ok(names.into_iter().collect())
}

/// The content (newline-separated paths) of every files item, for the file-thumbnail sweeps.
pub async fn files_contents(pool: &SqlitePool) -> Result<Vec<String>> {
    let contents = sqlx::query_scalar("SELECT content FROM clipboard_items WHERE kind = ?")
        .bind(ClipboardKind::Files)
        .fetch_all(pool)
        .await
        .context("failed to list files item contents")?;
    Ok(contents)
}

/// Replaces the text of a text item after the user edited it. `updated_at` and all metadata
/// (favorite, pinned, pinboards, note, source app) stay as they are; FTS follows via trigger.
/// A secret typed in marks the item sensitive; a sensitive item stays sensitive.
/// Fails when no text item has this id.
pub async fn update_item_text(
    pool: &SqlitePool,
    id: &str,
    text: &crate::clipboard::ingest::EditedText,
) -> Result<()> {
    let result = sqlx::query(
        "UPDATE clipboard_items SET content = ?, content_hash = ?, sub_kind = ?, search_text = ?, \
         summary = ?, size = ?, is_sensitive = (is_sensitive OR ?), \
         code_language = CASE WHEN is_sensitive OR ? THEN NULL ELSE ? END \
         WHERE id = ? AND kind = ?",
    )
    .bind(&text.content)
    .bind(content_hash(ClipboardKind::Text, &text.content))
    .bind(text.sub_kind)
    .bind(&text.search_text)
    .bind(&text.summary)
    .bind(text.size)
    .bind(text.contains_secret)
    .bind(text.contains_secret)
    .bind(text.code_language.as_deref())
    .bind(id)
    .bind(ClipboardKind::Text)
    .execute(pool)
    .await
    .context("failed to update clipboard item text")?;

    if result.rows_affected() == 0 {
        return Err(anyhow::anyhow!("text item {id} not found").into());
    }
    Ok(())
}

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
pub async fn mark_item_sensitive(pool: &SqlitePool, id: &str) -> Result<()> {
    let Some(item) = find_item_by_id(pool, id).await? else {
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
    .execute(pool)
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

/// `use_count + 1` and moves `updated_at` forward to `used_at` (on a dedup hit or a paste); an
/// earlier `used_at` (an image converted late, after a newer use) leaves it as it is.
pub async fn increment_item_use_count(
    pool: &SqlitePool,
    id: &str,
    used_at: DateTime<Utc>,
) -> Result<()> {
    sqlx::query(
        "UPDATE clipboard_items SET use_count = use_count + 1, \
         updated_at = MAX(updated_at, ?) WHERE id = ?",
    )
    .bind(used_at)
    .bind(id)
    .execute(pool)
    .await
    .context("failed to increment clipboard item use_count")?;
    Ok(())
}

/// Deletes one record. For an image record it returns the stored file name (`<hash>.png`) so the
/// caller deletes the image;
/// otherwise `None`. A missing record also gives `None`.
///
/// The image dedup fingerprint comes from the PNG bytes and the file name is that hash, so the DB
/// holds at most one row per image:
/// once the row is gone the file is an orphan and the caller can delete it, no reference count.
pub async fn delete_item(pool: &SqlitePool, id: &str) -> Result<Option<String>> {
    let row = sqlx::query_as::<_, (ClipboardKind, String)>(
        "DELETE FROM clipboard_items WHERE id = ? RETURNING kind, content",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .context("failed to delete clipboard item")?;
    Ok(row.and_then(|(kind, content)| image_file_name(kind, content)))
}

/// The image file to delete with a removed row: for kind image `content` is the file name,
/// otherwise `None`.
fn image_file_name(kind: ClipboardKind, content: String) -> Option<String> {
    (kind == ClipboardKind::Image).then_some(content)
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

    if let Some(cutoff) = older_than {
        let rows = sqlx::query_as::<_, (String, ClipboardKind, String)>(
            "DELETE FROM clipboard_items \
             WHERE is_pinned = 0 AND is_favorite = 0 AND updated_at < ? \
               AND NOT EXISTS (SELECT 1 FROM clipboard_item_groups AS item_groups \
                               WHERE item_groups.item_id = clipboard_items.id) \
             RETURNING id, kind, content",
        )
        .bind(cutoff)
        .fetch_all(pool)
        .await
        .context("failed to cleanup clipboard items by retention")?;
        absorb_deleted(&mut outcome, rows);
    }

    if let Some(max) = max_count.filter(|n| *n > 0) {
        // Among items that are not pinned, favorite or in a pinboard only, keep the max most
        // recently used (updated_at: a copy made again moves it, as in the list) and delete the
        // rest.
        // In SQLite `LIMIT -1 OFFSET n` means "skip the first n, take all the rest".
        let rows = sqlx::query_as::<_, (String, ClipboardKind, String)>(
            "DELETE FROM clipboard_items WHERE id IN ( \
                 SELECT id FROM clipboard_items \
                 WHERE is_pinned = 0 AND is_favorite = 0 \
                   AND NOT EXISTS (SELECT 1 FROM clipboard_item_groups AS item_groups \
                                   WHERE item_groups.item_id = clipboard_items.id) \
                 ORDER BY updated_at DESC, created_at DESC \
                 LIMIT -1 OFFSET ? \
             ) \
             RETURNING id, kind, content",
        )
        .bind(max as i64)
        .fetch_all(pool)
        .await
        .context("failed to cleanup clipboard items by max_count")?;
        absorb_deleted(&mut outcome, rows);
    }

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

    let rows = qb
        .build_query_as::<(String, ClipboardKind, String)>()
        .fetch_all(pool)
        .await
        .context("failed to clear clipboard items")?;

    let mut outcome = CleanupOutcome::default();
    absorb_deleted(&mut outcome, rows);
    Ok(outcome)
}

/// Query filters resolved before building SQL: the search box input (free-text keyword plus
/// Paste-style `app:` filters) and the date chip's period as UTC bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SearchFilter {
    keyword: KeywordFilter,
    apps: Vec<String>,
    created: Option<CreatedRange>,
}

impl SearchFilter {
    fn new<Tz: TimeZone>(q: &ClipboardItemQuery, now: &DateTime<Tz>) -> Self {
        let (rest, apps) = split_app_filters(q.keyword.as_deref().unwrap_or_default());

        Self {
            keyword: KeywordFilter::from_keyword(Some(rest.as_str())),
            apps,
            created: q.date_filter.map(|filter| date_bounds(filter, now)),
        }
    }
}

/// `created_at` range of a date chip: `start` inclusive, `end` exclusive (only for "yesterday").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CreatedRange {
    start: DateTime<Utc>,
    end: Option<DateTime<Utc>>,
}

/// Bounds of a date chip's period in local calendar days of `now`'s time zone: "today" starts at
/// the local midnight of `now`, "yesterday" is the local day before, the last 7 / 30 days are
/// today plus the 6 / 29 days before. Days are counted on local dates and only then turned into
/// instants, so a daylight-saving day (23 or 25 hours) keeps every boundary at local midnight.
fn date_bounds<Tz: TimeZone>(filter: ClipboardDateFilter, now: &DateTime<Tz>) -> CreatedRange {
    let today = now.date_naive();
    let days_back = match filter {
        ClipboardDateFilter::Today => 0,
        ClipboardDateFilter::Yesterday => 1,
        ClipboardDateFilter::Last7Days => 6,
        ClipboardDateFilter::Last30Days => 29,
    };
    let zone = now.timezone();
    let first_day = today
        .checked_sub_days(Days::new(days_back))
        .unwrap_or(today);

    CreatedRange {
        start: local_day_start(&zone, first_day),
        end: (filter == ClipboardDateFilter::Yesterday).then(|| local_day_start(&zone, today)),
    }
}

/// First instant of a local calendar day: its midnight, the earlier one when the clock goes back
/// over midnight, or the first minute after the gap when a daylight-saving switch skips midnight.
fn local_day_start<Tz: TimeZone>(zone: &Tz, day: NaiveDate) -> DateTime<Utc> {
    let midnight = day.and_time(NaiveTime::MIN);

    (0..=24 * 60)
        .find_map(|minute| {
            zone.from_local_datetime(&(midnight + TimeDelta::minutes(minute)))
                .earliest()
        })
        .map_or_else(|| midnight.and_utc(), |start| start.with_timezone(&Utc))
}

/// Splits `app:name` and `app:"name with spaces"` tokens out of the search text.
/// Returns the remaining text (other tokens joined by single spaces) and the app terms.
fn split_app_filters(input: &str) -> (String, Vec<String>) {
    let mut rest: Vec<String> = Vec::new();
    let mut apps = Vec::new();
    let mut chars = input.chars().peekable();

    while chars.peek().is_some() {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let mut token = String::new();
        let mut in_quotes = false;
        while let Some(&c) = chars.peek() {
            if c == '"' {
                in_quotes = !in_quotes;
            } else if c.is_whitespace() && !in_quotes {
                break;
            }
            token.push(c);
            chars.next();
        }
        if token.is_empty() {
            continue;
        }

        let app_value = token
            .get(..4)
            .filter(|prefix| prefix.eq_ignore_ascii_case("app:"))
            .map(|_| &token[4..]);
        match app_value {
            Some(app) => {
                let app = app.trim_matches('"').trim();
                if !app.is_empty() {
                    apps.push(app.to_owned());
                }
            }
            None => rest.push(token),
        }
    }

    if apps.is_empty() {
        // No `app:` token: keep the text exactly as typed (whitespace matters for LIKE matching).
        return (input.to_owned(), apps);
    }

    (rest.join(" "), apps)
}

/// Keyword filter: ≥3 characters use FTS5 (trigram), 1–2 use LIKE, empty / blank does not filter.
#[derive(Debug, Clone, PartialEq, Eq)]
enum KeywordFilter {
    None,
    /// The `clipboard_items_fts MATCH ?` expression, with the prefix wildcard.
    Fts(String),
    /// The keyword with `% _ \` escaped; turned into `%<kw>%` over several columns downstream.
    Like(String),
}

impl KeywordFilter {
    /// FTS or LIKE by character count (not bytes). A CJK character counts as 1,
    /// matching trigram's 3-character threshold.
    ///
    /// Note: the threshold applies to **each whitespace-separated word**, not the whole string.
    /// The trigram index never matches
    /// tokens under 3 characters, and in FTS5 several tokens are ANDed, so a single short word
    /// makes the whole expression return nothing (e.g. `a b` becomes `"a"* "b"*`, both < 3).
    /// So FTS is used only when every word has ≥3 characters, otherwise LIKE.
    fn from_keyword(keyword: Option<&str>) -> Self {
        let Some(trimmed) = keyword.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::None;
        };

        let fts_viable = trimmed
            .split_whitespace()
            .all(|token| token.chars().count() >= 3);

        if fts_viable {
            if let Some(expr) = build_fts_expr(trimmed) {
                return Self::Fts(expr);
            }
        }

        Self::Like(escape_like(trimmed))
    }
}

/// Splits the user's keyword into an FTS5 prefix expression (`foo bar` -> `"foo"* "bar"*`).
/// Each word is double-quoted and escaped, so FTS5 syntax in the keyword is never an operator.
/// A blank keyword gives `None`.
fn build_fts_expr(keyword: &str) -> Option<String> {
    let expr = keyword
        .split_whitespace()
        .map(|token| format!("\"{}\"*", token.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ");

    (!expr.is_empty()).then_some(expr)
}

/// Escapes LIKE's special characters (`\ % _`), used with `ESCAPE '\\'` in the SQL.
fn escape_like(keyword: &str) -> String {
    let mut out = String::with_capacity(keyword.len());
    for ch in keyword.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Builds the query: filters (with the optional keyword match), order and paging.
/// Every bind takes an owned / Copy value, so `QueryBuilder` borrowing `q` causes no lifetime
/// trouble.
async fn fetch_items<'e>(
    executor: impl SqliteExecutor<'e>,
    q: &ClipboardItemQuery,
    search: SearchFilter,
) -> Result<Vec<ClipboardItem>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(LIST_SELECT_ITEM);
    qb.push(" WHERE 1 = 1");
    push_filter_clauses(&mut qb, q, &search);

    push_order_and_page(&mut qb, q);

    let items = qb
        .build_query_as::<ClipboardItem>()
        .fetch_all(executor)
        .await
        .context("failed to query clipboard items")?;
    Ok(items)
}

/// The ids of the page [`query_items_page`] would return for `q`, in list order, without loading
/// the rows: ⌘ / Ctrl+A selects the cards of the whole view, not only the ones the list loaded.
pub async fn query_item_ids(pool: &SqlitePool, q: &ClipboardItemQuery) -> Result<Vec<String>> {
    let search = SearchFilter::new(q, &Local::now());
    let mut qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT clipboard_items.id FROM clipboard_items");
    qb.push(" WHERE 1 = 1");
    push_filter_clauses(&mut qb, q, &search);
    push_order_and_page(&mut qb, q);

    let ids = qb
        .build_query_scalar::<String>()
        .fetch_all(pool)
        .await
        .context("failed to query clipboard item ids")?;
    Ok(ids)
}

/// Shares the chosen list order and page window between row and ID queries.
fn push_order_and_page(qb: &mut QueryBuilder<Sqlite>, q: &ClipboardItemQuery) {
    qb.push(" ORDER BY ");
    let sort = if q.copy_order {
        ClipboardItemSort::CreatedAt
    } else {
        qb.push("clipboard_items.is_pinned DESC, ");
        q.sort
    };
    match sort {
        ClipboardItemSort::CreatedAt => {
            qb.push("clipboard_items.created_at DESC");
        }
        ClipboardItemSort::UpdatedAt => {
            qb.push("clipboard_items.updated_at DESC, clipboard_items.created_at DESC");
        }
        ClipboardItemSort::UseCount => {
            qb.push("clipboard_items.use_count DESC, clipboard_items.created_at DESC");
        }
    }
    // Equal times (a backup import) must still give the rows and the ids the same order.
    qb.push(", clipboard_items.id DESC");

    qb.push(" LIMIT ").push_bind(q.limit);
    qb.push(" OFFSET ").push_bind(q.offset);
}

/// Counts the rows matching the same filters (no order / paging); shares [`push_filter_clauses`]
/// with [`fetch_items`].
async fn fetch_items_count<'e>(
    executor: impl SqliteExecutor<'e>,
    q: &ClipboardItemQuery,
    search: SearchFilter,
) -> Result<i64> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT COUNT(*) FROM clipboard_items");
    qb.push(" WHERE 1 = 1");
    push_filter_clauses(&mut qb, q, &search);

    let row: (i64,) = qb
        .build_query_as()
        .fetch_one(executor)
        .await
        .context("failed to count filtered clipboard items")?;
    Ok(row.0)
}

/// Appends the query's filters to `qb` (no ORDER BY / LIMIT / OFFSET), shared by the list and
/// the count.
fn push_filter_clauses(
    qb: &mut QueryBuilder<Sqlite>,
    q: &ClipboardItemQuery,
    search: &SearchFilter,
) {
    if !search.apps.is_empty() {
        // `app:` filters: OR between apps, AND with everything else. Matches the app name or id,
        // case-insensitively (SQLite LIKE is ASCII case-insensitive).
        qb.push(" AND clipboard_items.source_app_id IN (SELECT id FROM clipboard_apps WHERE ");
        for (index, app) in search.apps.iter().enumerate() {
            if index > 0 {
                qb.push(" OR ");
            }
            let pattern = format!("%{}%", escape_like(app));
            qb.push("name LIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '\\' OR id LIKE ")
                .push_bind(pattern)
                .push(" ESCAPE '\\'");
        }
        qb.push(")");
    }
    match &search.keyword {
        KeywordFilter::None => {}
        KeywordFilter::Fts(expr) => {
            // With the default order the unary `+` stops SQLite from looking up every match by
            // rowid and sorting them all: it walks `idx_clipboard_items_pinned_updated` in list
            // order and stops at the page size. Measured at 50k items: a common word goes from
            // 61 + 24 ms (page + count) to 12 + 14 ms; a rare word from ~0.1 to ~2 ms, since the
            // walk then reaches the end of the index. Other orders have no index, so the rowid
            // lookup stays the cheaper plan there.
            qb.push(if q.sort == ClipboardItemSort::UpdatedAt {
                " AND +clipboard_items.rowid IN (SELECT rowid FROM clipboard_items_fts WHERE clipboard_items_fts MATCH "
            } else {
                " AND clipboard_items.rowid IN (SELECT rowid FROM clipboard_items_fts WHERE clipboard_items_fts MATCH "
            })
            .push_bind(expr.clone())
            .push(")");
        }
        KeywordFilter::Like(kw) => {
            // The FTS index covers search_text / note; the LIKE fallback matches the same columns,
            // so 1–2 character words match the same fields as long ones.
            let pattern = format!("%{kw}%");
            qb.push(" AND (clipboard_items.search_text LIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '\\' OR clipboard_items.note LIKE ")
                .push_bind(pattern)
                .push(" ESCAPE '\\')");
        }
    }
    // group (UI tab) overrides an explicit kind / favorite; when None the explicit fields apply
    // (used by unit tests).
    let (effective_kind, effective_favorite) = match q.group {
        Some(ClipboardGroupFilter::All) => (None, None),
        Some(ClipboardGroupFilter::Text) => (Some(ClipboardKind::Text), None),
        Some(ClipboardGroupFilter::Image) => (Some(ClipboardKind::Image), None),
        Some(ClipboardGroupFilter::Files) => (Some(ClipboardKind::Files), None),
        Some(ClipboardGroupFilter::Favorite) => (None, Some(true)),
        None => (q.kind, q.favorite),
    };
    match q.type_filter {
        Some(type_filter) => push_type_filter(qb, type_filter),
        None => {
            if let Some(kind) = effective_kind {
                qb.push(" AND clipboard_items.kind = ").push_bind(kind);
            }
        }
    }
    if let Some(group_id) = &q.group_id {
        qb.push(
            " AND EXISTS (SELECT 1 FROM clipboard_item_groups AS item_groups \
             WHERE item_groups.item_id = clipboard_items.id AND item_groups.group_id = ",
        )
        .push_bind(group_id.clone())
        .push(")");
    }
    if let Some(favorite) = effective_favorite {
        qb.push(" AND clipboard_items.is_favorite = ")
            .push_bind(favorite);
    }
    if let Some(pinned) = q.pinned {
        qb.push(" AND clipboard_items.is_pinned = ")
            .push_bind(pinned);
    }
    if let Some(created) = search.created {
        // Bound as `DateTime<Utc>`, so the value has the RFC 3339 `+00:00` shape every writer
        // stores and the TEXT comparison orders by time.
        qb.push(" AND clipboard_items.created_at >= ")
            .push_bind(created.start);
        if let Some(end) = created.end {
            qb.push(" AND clipboard_items.created_at < ").push_bind(end);
        }
    }
}

/// Appends the SQL for a content-type chip. Links and colors are text items with that `sub_kind`;
/// the text type excludes them.
fn push_type_filter(qb: &mut QueryBuilder<Sqlite>, type_filter: ClipboardTypeFilter) {
    let (kind, sub_kind) = type_filter.parts();
    qb.push(" AND clipboard_items.kind = ").push_bind(kind);
    if let Some(sub_kind) = sub_kind {
        qb.push(" AND clipboard_items.sub_kind = ")
            .push_bind(sub_kind);
    } else if type_filter == ClipboardTypeFilter::Text {
        qb.push(" AND (clipboard_items.sub_kind IS NULL OR clipboard_items.sub_kind NOT IN (")
            .push_bind(ClipboardTypeFilter::Link.parts().1)
            .push(", ")
            .push_bind(ClipboardTypeFilter::Color.parts().1)
            .push("))");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::groups::insert_group;
    use crate::db::models::ClipboardSubKind;
    use crate::db::models::{ClipboardGroup, ClipboardKind, Platform};
    use crate::db::test_support::memory_pool;
    use chrono::{DateTime, FixedOffset, MappedLocalTime, NaiveDateTime};

    fn sample_item(id: &str) -> ClipboardItem {
        let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let content = format!("content-{id}");
        ClipboardItem {
            id: id.to_owned(),
            kind: ClipboardKind::Text,
            sub_kind: None,
            group_id: None,
            source_app_id: None,
            content_hash: content_hash(ClipboardKind::Text, &content),
            content,
            search_text: None,
            summary: None,
            file_types: None,
            size: None,
            width: None,
            height: None,
            use_count: 1,
            is_favorite: false,
            is_pinned: false,
            is_sensitive: false,
            platform: Platform::Macos,
            note: None,
            created_at: ts,
            updated_at: ts,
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
            code_language: None,
            code_language_name: None,
            code_lines: None,
        }
    }

    fn ids(items: &[ClipboardItem]) -> Vec<&str> {
        items.iter().map(|item| item.id.as_str()).collect()
    }

    #[tokio::test]
    async fn require_item_returns_the_item_or_a_readable_error() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("present")).await.unwrap();

        assert_eq!(require_item(&pool, "present").await.unwrap().id, "present");
        let err = require_item(&pool, "gone-123").await.unwrap_err();
        assert_eq!(
            err.to_string(),
            crate::i18n::text(crate::i18n::commands::Key::ItemNotFound)
        );
        assert!(!err.to_string().contains("gone-123"));
    }

    #[tokio::test]
    async fn locate_history_item_uses_copy_order_beyond_select_all_limit() {
        let pool = memory_pool().await;
        // All cards share a timestamp. An old pinned and reused card keeps its ID position.
        for number in 0..540 {
            let mut item = sample_item(&format!("item-{number:03}"));
            if number == 1 {
                item.is_pinned = true;
                item.updated_at += TimeDelta::days(1);
                item.use_count = 5;
            }
            insert_item(&pool, &item).await.unwrap();
        }

        assert!(locate_history_item(&pool, "missing")
            .await
            .unwrap()
            .is_none());
        for (id, index) in [("item-539", 0), ("item-001", 538), ("item-000", 539)] {
            let location = locate_history_item(&pool, id).await.unwrap().unwrap();
            assert_eq!(location.index, index);
            assert_eq!(location.total, 540);
            assert!(location.items.len() <= 60);
            let target = &location.items[(index - location.offset) as usize];
            assert_eq!(target.id, id);
            assert!(target.content.is_empty());

            let query = ClipboardItemQuery {
                copy_order: true,
                offset: location.offset,
                limit: 60,
                ..Default::default()
            };
            assert_eq!(
                query_item_ids(&pool, &query).await.unwrap(),
                ids(&location.items)
            );
        }

        let ordinary = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(ordinary[0].id, "item-001");
        assert!(ordinary[0].is_pinned);
        assert_eq!(ordinary[0].use_count, 5);
    }

    #[tokio::test]
    async fn item_ids_follow_the_list_filter_order_and_limit() {
        let pool = memory_pool().await;
        for (id, minute, pinned) in [("old", 1, false), ("new", 3, false), ("pin", 0, true)] {
            let mut item = sample_item(id);
            item.created_at = DateTime::from_timestamp(1_700_000_000 + minute * 60, 0).unwrap();
            item.updated_at = item.created_at;
            item.is_pinned = pinned;
            item.is_favorite = id == "old";
            insert_item(&pool, &item).await.unwrap();
        }
        let query = |limit, favorite| ClipboardItemQuery {
            favorite,
            limit,
            ..ClipboardItemQuery::default()
        };

        let page = query_items_page(&pool, &query(10, None)).await.unwrap().0;
        let all = query_item_ids(&pool, &query(10, None)).await.unwrap();
        assert_eq!(all, ids(&page));
        assert_eq!(all, ["pin", "new", "old"]);
        assert_eq!(
            query_item_ids(&pool, &query(2, None)).await.unwrap(),
            ["pin", "new"]
        );
        assert_eq!(
            query_item_ids(&pool, &query(10, Some(true))).await.unwrap(),
            ["old"]
        );
    }

    #[tokio::test]
    async fn insert_and_find_by_id_roundtrip() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("a")).await.unwrap();

        let found = find_item_by_id(&pool, "a")
            .await
            .unwrap()
            .expect("item should exist");
        assert_eq!(found.id, "a");
        assert_eq!(found.content, "content-a");
        assert_eq!(found.kind, ClipboardKind::Text);
        assert_eq!(found.use_count, 1);

        assert!(find_item_by_id(&pool, "missing").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn list_lookup_by_ids_skips_unknown_ids_and_hides_text_content() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("a")).await.unwrap();
        insert_item(&pool, &sample_item("b")).await.unwrap();

        let wanted = ["b".to_owned(), "missing".to_owned(), "a".to_owned()];
        let mut found = find_items_for_list_by_ids(&pool, &wanted).await.unwrap();
        found.sort_by(|x, y| x.id.cmp(&y.id));

        assert_eq!(ids(&found), ["a", "b"]);
        assert!(found.iter().all(|item| item.content.is_empty()));
        assert!(find_items_for_list_by_ids(&pool, &[])
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn upsert_inserts_when_content_is_new() {
        let pool = memory_pool().await;
        let result = upsert_item(&pool, &sample_item("a"), Utc::now())
            .await
            .unwrap();
        assert_eq!(
            result,
            UpsertResult {
                id: "a".to_owned(),
                deduplicated: false,
            }
        );
        assert_eq!(
            find_item_by_id(&pool, "a")
                .await
                .unwrap()
                .unwrap()
                .use_count,
            1
        );
    }

    #[tokio::test]
    async fn upsert_dedup_fills_a_missing_code_language() {
        let pool = memory_pool().await;
        let first = sample_item("first");
        upsert_item(&pool, &first, Utc::now()).await.unwrap();

        let mut again = sample_item("second");
        again.content = first.content.clone();
        again.content_hash = first.content_hash.clone();
        again.code_language = Some("rust".to_owned());
        upsert_item(&pool, &again, Utc::now()).await.unwrap();

        let stored = find_item_by_id(&pool, "first").await.unwrap().unwrap();
        assert_eq!(stored.code_language.as_deref(), Some("rust"));
        let listed = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(listed[0].code_language.as_deref(), Some("rust"));
    }

    #[tokio::test]
    async fn upsert_dedups_same_content_bumping_use_count() {
        let pool = memory_pool().await;
        let first = sample_item("first");
        upsert_item(&pool, &first, Utc::now()).await.unwrap();

        // Different id, same content → same content_hash → dedup hit, no new row.
        let mut dup = sample_item("second");
        dup.content = first.content.clone();
        dup.content_hash = first.content_hash.clone();
        let result = upsert_item(&pool, &dup, Utc::now()).await.unwrap();

        assert_eq!(
            result,
            UpsertResult {
                id: "first".to_owned(),
                deduplicated: true,
            }
        );
        // Still one row, and the hit row's use_count is now 2.
        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(ids(&all), ["first"]);
        assert_eq!(all[0].use_count, 2);
        assert!(find_item_by_id(&pool, "second").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn upsert_dedup_moves_updated_at_to_the_copy_time_never_back() {
        let pool = memory_pool().await;
        let first = sample_item("first");
        upsert_item(&pool, &first, Utc::now()).await.unwrap();
        let updated_at = |pool: SqlitePool| async move {
            let item = find_item_by_id(&pool, "first").await.unwrap().unwrap();
            item.updated_at.timestamp_millis()
        };

        // An image converted late: its copy time is earlier than now, later than the last use.
        let copied_at = Utc::now() - chrono::Duration::seconds(5);
        upsert_item(&pool, &first, copied_at).await.unwrap();
        assert_eq!(updated_at(pool.clone()).await, copied_at.timestamp_millis());

        // A copy time older than the last use does not move the item back.
        let older = copied_at - chrono::Duration::seconds(60);
        upsert_item(&pool, &first, older).await.unwrap();
        assert_eq!(updated_at(pool.clone()).await, copied_at.timestamp_millis());
    }

    #[tokio::test]
    async fn upsert_keeps_distinct_content_separate() {
        let pool = memory_pool().await;
        upsert_item(&pool, &sample_item("a"), Utc::now())
            .await
            .unwrap();
        upsert_item(&pool, &sample_item("b"), Utc::now())
            .await
            .unwrap();

        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(all.len(), 2);
    }

    #[test]
    fn query_default_sorts_by_updated_at() {
        assert_eq!(
            ClipboardItemQuery::default().sort,
            ClipboardItemSort::UpdatedAt
        );
    }

    #[test]
    fn content_hash_is_stable_and_kind_scoped() {
        // Same kind, same content → same hash (stable, dedupable).
        assert_eq!(
            content_hash(ClipboardKind::Text, "hello"),
            content_hash(ClipboardKind::Text, "hello")
        );
        // Different content → different hash.
        assert_ne!(
            content_hash(ClipboardKind::Text, "hello"),
            content_hash(ClipboardKind::Text, "world")
        );
        // Same content, different kind → different hash (the kind prefix keeps them apart).
        assert_ne!(
            content_hash(ClipboardKind::Text, "same"),
            content_hash(ClipboardKind::Files, "same")
        );
    }

    #[tokio::test]
    async fn query_filters_by_kind() {
        let pool = memory_pool().await;
        let mut text = sample_item("text");
        text.kind = ClipboardKind::Text;
        let mut image = sample_item("image");
        image.kind = ClipboardKind::Image;
        insert_item(&pool, &text).await.unwrap();
        insert_item(&pool, &image).await.unwrap();

        let q = ClipboardItemQuery {
            kind: Some(ClipboardKind::Image),
            ..Default::default()
        };
        assert_eq!(ids(&query_items(&pool, &q).await.unwrap()), ["image"]);
    }

    #[tokio::test]
    async fn type_filter_puts_each_item_in_exactly_one_type() {
        let pool = memory_pool().await;
        let plain = sample_item("plain");
        let mut html = sample_item("html");
        html.sub_kind = Some(ClipboardSubKind::Html);
        let mut email = sample_item("email");
        email.sub_kind = Some(ClipboardSubKind::Email);
        let mut link = sample_item("link");
        link.sub_kind = Some(ClipboardSubKind::Url);
        let mut color = sample_item("color");
        color.sub_kind = Some(ClipboardSubKind::Color);
        let mut image = sample_item("image");
        image.kind = ClipboardKind::Image;
        let mut files = sample_item("files");
        files.kind = ClipboardKind::Files;
        for item in [&plain, &html, &email, &link, &color, &image, &files] {
            insert_item(&pool, item).await.unwrap();
        }

        let by_type = |type_filter| ClipboardItemQuery {
            type_filter: Some(type_filter),
            // The type chip wins over the group tab's kind.
            group: Some(ClipboardGroupFilter::Image),
            ..Default::default()
        };
        let sorted = |mut found: Vec<&str>| {
            found.sort_unstable();
            found.into_iter().map(str::to_owned).collect::<Vec<_>>()
        };

        let text = query_items(&pool, &by_type(ClipboardTypeFilter::Text))
            .await
            .unwrap();
        assert_eq!(sorted(ids(&text)), ["email", "html", "plain"]);
        let links = query_items(&pool, &by_type(ClipboardTypeFilter::Link))
            .await
            .unwrap();
        assert_eq!(ids(&links), ["link"]);
        let colors = query_items(&pool, &by_type(ClipboardTypeFilter::Color))
            .await
            .unwrap();
        assert_eq!(ids(&colors), ["color"]);
        let images = query_items(&pool, &by_type(ClipboardTypeFilter::Image))
            .await
            .unwrap();
        assert_eq!(ids(&images), ["image"]);
        let file_items = query_items(&pool, &by_type(ClipboardTypeFilter::Files))
            .await
            .unwrap();
        assert_eq!(ids(&file_items), ["files"]);
    }

    #[test]
    fn type_filter_deserializes_from_the_frontend_names() {
        let q: ClipboardItemQuery =
            serde_json::from_str(r#"{"typeFilter":"link","limit":20,"offset":0}"#).unwrap();
        assert_eq!(q.type_filter, Some(ClipboardTypeFilter::Link));
    }

    /// The list trims text content to keep pages light, but a link card needs its URL (link previews
    /// are looked up by it).
    #[tokio::test]
    async fn list_query_keeps_the_url_of_link_items_only() {
        let pool = memory_pool().await;
        let mut link = sample_item("link");
        link.content = "https://example.com/page".to_owned();
        link.sub_kind = Some(ClipboardSubKind::Url);
        let plain = sample_item("plain");
        let mut secret_link = sample_item("secret");
        secret_link.content = "https://example.com/?token=abc".to_owned();
        secret_link.sub_kind = Some(ClipboardSubKind::Url);
        secret_link.is_sensitive = true;
        for item in [&link, &plain, &secret_link] {
            insert_item(&pool, item).await.unwrap();
        }

        let page = query_items_page(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()
            .0;
        let content = |id: &str| {
            page.iter()
                .find(|item| item.id == id)
                .map(|item| item.content.clone())
                .unwrap()
        };

        assert_eq!(content("link"), "https://example.com/page");
        assert_eq!(content("plain"), "");
        assert_eq!(content("secret"), "");
    }

    #[tokio::test]
    async fn edited_text_replaces_content_and_keeps_metadata() {
        let pool = memory_pool().await;
        let mut link = sample_item("link");
        link.content = "https://example.com/old".to_owned();
        link.content_hash = content_hash(ClipboardKind::Text, &link.content);
        link.search_text = Some(link.content.clone());
        link.sub_kind = Some(ClipboardSubKind::Url);
        link.is_favorite = true;
        link.is_pinned = true;
        link.note = Some("titolo".to_owned());
        insert_item(&pool, &link).await.unwrap();

        let fields = crate::clipboard::ingest::edited_text_fields("plain words now");
        update_item_text(&pool, "link", &fields).await.unwrap();

        let saved = find_item_by_id(&pool, "link").await.unwrap().unwrap();
        assert_eq!(saved.content, "plain words now");
        assert_eq!(saved.sub_kind, None);
        assert_eq!(
            saved.content_hash,
            content_hash(ClipboardKind::Text, "plain words now")
        );
        assert_eq!(saved.summary.as_deref(), Some("plain words now"));
        assert!(saved.is_favorite && saved.is_pinned);
        assert_eq!(saved.note.as_deref(), Some("titolo"));
        assert_eq!(saved.updated_at, link.updated_at);

        let search = |keyword: &str| ClipboardItemQuery {
            keyword: Some(keyword.to_owned()),
            ..Default::default()
        };
        assert_eq!(
            ids(&query_items(&pool, &search("words")).await.unwrap()),
            ["link"]
        );
        assert!(query_items(&pool, &search("example"))
            .await
            .unwrap()
            .is_empty());

        let as_link = crate::clipboard::ingest::edited_text_fields("https://plico.app");
        update_item_text(&pool, "link", &as_link).await.unwrap();
        let saved = find_item_by_id(&pool, "link").await.unwrap().unwrap();
        assert_eq!(saved.sub_kind, Some(ClipboardSubKind::Url));
    }

    #[tokio::test]
    async fn a_secret_typed_in_marks_the_item_sensitive_for_good() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("note")).await.unwrap();

        let token = format!("deploy with ghp_{}", "A1b2".repeat(9));
        let fields = crate::clipboard::ingest::edited_text_fields(&token);
        assert!(fields.contains_secret);
        update_item_text(&pool, "note", &fields).await.unwrap();
        assert!(
            find_item_by_id(&pool, "note")
                .await
                .unwrap()
                .unwrap()
                .is_sensitive
        );

        let plain = crate::clipboard::ingest::edited_text_fields("nothing secret here");
        update_item_text(&pool, "note", &plain).await.unwrap();
        assert!(
            find_item_by_id(&pool, "note")
                .await
                .unwrap()
                .unwrap()
                .is_sensitive,
            "a sensitive item is never downgraded by an edit"
        );
    }

    #[tokio::test]
    async fn edited_text_refuses_missing_and_non_text_items() {
        let pool = memory_pool().await;
        let mut image = sample_item("image");
        image.kind = ClipboardKind::Image;
        insert_item(&pool, &image).await.unwrap();
        let fields = crate::clipboard::ingest::edited_text_fields("text");

        assert!(update_item_text(&pool, "image", &fields).await.is_err());
        assert!(update_item_text(&pool, "missing", &fields).await.is_err());
    }

    #[tokio::test]
    async fn query_filters_by_favorite_and_pinned() {
        let pool = memory_pool().await;
        let plain = sample_item("plain");
        let mut fav = sample_item("fav");
        fav.is_favorite = true;
        let mut pin = sample_item("pin");
        pin.is_pinned = true;
        for item in [&plain, &fav, &pin] {
            insert_item(&pool, item).await.unwrap();
        }

        let favs = query_items(
            &pool,
            &ClipboardItemQuery {
                favorite: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(ids(&favs), ["fav"]);

        let pins = query_items(
            &pool,
            &ClipboardItemQuery {
                pinned: Some(true),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(ids(&pins), ["pin"]);
    }

    #[test]
    fn split_app_filters_extracts_app_tokens() {
        assert_eq!(
            split_app_filters("hello app:chrome world"),
            ("hello world".to_owned(), vec!["chrome".to_owned()])
        );
        assert_eq!(
            split_app_filters("app:\"Visual Studio Code\" fn"),
            ("fn".to_owned(), vec!["Visual Studio Code".to_owned()])
        );
        assert_eq!(
            split_app_filters("app: app:edge"),
            (String::new(), vec!["edge".to_owned()])
        );
        assert_eq!(
            split_app_filters("  plain  text "),
            ("  plain  text ".to_owned(), vec![])
        );
        assert_eq!(
            split_app_filters("App:Chrome x"),
            ("x".to_owned(), vec!["Chrome".to_owned()])
        );
    }

    #[tokio::test]
    async fn query_filters_by_app() {
        let pool = memory_pool().await;
        let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        for (id, name) in [
            ("chrome.exe", "Google Chrome"),
            ("code.exe", "Visual Studio Code"),
        ] {
            crate::db::apps::upsert_app(
                &pool,
                &crate::db::models::ClipboardApp {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    icon_file: None,
                    platform: Platform::Windows,
                    created_at: ts,
                    updated_at: ts,
                },
            )
            .await
            .unwrap();
        }
        let mut from_chrome = sample_item("from-chrome");
        from_chrome.source_app_id = Some("chrome.exe".to_owned());
        insert_item(&pool, &from_chrome).await.unwrap();
        let mut from_code = sample_item("from-code");
        from_code.source_app_id = Some("code.exe".to_owned());
        insert_item(&pool, &from_code).await.unwrap();
        insert_item(&pool, &sample_item("no-app")).await.unwrap();

        let query = |keyword: &str| ClipboardItemQuery {
            keyword: Some(keyword.to_owned()),
            ..Default::default()
        };
        assert_eq!(
            ids(&query_items(&pool, &query("app:chrome")).await.unwrap()),
            ["from-chrome"]
        );
        assert_eq!(
            ids(&query_items(&pool, &query("app:\"studio code\""))
                .await
                .unwrap()),
            ["from-code"]
        );
        let both_items = query_items(&pool, &query("app:CHROME app:code"))
            .await
            .unwrap();
        let mut both = ids(&both_items);
        both.sort_unstable();
        assert_eq!(both, ["from-chrome", "from-code"]);
        assert!(query_items(&pool, &query("app:slack"))
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn query_filters_by_group() {
        let pool = memory_pool().await;
        let group = ClipboardGroup {
            id: "g1".to_owned(),
            name: "G1".to_owned(),
            icon: "i-lets-icons:folder".to_owned(),
            color: None,
            is_hidden: false,
            sort_order: 0,
            created_at: DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
            updated_at: DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
        };
        insert_group(&pool, &group).await.unwrap();

        let mut grouped = sample_item("grouped");
        grouped.group_id = Some("g1".to_owned());
        insert_item(&pool, &grouped).await.unwrap();
        crate::db::groups::add_item_groups(&pool, "grouped", &["g1".to_owned()])
            .await
            .unwrap();
        insert_item(&pool, &sample_item("ungrouped")).await.unwrap();

        let q = ClipboardItemQuery {
            group_id: Some("g1".to_owned()),
            ..Default::default()
        };
        assert_eq!(ids(&query_items(&pool, &q).await.unwrap()), ["grouped"]);
    }

    #[tokio::test]
    async fn query_orders_pinned_first_then_by_sort() {
        let pool = memory_pool().await;
        let mut a = sample_item("a");
        a.created_at = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        a.updated_at = DateTime::from_timestamp(1_700_000_010, 0).unwrap();
        a.use_count = 9;
        let mut b = sample_item("b");
        b.created_at = DateTime::from_timestamp(1_700_000_010, 0).unwrap();
        b.updated_at = DateTime::from_timestamp(1_700_000_020, 0).unwrap();
        b.is_pinned = true;
        b.use_count = 1;
        let mut c = sample_item("c");
        c.created_at = DateTime::from_timestamp(1_700_000_020, 0).unwrap();
        c.updated_at = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        c.use_count = 5;
        for item in [&a, &b, &c] {
            insert_item(&pool, item).await.unwrap();
        }

        // Pinned b always first; the rest newest first, c(20) > a(0).
        let by_time = query_items(
            &pool,
            &ClipboardItemQuery {
                sort: ClipboardItemSort::CreatedAt,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(ids(&by_time), ["b", "c", "a"]);

        // Pinned b always first; the rest by update time, a(10) > c(0).
        let by_updated = query_items(
            &pool,
            &ClipboardItemQuery {
                sort: ClipboardItemSort::UpdatedAt,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(ids(&by_updated), ["b", "a", "c"]);

        // Pinned b always first; the rest by use count, a(9) > c(5).
        let by_use = query_items(
            &pool,
            &ClipboardItemQuery {
                sort: ClipboardItemSort::UseCount,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(ids(&by_use), ["b", "a", "c"]);
    }

    #[tokio::test]
    async fn query_paginates_with_limit_and_offset() {
        let pool = memory_pool().await;
        for n in 0..5i64 {
            let mut item = sample_item(&format!("id{n}"));
            item.created_at = DateTime::from_timestamp(1_700_000_000 + n, 0).unwrap();
            insert_item(&pool, &item).await.unwrap();
        }

        let page = |limit, offset| ClipboardItemQuery {
            limit,
            offset,
            ..Default::default()
        };
        // created_at descending: id4, id3, id2, id1, id0
        assert_eq!(
            ids(&query_items(&pool, &page(2, 0)).await.unwrap()),
            ["id4", "id3"]
        );
        assert_eq!(
            ids(&query_items(&pool, &page(2, 2)).await.unwrap()),
            ["id2", "id1"]
        );
        assert_eq!(
            ids(&query_items(&pool, &page(2, 4)).await.unwrap()),
            ["id0"]
        );
    }

    #[tokio::test]
    async fn search_fts_matches_prefix_across_columns() {
        let pool = memory_pool().await;
        let mut a = sample_item("a");
        a.content = "hello rustacean".to_owned();
        a.search_text = Some("hello rustacean".to_owned());
        let mut b = sample_item("b");
        b.content = "goodbye world".to_owned();
        b.search_text = Some("searchable token".to_owned());
        let mut c = sample_item("c");
        c.content = "plain".to_owned();
        c.note = Some("annotated".to_owned());
        for item in [&a, &b, &c] {
            insert_item(&pool, item).await.unwrap();
        }

        let search = |kw: &str| ClipboardItemQuery {
            keyword: Some(kw.to_owned()),
            ..Default::default()
        };
        assert_eq!(
            ids(&query_items(&pool, &search("rust")).await.unwrap()),
            ["a"]
        );
        assert_eq!(
            ids(&query_items(&pool, &search("token")).await.unwrap()),
            ["b"]
        );
        assert_eq!(
            ids(&query_items(&pool, &search("annot")).await.unwrap()),
            ["c"]
        );
        assert!(query_items(&pool, &search("zzz")).await.unwrap().is_empty());
    }

    fn image_row(id: &str, created_secs: i64) -> ClipboardItem {
        let ts = DateTime::from_timestamp(created_secs, 0).unwrap();
        let mut item = sample_item(id);
        item.kind = ClipboardKind::Image;
        item.content = format!("{id}.png");
        item.content_hash = content_hash(ClipboardKind::Image, &item.content);
        item.width = Some(800);
        item.height = Some(600);
        item.created_at = ts;
        item.updated_at = ts;
        item
    }

    #[tokio::test]
    async fn migration_adds_ocr_columns_waiting_for_recognition() {
        let pool = memory_pool().await;
        insert_item(&pool, &image_row("img", 1_700_000_000))
            .await
            .unwrap();

        let (text, status): (Option<String>, Option<String>) =
            sqlx::query_as("SELECT ocr_text, ocr_status FROM clipboard_items WHERE id = 'img'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!((text, status), (None, None));

        let bad = sqlx::query("UPDATE clipboard_items SET ocr_status = 'bogus' WHERE id = 'img'")
            .execute(&pool)
            .await;
        assert!(bad.is_err(), "ocr_status is limited to the known values");
    }

    #[tokio::test]
    async fn ocr_queue_gives_newest_waiting_images_and_files_first() {
        let pool = memory_pool().await;
        insert_item(&pool, &image_row("old", 1_700_000_000))
            .await
            .unwrap();
        insert_item(&pool, &image_row("new", 1_700_000_100))
            .await
            .unwrap();
        let mut text = sample_item("text");
        text.created_at = DateTime::from_timestamp(1_700_000_200, 0).unwrap();
        insert_item(&pool, &text).await.unwrap();

        let next = next_ocr_candidate(&pool).await.unwrap().unwrap();
        assert_eq!(next.id, "new");
        assert_eq!((next.width, next.height), (Some(800), Some(600)));

        assert!(claim_ocr(&pool, "new").await.unwrap());
        assert!(
            !claim_ocr(&pool, "new").await.unwrap(),
            "a row is claimed once"
        );
        mark_ocr_skipped(&pool, "new").await.unwrap();
        assert_eq!(next_ocr_candidate(&pool).await.unwrap().unwrap().id, "old");

        assert!(claim_ocr(&pool, "old").await.unwrap());
        assert!(next_ocr_candidate(&pool).await.unwrap().is_none());
        release_ocr_claim(&pool, "old").await.unwrap();
        assert_eq!(next_ocr_candidate(&pool).await.unwrap().unwrap().id, "old");
        assert!(claim_ocr(&pool, "old").await.unwrap());
        store_ocr_text(&pool, "old", None, None).await.unwrap();
        assert!(next_ocr_candidate(&pool).await.unwrap().is_none());

        let status: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT id, ocr_status FROM clipboard_items ORDER BY id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(
            status,
            [
                ("new".to_owned(), Some("skipped".to_owned())),
                ("old".to_owned(), Some("done".to_owned())),
                ("text".to_owned(), None),
            ]
        );
    }

    #[tokio::test]
    async fn recognized_text_is_searchable_and_keeps_updated_at() {
        let pool = memory_pool().await;
        let image = image_row("shot", 1_700_000_000);
        insert_item(&pool, &image).await.unwrap();

        let text = "Fattura numero 42\nTotale dovuto";
        assert!(claim_ocr(&pool, "shot").await.unwrap());
        store_ocr_text(&pool, "shot", Some(text), Some(text))
            .await
            .unwrap();

        let search = |kw: &str| ClipboardItemQuery {
            keyword: Some(kw.to_owned()),
            ..Default::default()
        };
        // FTS (trigram, 3+ characters) and the LIKE fallback (1-2 characters).
        assert_eq!(
            ids(&query_items(&pool, &search("fattura")).await.unwrap()),
            ["shot"]
        );
        assert_eq!(
            ids(&query_items(&pool, &search("42")).await.unwrap()),
            ["shot"]
        );
        let images = ClipboardItemQuery {
            keyword: Some("dovuto".to_owned()),
            type_filter: Some(ClipboardTypeFilter::Image),
            ..Default::default()
        };
        assert_eq!(ids(&query_items(&pool, &images).await.unwrap()), ["shot"]);

        let stored = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
        assert_eq!(stored.updated_at, image.updated_at);
        assert!(stored.has_ocr_text);
        let listed = find_item_for_list_by_id(&pool, "shot")
            .await
            .unwrap()
            .unwrap();
        assert!(listed.has_ocr_text);
        assert_eq!(listed.search_text, None, "the list never carries the text");
        assert_eq!(
            find_ocr_text(&pool, "shot").await.unwrap().as_deref(),
            Some(text)
        );
    }

    #[tokio::test]
    async fn ocr_result_is_stored_once_and_only_for_a_claimed_row() {
        let pool = memory_pool().await;
        insert_item(&pool, &image_row("shot", 1_700_000_000))
            .await
            .unwrap();
        store_ocr_text(&pool, "shot", Some("unclaimed"), Some("unclaimed"))
            .await
            .unwrap();
        assert!(find_ocr_text(&pool, "shot").await.unwrap().is_none());

        assert!(claim_ocr(&pool, "shot").await.unwrap());
        store_ocr_text(&pool, "shot", Some("first"), Some("first"))
            .await
            .unwrap();
        store_ocr_text(&pool, "shot", Some("second"), Some("second"))
            .await
            .unwrap();
        mark_ocr_skipped(&pool, "shot").await.unwrap();

        assert_eq!(
            find_ocr_text(&pool, "shot").await.unwrap().as_deref(),
            Some("first")
        );
        assert!(find_ocr_text(&pool, "missing").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_concealed_copy_of_an_item_makes_it_sensitive_and_drops_its_text() {
        let pool = memory_pool().await;
        let image = image_row("shot", 1_700_000_000);
        insert_item(&pool, &image).await.unwrap();
        assert!(claim_ocr(&pool, "shot").await.unwrap());
        store_ocr_text(&pool, "shot", Some("Password 1234"), Some("Password 1234"))
            .await
            .unwrap();

        let mut concealed = image.clone();
        concealed.id = "again".to_owned();
        concealed.is_sensitive = true;
        let used_at = DateTime::from_timestamp(1_700_000_500, 0).unwrap();
        let result = upsert_item(&pool, &concealed, used_at).await.unwrap();
        assert!(result.deduplicated);

        let stored = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
        assert!(stored.is_sensitive);
        assert_eq!(stored.ocr_text, None);
        assert_eq!(stored.ocr_status.as_deref(), Some("skipped"));
        assert_eq!(stored.search_text, None);
        assert!(!stored.has_ocr_text);
        let search = ClipboardItemQuery {
            keyword: Some("Password".to_owned()),
            ..Default::default()
        };
        assert!(query_items(&pool, &search).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn insert_keeps_recognized_text_for_an_undone_delete() {
        let pool = memory_pool().await;
        insert_item(&pool, &image_row("shot", 1_700_000_000))
            .await
            .unwrap();
        assert!(claim_ocr(&pool, "shot").await.unwrap());
        store_ocr_text(&pool, "shot", Some("Hello"), Some("Hello"))
            .await
            .unwrap();

        let deleted = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
        delete_item(&pool, "shot").await.unwrap();
        insert_item(&pool, &deleted).await.unwrap();

        let restored = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
        assert_eq!(restored.ocr_text.as_deref(), Some("Hello"));
        assert_eq!(restored.ocr_status.as_deref(), Some("done"));
        assert!(restored.has_ocr_text);
    }

    #[tokio::test]
    async fn search_fts_still_applies_filters() {
        let pool = memory_pool().await;
        let mut x = sample_item("x");
        x.content = "shared text".to_owned();
        x.search_text = Some("shared text".to_owned());
        x.is_favorite = true;
        let mut y = sample_item("y");
        y.content = "shared note".to_owned();
        y.search_text = Some("shared note".to_owned());
        insert_item(&pool, &x).await.unwrap();
        insert_item(&pool, &y).await.unwrap();

        let q = ClipboardItemQuery {
            keyword: Some("shared".to_owned()),
            favorite: Some(true),
            ..Default::default()
        };
        assert_eq!(ids(&query_items(&pool, &q).await.unwrap()), ["x"]);
    }

    #[tokio::test]
    async fn toggle_favorite_and_pinned_flip_flags() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("a")).await.unwrap();

        toggle_item_favorite(&pool, "a").await.unwrap();
        assert!(
            find_item_by_id(&pool, "a")
                .await
                .unwrap()
                .unwrap()
                .is_favorite
        );
        toggle_item_favorite(&pool, "a").await.unwrap();
        assert!(
            !find_item_by_id(&pool, "a")
                .await
                .unwrap()
                .unwrap()
                .is_favorite
        );

        toggle_item_pinned(&pool, "a").await.unwrap();
        assert!(
            find_item_by_id(&pool, "a")
                .await
                .unwrap()
                .unwrap()
                .is_pinned
        );
        toggle_item_pinned(&pool, "a").await.unwrap();
        assert!(
            !find_item_by_id(&pool, "a")
                .await
                .unwrap()
                .unwrap()
                .is_pinned
        );
    }

    #[tokio::test]
    async fn update_note_sets_and_clears() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("a")).await.unwrap();

        update_item_note(&pool, "a", Some("my note")).await.unwrap();
        assert_eq!(
            find_item_by_id(&pool, "a")
                .await
                .unwrap()
                .unwrap()
                .note
                .as_deref(),
            Some("my note")
        );

        update_item_note(&pool, "a", None).await.unwrap();
        assert_eq!(
            find_item_by_id(&pool, "a").await.unwrap().unwrap().note,
            None
        );
    }

    #[tokio::test]
    async fn fts_follows_note_edits_and_survives_metadata_updates() {
        let pool = memory_pool().await;
        let mut item = sample_item("a");
        item.search_text = Some("quarterly invoice".to_owned());
        insert_item(&pool, &item).await.unwrap();
        let search = |kw: &str| ClipboardItemQuery {
            keyword: Some(kw.to_owned()),
            ..Default::default()
        };

        update_item_note(&pool, "a", Some("supplier"))
            .await
            .unwrap();
        toggle_item_pinned(&pool, "a").await.unwrap();
        toggle_item_favorite(&pool, "a").await.unwrap();
        increment_item_use_count(&pool, "a", Utc::now())
            .await
            .unwrap();

        assert_eq!(
            ids(&query_items(&pool, &search("supplier")).await.unwrap()),
            ["a"]
        );
        assert_eq!(
            ids(&query_items(&pool, &search("invoice")).await.unwrap()),
            ["a"]
        );

        update_item_note(&pool, "a", None).await.unwrap();
        assert!(query_items(&pool, &search("supplier"))
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn increment_use_count_bumps_count_and_updated_at() {
        let pool = memory_pool().await;
        let item = sample_item("a");
        let original_updated_at = item.updated_at;
        insert_item(&pool, &item).await.unwrap();

        increment_item_use_count(&pool, "a", Utc::now())
            .await
            .unwrap();

        let after = find_item_by_id(&pool, "a").await.unwrap().unwrap();
        assert_eq!(after.use_count, 2);
        assert!(after.updated_at > original_updated_at);
    }

    #[tokio::test]
    async fn delete_item_removes_row() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("a")).await.unwrap();

        // Deleting a text row: no image file name returned.
        assert_eq!(delete_item(&pool, "a").await.unwrap(), None);
        assert!(find_item_by_id(&pool, "a").await.unwrap().is_none());

        // A missing record: also None, no error.
        assert_eq!(delete_item(&pool, "missing").await.unwrap(), None);
    }

    #[tokio::test]
    async fn delete_image_item_returns_file_name() {
        let pool = memory_pool().await;
        let mut img = sample_item("img");
        img.kind = ClipboardKind::Image;
        img.content = "deadbeef.png".to_owned();
        img.content_hash = content_hash(ClipboardKind::Image, "deadbeef.png");
        insert_item(&pool, &img).await.unwrap();

        // Deleting an image row: the stored file name is returned so the caller deletes the image.
        assert_eq!(
            delete_item(&pool, "img").await.unwrap().as_deref(),
            Some("deadbeef.png")
        );
        assert!(find_item_by_id(&pool, "img").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn clear_items_optionally_keeps_favorites_and_pinned() {
        let pool = memory_pool().await;
        let mut fav = sample_item("fav");
        fav.is_favorite = true;
        fav.created_at = DateTime::from_timestamp(1_700_000_001, 0).unwrap();
        insert_item(&pool, &fav).await.unwrap();
        let mut pin = sample_item("pin");
        pin.is_pinned = true;
        pin.created_at = DateTime::from_timestamp(1_700_000_002, 0).unwrap();
        insert_item(&pool, &pin).await.unwrap();
        let mut both = sample_item("both");
        both.is_favorite = true;
        both.is_pinned = true;
        both.created_at = DateTime::from_timestamp(1_700_000_003, 0).unwrap();
        insert_item(&pool, &both).await.unwrap();
        let mut plain = sample_item("plain");
        plain.created_at = DateTime::from_timestamp(1_700_000_004, 0).unwrap();
        insert_item(&pool, &plain).await.unwrap();

        assert_eq!(clear_items(&pool, false, false).await.unwrap().removed, 1);
        assert_eq!(
            ids(&query_items(&pool, &ClipboardItemQuery::default())
                .await
                .unwrap()),
            ["both", "pin", "fav"]
        );

        assert_eq!(clear_items(&pool, true, false).await.unwrap().removed, 1);
        assert_eq!(
            ids(&query_items(&pool, &ClipboardItemQuery::default())
                .await
                .unwrap()),
            ["both", "pin"]
        );

        assert_eq!(clear_items(&pool, true, true).await.unwrap().removed, 2);
        assert!(query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn cleanup_history_drops_old_items_keeping_pinned_and_favorite() {
        let pool = memory_pool().await;
        let mk = |id: &str, ts: i64, fav: bool, pin: bool| {
            let mut it = sample_item(id);
            it.created_at = DateTime::from_timestamp(ts, 0).unwrap();
            it.updated_at = it.created_at;
            it.is_favorite = fav;
            it.is_pinned = pin;
            it
        };
        let old_plain = mk("old", 1_000, false, false);
        let old_fav = mk("old-fav", 1_000, true, false);
        let old_pin = mk("old-pin", 1_000, false, true);
        let recent = mk("recent", 9_000, false, false);
        for item in [&old_plain, &old_fav, &old_pin, &recent] {
            insert_item(&pool, item).await.unwrap();
        }

        let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
        let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();
        assert_eq!(outcome.removed, 1);
        assert!(outcome.image_files.is_empty());

        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        // Pinned always first; kept: old-pin, old-fav, recent.
        assert_eq!(ids(&all), ["old-pin", "recent", "old-fav"]);
    }

    #[tokio::test]
    async fn cleanup_history_enforces_max_count_keeping_pinned_and_favorite() {
        let pool = memory_pool().await;
        // Five ordinary items + one favorite + one pinned; with max_count = 2 only the two newest
        // ordinary items stay.
        for n in 0..5i64 {
            let mut it = sample_item(&format!("p{n}"));
            if n == 0 {
                it.kind = ClipboardKind::Image;
                it.content = "cafe1234.png".to_owned();
                it.content_hash = content_hash(it.kind, &it.content);
            }
            it.created_at = DateTime::from_timestamp(1_000 + n, 0).unwrap();
            it.updated_at = it.created_at;
            insert_item(&pool, &it).await.unwrap();
        }
        let mut fav = sample_item("fav");
        fav.is_favorite = true;
        fav.created_at = DateTime::from_timestamp(500, 0).unwrap();
        fav.updated_at = fav.created_at;
        insert_item(&pool, &fav).await.unwrap();
        let mut pin = sample_item("pin");
        pin.is_pinned = true;
        pin.created_at = DateTime::from_timestamp(400, 0).unwrap();
        pin.updated_at = pin.created_at;
        insert_item(&pool, &pin).await.unwrap();

        let outcome = cleanup_history(&pool, None, Some(2)).await.unwrap();
        assert_eq!(outcome.removed, 3); // p0, p1, p2 deleted
        assert_eq!(outcome.image_files, ["cafe1234.png"]);
        assert_eq!(outcome.removed_image_ids, ["p0".to_owned()].into());

        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(ids(&all), ["pin", "p4", "p3", "fav"]);
    }

    #[tokio::test]
    async fn cleanup_history_keeps_an_old_item_copied_again() {
        let pool = memory_pool().await;
        let mut copied_again = sample_item("copied-again");
        copied_again.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
        copied_again.updated_at = DateTime::from_timestamp(9_000, 0).unwrap();
        let mut old = sample_item("old");
        old.created_at = DateTime::from_timestamp(2_000, 0).unwrap();
        old.updated_at = old.created_at;
        for item in [&copied_again, &old] {
            insert_item(&pool, item).await.unwrap();
        }

        let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
        assert_eq!(
            cleanup_history(&pool, Some(cutoff), None)
                .await
                .unwrap()
                .removed,
            1
        );
        assert_eq!(
            ids(&query_items(&pool, &ClipboardItemQuery::default())
                .await
                .unwrap()),
            ["copied-again"]
        );

        let mut newer = sample_item("newer");
        newer.created_at = DateTime::from_timestamp(3_000, 0).unwrap();
        newer.updated_at = newer.created_at;
        insert_item(&pool, &newer).await.unwrap();
        assert_eq!(
            cleanup_history(&pool, None, Some(1)).await.unwrap().removed,
            1
        );
        assert_eq!(
            ids(&query_items(&pool, &ClipboardItemQuery::default())
                .await
                .unwrap()),
            ["copied-again"]
        );
    }

    #[tokio::test]
    async fn cleanup_history_no_op_when_both_disabled() {
        let pool = memory_pool().await;
        insert_item(&pool, &sample_item("a")).await.unwrap();
        assert_eq!(cleanup_history(&pool, None, None).await.unwrap().removed, 0);
        assert_eq!(
            cleanup_history(&pool, None, Some(0)).await.unwrap().removed,
            0
        );
        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(ids(&all), ["a"]);
    }

    #[tokio::test]
    async fn cleanup_history_collects_deleted_image_file_names() {
        let pool = memory_pool().await;
        // An old image + an old text, both before the cutoff; only the image goes into
        // image_files.
        let mut img = sample_item("img");
        img.kind = ClipboardKind::Image;
        img.content = "cafe1234.png".to_owned();
        img.content_hash = content_hash(ClipboardKind::Image, "cafe1234.png");
        img.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
        img.updated_at = img.created_at;
        let mut txt = sample_item("txt");
        txt.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
        txt.updated_at = txt.created_at;
        insert_item(&pool, &img).await.unwrap();
        insert_item(&pool, &txt).await.unwrap();

        let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
        let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();
        assert_eq!(outcome.removed_image_ids, ["img".to_owned()].into());
        assert_eq!(outcome.removed, 2);
        assert_eq!(outcome.image_files, vec!["cafe1234.png".to_owned()]);
    }

    /// Inserts pinboard `g1` and an ordinary item `id` created at `ts` that belongs to it.
    async fn insert_pinboard_item(pool: &SqlitePool, id: &str, ts: i64) {
        let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let group = ClipboardGroup {
            id: "g1".to_owned(),
            name: "G1".to_owned(),
            icon: "i-lets-icons:folder".to_owned(),
            color: None,
            is_hidden: false,
            sort_order: 0,
            created_at: now,
            updated_at: now,
        };
        insert_group(pool, &group).await.unwrap();

        let mut item = sample_item(id);
        item.created_at = DateTime::from_timestamp(ts, 0).unwrap();
        item.updated_at = item.created_at;
        insert_item(pool, &item).await.unwrap();
        crate::db::groups::add_item_groups(pool, id, &["g1".to_owned()])
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn cleanup_history_by_retention_keeps_pinboard_items() {
        let pool = memory_pool().await;
        insert_pinboard_item(&pool, "old-board", 1_000).await;
        let mut old = sample_item("old");
        old.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
        old.updated_at = old.created_at;
        insert_item(&pool, &old).await.unwrap();

        let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
        let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();

        assert_eq!(outcome.removed, 1);
        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(ids(&all), ["old-board"]);
        assert_eq!(all[0].group_ids.as_deref(), Some("g1"));
    }

    #[tokio::test]
    async fn cleanup_history_by_max_count_keeps_pinboard_items() {
        let pool = memory_pool().await;
        insert_pinboard_item(&pool, "board", 100).await;
        for n in 0..3i64 {
            let mut it = sample_item(&format!("p{n}"));
            it.created_at = DateTime::from_timestamp(1_000 + n, 0).unwrap();
            it.updated_at = it.created_at;
            insert_item(&pool, &it).await.unwrap();
        }

        let outcome = cleanup_history(&pool, None, Some(1)).await.unwrap();

        // The pinboard item neither counts toward max nor gets deleted.
        assert_eq!(outcome.removed, 2);
        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(ids(&all), ["p2", "board"]);
    }

    #[tokio::test]
    async fn clear_items_keeps_pinboard_items() {
        let pool = memory_pool().await;
        insert_pinboard_item(&pool, "board", 1_000).await;
        sqlx::query("UPDATE clipboard_items SET is_favorite = 1 WHERE id = 'board'")
            .execute(&pool)
            .await
            .unwrap();
        insert_item(&pool, &sample_item("plain")).await.unwrap();

        // Even with favorites and pinned items asked to go, the pinboard item stays.
        assert_eq!(clear_items(&pool, true, true).await.unwrap().removed, 1);
        let all = query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(ids(&all), ["board"]);
    }

    #[tokio::test]
    async fn cleanup_history_drops_items_taken_out_of_a_pinboard() {
        let pool = memory_pool().await;
        insert_pinboard_item(&pool, "was-board", 1_000).await;
        let in_board = crate::db::groups::toggle_item_group(&pool, "was-board", "g1")
            .await
            .unwrap();
        assert!(!in_board);

        let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
        let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();

        assert_eq!(outcome.removed, 1);
        assert!(query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()
            .is_empty());
    }

    #[test]
    fn keyword_filter_classifies_by_char_length() {
        assert_eq!(KeywordFilter::from_keyword(None), KeywordFilter::None);
        assert_eq!(
            KeywordFilter::from_keyword(Some("   ")),
            KeywordFilter::None
        );

        // 1–2 characters use LIKE (CJK too).
        assert_eq!(
            KeywordFilter::from_keyword(Some("a")),
            KeywordFilter::Like("a".to_owned())
        );
        assert_eq!(
            KeywordFilter::from_keyword(Some("中文")),
            KeywordFilter::Like("中文".to_owned())
        );

        // ≥3 characters use FTS.
        assert_eq!(
            KeywordFilter::from_keyword(Some("foo")),
            KeywordFilter::Fts("\"foo\"*".to_owned())
        );
        assert_eq!(
            KeywordFilter::from_keyword(Some("foo bar")),
            KeywordFilter::Fts("\"foo\"* \"bar\"*".to_owned())
        );
        assert_eq!(
            KeywordFilter::from_keyword(Some("a\"b")),
            KeywordFilter::Fts("\"a\"\"b\"*".to_owned())
        );
    }

    #[test]
    fn keyword_filter_drops_multi_token_short_words_to_like() {
        // The whole string has ≥3 characters but each word < 3: trigram never matches < 3
        // character tokens,
        // and FTS5 ANDs several tokens, so any short word makes the result empty → must use LIKE.
        assert_eq!(
            KeywordFilter::from_keyword(Some("a b")),
            KeywordFilter::Like("a b".to_owned())
        );
        assert_eq!(
            KeywordFilter::from_keyword(Some("ab cd")),
            KeywordFilter::Like("ab cd".to_owned())
        );
        // Mixed lengths: one word under 3 characters empties the whole FTS expression → LIKE.
        assert_eq!(
            KeywordFilter::from_keyword(Some("foo b")),
            KeywordFilter::Like("foo b".to_owned())
        );
        // Every word ≥3 characters still uses FTS (regression check, same meaning).
        assert_eq!(
            KeywordFilter::from_keyword(Some("foo bar baz")),
            KeywordFilter::Fts("\"foo\"* \"bar\"* \"baz\"*".to_owned())
        );
    }

    #[tokio::test]
    async fn multi_token_short_keyword_falls_back_to_like() {
        let pool = memory_pool().await;
        let mut item = sample_item("short");
        item.content = "ab cd ef".to_owned();
        item.content_hash = content_hash(ClipboardKind::Text, &item.content);
        item.search_text = Some("ab cd ef".to_owned());
        insert_item(&pool, &item).await.unwrap();

        let q = ClipboardItemQuery {
            keyword: Some("ab cd".to_owned()),
            ..Default::default()
        };

        // The old logic used the whole length (5 ≥ 3) and chose FTS: `"ab"* "cd"*`, both tokens
        // under 3,
        // trigram returned 0 rows → the item just inserted was not found. Now it falls back to
        // LIKE `%ab cd%` by word length, and matches.
        let found = query_items(&pool, &q).await.unwrap();
        assert_eq!(ids(&found), ["short"]);
    }

    /// Test time zone with one daylight-saving switch at `SWITCH` (Unix seconds): `BEFORE` seconds
    /// east of UTC until then, `AFTER` from then on (chrono-tz is not a dependency).
    #[derive(Debug, Clone, Copy)]
    struct OneSwitchZone<const SWITCH: i64, const BEFORE: i32, const AFTER: i32>;

    impl<const SWITCH: i64, const BEFORE: i32, const AFTER: i32> OneSwitchZone<SWITCH, BEFORE, AFTER> {
        fn switch() -> NaiveDateTime {
            DateTime::from_timestamp(SWITCH, 0).unwrap().naive_utc()
        }
    }

    impl<const SWITCH: i64, const BEFORE: i32, const AFTER: i32> TimeZone
        for OneSwitchZone<SWITCH, BEFORE, AFTER>
    {
        type Offset = FixedOffset;

        fn from_offset(_: &FixedOffset) -> Self {
            Self
        }

        fn offset_from_local_date(&self, local: &NaiveDate) -> MappedLocalTime<FixedOffset> {
            self.offset_from_local_datetime(&local.and_time(NaiveTime::MIN))
        }

        fn offset_from_local_datetime(
            &self,
            local: &NaiveDateTime,
        ) -> MappedLocalTime<FixedOffset> {
            let before = FixedOffset::east_opt(BEFORE).unwrap();
            let after = FixedOffset::east_opt(AFTER).unwrap();
            let fits_before = *local - TimeDelta::seconds(BEFORE.into()) < Self::switch();
            let fits_after = *local - TimeDelta::seconds(AFTER.into()) >= Self::switch();

            match (fits_before, fits_after) {
                (true, true) => MappedLocalTime::Ambiguous(before, after),
                (true, false) => MappedLocalTime::Single(before),
                (false, true) => MappedLocalTime::Single(after),
                (false, false) => MappedLocalTime::None,
            }
        }

        fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
            self.offset_from_utc_datetime(&utc.and_time(NaiveTime::MIN))
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
            let seconds = if *utc < Self::switch() { BEFORE } else { AFTER };
            FixedOffset::east_opt(seconds).unwrap()
        }
    }

    /// Rome, spring forward: 2026-03-29 02:00 +01:00 becomes 03:00 +02:00.
    const ROME_SPRING: OneSwitchZone<1_774_746_000, 3600, 7200> = OneSwitchZone;
    /// Rome, fall back: 2026-10-25 03:00 +02:00 becomes 02:00 +01:00.
    const ROME_FALL: OneSwitchZone<1_792_890_000, 7200, 3600> = OneSwitchZone;
    /// A zone that skips midnight: 2026-09-06 00:00 -04:00 becomes 01:00 -03:00.
    const MIDNIGHT_GAP: OneSwitchZone<1_788_667_200, -14_400, -10_800> = OneSwitchZone;
    /// A zone that lives midnight twice: 2026-04-05 01:00 -02:00 becomes 00:00 -03:00.
    const MIDNIGHT_TWICE: OneSwitchZone<1_775_358_000, -7200, -10_800> = OneSwitchZone;

    fn utc(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn local<Tz: TimeZone>(zone: &Tz, text: &str) -> DateTime<Tz> {
        zone.from_local_datetime(&text.parse::<NaiveDateTime>().unwrap())
            .single()
            .unwrap()
    }

    fn range(start: &str, end: Option<&str>) -> CreatedRange {
        CreatedRange {
            start: utc(start),
            end: end.map(utc),
        }
    }

    #[test]
    fn date_filter_deserializes_from_the_frontend_names() {
        for (name, filter) in [
            ("today", ClipboardDateFilter::Today),
            ("yesterday", ClipboardDateFilter::Yesterday),
            ("last7Days", ClipboardDateFilter::Last7Days),
            ("last30Days", ClipboardDateFilter::Last30Days),
        ] {
            let json = format!(r#"{{"dateFilter":"{name}","limit":20,"offset":0}}"#);
            let q: ClipboardItemQuery = serde_json::from_str(&json).unwrap();
            assert_eq!(q.date_filter, Some(filter));
            assert_eq!(
                serde_json::to_string(&filter).unwrap(),
                format!("\"{name}\"")
            );
        }
    }

    #[test]
    fn date_bounds_count_local_calendar_days() {
        let zone = FixedOffset::east_opt(3600).unwrap();
        let now = local(&zone, "2026-11-17T10:30:00");

        assert_eq!(
            date_bounds(ClipboardDateFilter::Today, &now),
            range("2026-11-16T23:00:00Z", None)
        );
        assert_eq!(
            date_bounds(ClipboardDateFilter::Yesterday, &now),
            range("2026-11-15T23:00:00Z", Some("2026-11-16T23:00:00Z"))
        );
        assert_eq!(
            date_bounds(ClipboardDateFilter::Last7Days, &now),
            range("2026-11-10T23:00:00Z", None)
        );
        assert_eq!(
            date_bounds(ClipboardDateFilter::Last30Days, &now),
            range("2026-10-18T23:00:00Z", None)
        );

        // Just after local midnight the UTC date is still the day before.
        let after_midnight = local(&zone, "2026-11-17T00:10:00");
        assert_eq!(
            date_bounds(ClipboardDateFilter::Today, &after_midnight),
            range("2026-11-16T23:00:00Z", None)
        );
    }

    #[test]
    fn date_bounds_stay_at_local_midnight_across_daylight_saving() {
        let spring = local(&ROME_SPRING, "2026-03-30T12:00:00");
        // The 23-hour day of the switch is a whole "yesterday".
        assert_eq!(
            date_bounds(ClipboardDateFilter::Yesterday, &spring),
            range("2026-03-28T23:00:00Z", Some("2026-03-29T22:00:00Z"))
        );
        assert_eq!(
            date_bounds(ClipboardDateFilter::Last7Days, &spring),
            range("2026-03-23T23:00:00Z", None)
        );

        let fall = local(&ROME_FALL, "2026-10-26T12:00:00");
        // The 25-hour day of the switch is a whole "yesterday".
        assert_eq!(
            date_bounds(ClipboardDateFilter::Yesterday, &fall),
            range("2026-10-24T22:00:00Z", Some("2026-10-25T23:00:00Z"))
        );
        assert_eq!(
            date_bounds(ClipboardDateFilter::Today, &fall),
            range("2026-10-25T23:00:00Z", None)
        );

        // Midnight does not exist on the switch day: the day starts at 01:00 -03:00.
        let gap = local(&MIDNIGHT_GAP, "2026-09-06T12:00:00");
        assert_eq!(
            date_bounds(ClipboardDateFilter::Today, &gap),
            range("2026-09-06T04:00:00Z", None)
        );
        assert_eq!(
            date_bounds(ClipboardDateFilter::Yesterday, &gap),
            range("2026-09-05T04:00:00Z", Some("2026-09-06T04:00:00Z"))
        );

        // Midnight happens twice on the switch day: the day starts at the first one.
        let twice = local(&MIDNIGHT_TWICE, "2026-04-05T12:00:00");
        assert_eq!(
            date_bounds(ClipboardDateFilter::Today, &twice),
            range("2026-04-05T02:00:00Z", None)
        );
    }

    #[tokio::test]
    async fn date_filter_keeps_items_copied_in_the_period() {
        let pool = memory_pool().await;
        let app_ts = utc("2026-01-01T00:00:00Z");
        insert_group(
            &pool,
            &ClipboardGroup {
                id: "g1".to_owned(),
                name: "G1".to_owned(),
                icon: "i-lets-icons:folder".to_owned(),
                color: None,
                is_hidden: false,
                sort_order: 0,
                created_at: app_ts,
                updated_at: app_ts,
            },
        )
        .await
        .unwrap();
        for (id, name) in [("chrome.exe", "Google Chrome"), ("code.exe", "Code")] {
            crate::db::apps::upsert_app(
                &pool,
                &crate::db::models::ClipboardApp {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    icon_file: None,
                    platform: Platform::Windows,
                    created_at: app_ts,
                    updated_at: app_ts,
                },
            )
            .await
            .unwrap();
        }
        let item = |id: &str, created: &str, kind: ClipboardKind, app: Option<&str>| {
            let mut item = sample_item(id);
            item.kind = kind;
            item.source_app_id = app.map(str::to_owned);
            item.created_at = utc(created);
            item.updated_at = item.created_at;
            item
        };
        let mut reused = item(
            "days20",
            "2026-10-28T12:00:00Z",
            ClipboardKind::Text,
            Some("chrome.exe"),
        );
        // Pasted again today and pinned: the copy time still decides.
        reused.updated_at = utc("2026-11-17T09:30:00Z");
        reused.is_pinned = true;
        let mut today = item(
            "today",
            "2026-11-17T09:00:00.123456Z",
            ClipboardKind::Text,
            Some("chrome.exe"),
        );
        today.search_text = Some("invoice today".to_owned());
        let mut yesterday = item(
            "yesterday",
            "2026-11-16T12:00:00Z",
            ClipboardKind::Image,
            Some("chrome.exe"),
        );
        yesterday.search_text = Some("invoice yesterday".to_owned());
        yesterday.is_favorite = true;
        for row in [
            today,
            item(
                "midnight",
                "2026-11-16T23:00:00Z",
                ClipboardKind::Text,
                None,
            ),
            // Within the boundary second: `.` sorts after the `+` of a whole-second bound.
            item(
                "midnight-fraction",
                "2026-11-16T23:00:00.000001Z",
                ClipboardKind::Text,
                None,
            ),
            item(
                "before-midnight",
                "2026-11-16T22:59:59.999999Z",
                ClipboardKind::Text,
                None,
            ),
            yesterday,
            item(
                "days5",
                "2026-11-12T12:00:00Z",
                ClipboardKind::Text,
                Some("code.exe"),
            ),
            reused,
        ] {
            insert_item(&pool, &row).await.unwrap();
        }
        for id in ["today", "yesterday"] {
            crate::db::groups::add_item_groups(&pool, id, &["g1".to_owned()])
                .await
                .unwrap();
        }

        // Every writer stores the RFC 3339 `+00:00` shape the bounds are compared with.
        let (stored,): (String,) =
            sqlx::query_as("SELECT created_at FROM clipboard_items WHERE id = 'today'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(stored, "2026-11-17T09:00:00.123456+00:00");

        let now = local(&FixedOffset::east_opt(3600).unwrap(), "2026-11-17T10:30:00");
        let found = |q: ClipboardItemQuery| {
            let pool = pool.clone();
            async move {
                let q = ClipboardItemQuery { limit: 100, ..q };
                let (items, total) = query_items_page_at(&pool, &q, &now).await.unwrap();
                assert_eq!(total, i64::try_from(items.len()).unwrap());
                let mut found: Vec<String> = items.into_iter().map(|item| item.id).collect();
                found.sort_unstable();
                found
            }
        };
        let by_date = |date_filter| ClipboardItemQuery {
            date_filter,
            ..Default::default()
        };

        assert_eq!(
            found(by_date(Some(ClipboardDateFilter::Today))).await,
            ["midnight", "midnight-fraction", "today"]
        );
        assert_eq!(
            found(by_date(Some(ClipboardDateFilter::Yesterday))).await,
            ["before-midnight", "yesterday"]
        );
        assert_eq!(
            found(by_date(Some(ClipboardDateFilter::Last7Days))).await,
            [
                "before-midnight",
                "days5",
                "midnight",
                "midnight-fraction",
                "today",
                "yesterday"
            ]
        );
        assert_eq!(
            found(by_date(Some(ClipboardDateFilter::Last30Days)))
                .await
                .len(),
            7
        );
        assert_eq!(found(by_date(None)).await.len(), 7);

        // Combined with the type and app chips, the text search, a pinboard and the favorites.
        let combined = [
            (
                ClipboardDateFilter::Last7Days,
                ClipboardItemQuery {
                    type_filter: Some(ClipboardTypeFilter::Text),
                    keyword: Some("app:chrome".to_owned()),
                    ..Default::default()
                },
                vec!["today"],
            ),
            (
                ClipboardDateFilter::Yesterday,
                ClipboardItemQuery {
                    type_filter: Some(ClipboardTypeFilter::Image),
                    ..Default::default()
                },
                vec!["yesterday"],
            ),
            (
                ClipboardDateFilter::Last30Days,
                ClipboardItemQuery {
                    keyword: Some("app:chrome".to_owned()),
                    ..Default::default()
                },
                vec!["days20", "today", "yesterday"],
            ),
            (
                ClipboardDateFilter::Yesterday,
                ClipboardItemQuery {
                    keyword: Some("invoice".to_owned()),
                    ..Default::default()
                },
                vec!["yesterday"],
            ),
            (
                ClipboardDateFilter::Today,
                ClipboardItemQuery {
                    keyword: Some("in".to_owned()),
                    ..Default::default()
                },
                vec!["today"],
            ),
            (
                ClipboardDateFilter::Today,
                ClipboardItemQuery {
                    group_id: Some("g1".to_owned()),
                    ..Default::default()
                },
                vec!["today"],
            ),
            (
                ClipboardDateFilter::Last7Days,
                ClipboardItemQuery {
                    group: Some(ClipboardGroupFilter::Favorite),
                    ..Default::default()
                },
                vec!["yesterday"],
            ),
        ];
        for (date_filter, q, expected) in combined {
            let q = ClipboardItemQuery {
                date_filter: Some(date_filter),
                ..q
            };
            assert_eq!(found(q).await, expected);
        }
    }

    #[test]
    fn escape_like_escapes_special_chars() {
        assert_eq!(escape_like("100%"), "100\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
        assert_eq!(escape_like("c:\\path"), "c:\\\\path");
    }
}
