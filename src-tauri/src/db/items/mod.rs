//! Clipboard item repository: insert / dedup, lookups, flags, notes, text edits, use count and
//! delete. Queries live in `search`, text recognition in `ocr`, history trimming in `cleanup`.

use anyhow::Context;
use blake3::Hasher;
use chrono::{DateTime, Utc};
use sqlx::{Executor, QueryBuilder, Sqlite, SqliteConnection, SqlitePool, Transaction};

use crate::core::Result;
use crate::db::models::{ClipboardItem, ClipboardKind};

mod cleanup;
mod ocr;
mod search;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use cleanup::BULK_DELETE_ROWS;
pub use cleanup::{cleanup_history, clear_items};
pub use ocr::{
    claim_ocr, find_ocr_text, mark_item_sensitive, mark_ocr_skipped, next_ocr_candidate,
    release_ocr_claim, store_ocr_text, OcrCandidate,
};
#[cfg(test)]
pub use search::query_items;
pub use search::{locate_history_item, query_item_ids, query_items_page, HistoryLocation};

const SELECT_ITEM: &str = "SELECT id, kind, sub_kind, group_id, source_app_id, content, \
     source_device_id, source_device_name, \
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
     clipboard_items.source_device_id, clipboard_items.source_device_name, \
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

/// The row in effect and whether it matched existing content. A match can leave history untouched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsertResult {
    pub id: String,
    pub deduplicated: bool,
    /// Attribution of the committed row, retained when a local copy matches a received card.
    pub source_device_id: Option<String>,
    /// True for every local upsert. A LAN match can leave the row unchanged.
    pub changed: bool,
}

/// How an upsert handles a row with the same content hash.
pub(crate) enum ItemMatch {
    /// Counts a local copy as a use and applies capture metadata updates.
    LocalUse,
    /// Moves a non-sensitive match forward while preserving its attribution and use count.
    LanReceive,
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

/// Main insert entry: deduplicated by `item.content_hash`, in one immediate (write) transaction
/// so two writers of the same content at the same moment (local capture, a LAN receive) never
/// both insert.
pub async fn upsert_item(
    pool: &SqlitePool,
    item: &ClipboardItem,
    used_at: DateTime<Utc>,
) -> Result<UpsertResult> {
    let tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .context("failed to start clipboard item upsert")?;
    upsert_item_in_transaction(tx, item, used_at, ItemMatch::LocalUse).await
}

/// Runs the upsert and commits an already acquired immediate transaction.
pub(crate) async fn upsert_item_in_transaction(
    mut tx: Transaction<'_, Sqlite>,
    item: &ClipboardItem,
    used_at: DateTime<Utc>,
    on_match: ItemMatch,
) -> Result<UpsertResult> {
    let result = upsert_item_in(&mut tx, item, used_at, on_match).await?;
    tx.commit()
        .await
        .context("failed to commit clipboard item upsert")?;
    Ok(result)
}

/// [`upsert_item`] on a connection the caller holds, for writes that must share its transaction.
/// The match action controls how existing content is moved forward. The lookup and insert
/// are only race-free inside a write transaction.
async fn upsert_item_in(
    conn: &mut SqliteConnection,
    item: &ClipboardItem,
    used_at: DateTime<Utc>,
    on_match: ItemMatch,
) -> Result<UpsertResult> {
    if let Some(existing) = find_item_by_content_hash(&mut *conn, &item.content_hash).await? {
        let changed = match on_match {
            ItemMatch::LocalUse => {
                increment_item_use_count(&mut *conn, &existing.id, used_at).await?;
                if item.is_sensitive && !existing.is_sensitive {
                    mark_item_sensitive(conn, &existing.id).await?;
                }
                // Rows from before migration 0007 learn their language when copied again.
                if existing.code_language.is_none() && item.code_language.is_some() {
                    if let Err(err) =
                        set_code_language(&mut *conn, &existing.id, item.code_language.as_deref())
                            .await
                    {
                        log::warn!("set code language of a repeated copy failed: {err:?}");
                    }
                }
                true
            }
            ItemMatch::LanReceive => {
                let moved = accept_match(conn, &existing.id, used_at, item.is_sensitive).await?;
                let marks = item.is_sensitive && !existing.is_sensitive;
                if marks {
                    mark_item_sensitive(conn, &existing.id).await?;
                }
                moved || marks
            }
        };
        return Ok(UpsertResult {
            id: existing.id,
            deduplicated: true,
            source_device_id: existing.source_device_id,
            changed,
        });
    }

    insert_item(&mut *conn, item).await?;
    Ok(UpsertResult {
        id: item.id.clone(),
        deduplicated: false,
        source_device_id: item.source_device_id.clone(),
        changed: true,
    })
}

/// Moves a received match forward while preserving its attribution, use count and metadata.
/// A sensitive match is written only by text received as sensitive, which the user allowed, and
/// an older timestamp cannot undo a more recent use.
async fn accept_match(
    conn: &mut SqliteConnection,
    id: &str,
    received_at: DateTime<Utc>,
    is_sensitive: bool,
) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE clipboard_items SET updated_at = ?1 \
         WHERE id = ?2 AND (is_sensitive = 0 OR ?3) AND updated_at < ?1",
    )
    .bind(received_at)
    .bind(id)
    .bind(is_sensitive)
    .execute(conn)
    .await
    .context("failed to accept matching clipboard item")?;
    Ok(result.rows_affected() != 0)
}

/// Sets the programming language of an item; metadata, so `updated_at` stays.
async fn set_code_language<'e, E>(executor: E, id: &str, language: Option<&str>) -> Result<()>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query("UPDATE clipboard_items SET code_language = ? WHERE id = ?")
        .bind(language)
        .bind(id)
        .execute(executor)
        .await
        .context("failed to set the code language")?;
    Ok(())
}

/// The latest record with this `content_hash` (uses the `idx_clipboard_items_content_hash`
/// index).
pub async fn find_item_by_content_hash<'e, E>(
    executor: E,
    hash: &str,
) -> Result<Option<ClipboardItem>>
where
    E: Executor<'e, Database = Sqlite>,
{
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_ITEM);
    qb.push(" WHERE content_hash = ")
        .push_bind(hash.to_owned())
        .push(" ORDER BY created_at DESC LIMIT 1");

    Ok(qb
        .build_query_as::<ClipboardItem>()
        .fetch_optional(executor)
        .await
        .context("failed to find clipboard item by content_hash")?)
}

/// Inserts a clipboard record (no dedup; use [`upsert_item`] for that).
pub async fn insert_item<'e, E>(executor: E, item: &ClipboardItem) -> Result<()>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "INSERT INTO clipboard_items \
         (id, kind, sub_kind, group_id, source_app_id, content, content_hash, search_text, \
          summary, file_types, size, width, height, use_count, is_favorite, is_pinned, is_sensitive, platform, note, \
          created_at, updated_at, ocr_text, ocr_status, code_language, source_device_id, source_device_name) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
    .bind(item.source_device_id.as_deref())
    .bind(item.source_device_name.as_deref())
    .execute(executor)
    .await
    .context("failed to insert clipboard item")?;
    Ok(())
}

/// Finds one record by `id`; `None` when missing.
pub async fn find_item_by_id<'e, E>(executor: E, id: &str) -> Result<Option<ClipboardItem>>
where
    E: Executor<'e, Database = Sqlite>,
{
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_ITEM);
    qb.push(" WHERE id = ").push_bind(id.to_owned());

    Ok(qb
        .build_query_as::<ClipboardItem>()
        .fetch_optional(executor)
        .await
        .context("failed to find clipboard item by id")?)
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

    Ok(qb
        .build_query_as::<ClipboardItem>()
        .fetch_optional(pool)
        .await
        .context("failed to find clipboard item (list view) by id")?)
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

    Ok(qb
        .build_query_as::<ClipboardItem>()
        .fetch_all(pool)
        .await
        .context("failed to find clipboard items (list view) by ids")?)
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
/// An explicit edit makes the new text local and clears LAN attribution.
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
         source_device_id = NULL, source_device_name = NULL, \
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
        log::warn!("text item {id} not found");
        return Err(crate::core::AppError::user(
            crate::i18n::commands::Key::ItemNotFound,
        ));
    }
    Ok(())
}

/// `use_count + 1` and moves `updated_at` forward to `used_at` (on a dedup hit or a paste); an
/// earlier `used_at` (an image converted late, after a newer use) leaves it as it is.
pub async fn increment_item_use_count<'e, E>(
    executor: E,
    id: &str,
    used_at: DateTime<Utc>,
) -> Result<()>
where
    E: Executor<'e, Database = Sqlite>,
{
    sqlx::query(
        "UPDATE clipboard_items SET use_count = use_count + 1, \
         updated_at = MAX(updated_at, ?) WHERE id = ?",
    )
    .bind(used_at)
    .bind(id)
    .execute(executor)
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
