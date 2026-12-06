use anyhow::Context;
use sqlx::SqlitePool;

use crate::core::{AppError, Result};
use crate::db::models::ClipboardGroup;

const LIST_GROUPS_SQL: &str =
    "SELECT id, name, icon, color, is_hidden, sort_order, created_at, updated_at FROM clipboard_groups \
     ORDER BY sort_order ASC, created_at ASC";

/// Icon and color of the starter pinboard (folder icon, the orange of the pinboard palette).
const DEFAULT_PINBOARD_ICON: &str = "i-lets-icons:folder";
const DEFAULT_PINBOARD_COLOR: &str = "#ff9f0a";

/// Creates an empty pinboard named `name` when there is none yet. Returns whether it was created.
pub async fn insert_default_pinboard_if_none(pool: &SqlitePool, name: &str) -> Result<bool> {
    if !list_groups(pool).await?.is_empty() {
        return Ok(false);
    }

    let now = chrono::Utc::now();
    insert_group(
        pool,
        &ClipboardGroup {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_owned(),
            icon: DEFAULT_PINBOARD_ICON.to_owned(),
            color: Some(DEFAULT_PINBOARD_COLOR.to_owned()),
            is_hidden: false,
            sort_order: 0,
            created_at: now,
            updated_at: now,
        },
    )
    .await?;
    Ok(true)
}

/// Lists every pinboard by `sort_order` ascending (then `created_at`, for a stable order).
pub async fn list_groups(pool: &SqlitePool) -> Result<Vec<ClipboardGroup>> {
    let groups = sqlx::query_as::<_, ClipboardGroup>(LIST_GROUPS_SQL)
        .fetch_all(pool)
        .await
        .context("failed to list clipboard groups")?;
    Ok(groups)
}

/// The sort value for the next custom pinboard.
pub async fn next_group_sort_order(pool: &SqlitePool) -> Result<i64> {
    let row: (Option<i64>,) = sqlx::query_as("SELECT MAX(sort_order) FROM clipboard_groups")
        .fetch_one(pool)
        .await
        .context("failed to read max clipboard group sort order")?;

    Ok(row.0.unwrap_or(-1) + 1)
}

/// Creates a pinboard.
pub async fn insert_group(pool: &SqlitePool, group: &ClipboardGroup) -> Result<()> {
    sqlx::query(
        "INSERT INTO clipboard_groups (id, name, icon, color, is_hidden, sort_order, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(group.id.as_str())
    .bind(group.name.as_str())
    .bind(group.icon.as_str())
    .bind(group.color.as_deref())
    .bind(group.is_hidden)
    .bind(group.sort_order)
    .bind(group.created_at)
    .bind(group.updated_at)
    .execute(pool)
    .await
    .context("failed to insert clipboard group")?;
    Ok(())
}

/// Updates a pinboard's basic fields.
pub async fn update_group(
    pool: &SqlitePool,
    id: &str,
    name: &str,
    icon: &str,
    color: Option<&str>,
    is_hidden: bool,
) -> Result<()> {
    let now = chrono::Utc::now();
    sqlx::query(
        "UPDATE clipboard_groups SET name = ?, icon = ?, color = ?, is_hidden = ?, updated_at = ? WHERE id = ?",
    )
        .bind(name)
        .bind(icon)
        .bind(color)
        .bind(is_hidden)
        .bind(now)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to update clipboard group")?;
    Ok(())
}

/// Updates the order and hidden flag of several pinboards at once.
pub async fn update_group_layout(
    pool: &SqlitePool,
    ordered_ids: &[String],
    visible_ids: &[String],
) -> Result<()> {
    let now = chrono::Utc::now();
    let visible_set: std::collections::HashSet<&str> =
        visible_ids.iter().map(String::as_str).collect();

    for (index, id) in ordered_ids.iter().enumerate() {
        sqlx::query(
            "UPDATE clipboard_groups SET sort_order = ?, is_hidden = ?, updated_at = ? WHERE id = ?",
        )
        .bind(index as i64)
        .bind(!visible_set.contains(id.as_str()))
        .bind(now)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to update clipboard group layout")?;
    }

    Ok(())
}

/// Deletes a pinboard; its items' `group_id` is cleared by the `ON DELETE SET NULL` foreign key
/// (`foreign_keys` is on).
pub async fn delete_group(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM clipboard_groups WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await
        .context("failed to delete clipboard group")?;
    Ok(())
}

/// Adds `item_id` to pinboard `group_id`, or removes it when already there (Paste-style
/// multi-pinboard). Returns whether the item is a member afterwards.
/// Runs in one transaction; fails when the item or the pinboard does not exist.
pub async fn toggle_item_group(pool: &SqlitePool, item_id: &str, group_id: &str) -> Result<bool> {
    let mut tx = pool.begin().await.context("failed to start group toggle")?;

    let removed =
        sqlx::query("DELETE FROM clipboard_item_groups WHERE item_id = ? AND group_id = ?")
            .bind(item_id)
            .bind(group_id)
            .execute(&mut *tx)
            .await
            .context("failed to remove item from group")?
            .rows_affected();
    if removed > 0 {
        sync_legacy_group_id(&mut tx, item_id).await?;
        tx.commit().await.context("failed to commit group toggle")?;
        return Ok(false);
    }

    let now = chrono::Utc::now();
    let added = sqlx::query(
        "INSERT INTO clipboard_item_groups (item_id, group_id, created_at, updated_at) \
         SELECT i.id, g.id, ?, ? FROM clipboard_items i, clipboard_groups g \
         WHERE i.id = ? AND g.id = ?",
    )
    .bind(now)
    .bind(now)
    .bind(item_id)
    .bind(group_id)
    .execute(&mut *tx)
    .await
    .context("failed to add item to group")?
    .rows_affected();
    if added == 0 {
        return Err(AppError::Clipboard("item or pinboard not found".to_owned()));
    }

    sync_legacy_group_id(&mut tx, item_id).await?;
    tx.commit().await.context("failed to commit group toggle")?;
    Ok(true)
}

/// Keeps the legacy single-pinboard column `clipboard_items.group_id` in step with the memberships
/// table: the item's oldest remaining pinboard, or NULL. Backups made by older builds and older
/// code paths still read that column.
pub(super) async fn sync_legacy_group_id(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    item_id: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE clipboard_items SET group_id = (\
           SELECT group_id FROM clipboard_item_groups WHERE item_id = ? \
           ORDER BY created_at ASC, group_id ASC LIMIT 1) \
         WHERE id = ?",
    )
    .bind(item_id)
    .bind(item_id)
    .execute(&mut **tx)
    .await
    .context("failed to sync legacy pinboard column")?;
    Ok(())
}

/// Ids of the pinboards an item belongs to.
pub async fn item_group_ids(pool: &SqlitePool, item_id: &str) -> Result<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT group_id FROM clipboard_item_groups WHERE item_id = ? ORDER BY created_at",
    )
    .bind(item_id)
    .fetch_all(pool)
    .await
    .context("failed to read item groups")?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Adds memberships, skipping pinboards that no longer exist and ones already set.
pub async fn add_item_groups(pool: &SqlitePool, item_id: &str, group_ids: &[String]) -> Result<()> {
    let mut tx = pool
        .begin()
        .await
        .context("failed to start adding pinboard memberships")?;
    add_item_groups_in_tx(&mut tx, item_id, group_ids).await?;
    tx.commit()
        .await
        .context("failed to commit pinboard memberships")?;
    Ok(())
}

/// Adds existing pinboards idempotently and reports whether any membership was inserted.
pub(super) async fn add_item_groups_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    item_id: &str,
    group_ids: &[String],
) -> Result<bool> {
    let now = chrono::Utc::now();
    let mut changed = false;
    for group_id in group_ids {
        let added = sqlx::query(
            "INSERT OR IGNORE INTO clipboard_item_groups (item_id, group_id, created_at, updated_at) \
             SELECT ?, id, ?, ? FROM clipboard_groups WHERE id = ?",
        )
        .bind(item_id)
        .bind(now)
        .bind(now)
        .bind(group_id)
        .execute(&mut **tx)
        .await
        .context("failed to add item to group")?;
        changed |= added.rows_affected() != 0;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::items::{content_hash, find_item_by_id, insert_item};
    use crate::db::models::{ClipboardItem, ClipboardKind, Platform};
    use crate::db::test_support::memory_pool;
    use chrono::DateTime;

    fn sample_group(id: &str, sort_order: i64) -> ClipboardGroup {
        let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        ClipboardGroup {
            id: id.to_owned(),
            name: format!("name-{id}"),
            icon: "i-lets-icons:folder".to_owned(),
            color: None,
            is_hidden: false,
            sort_order,
            created_at: ts,
            updated_at: ts,
        }
    }

    fn ids(groups: &[ClipboardGroup]) -> Vec<&str> {
        groups.iter().map(|group| group.id.as_str()).collect()
    }

    #[tokio::test]
    async fn toggling_pinboards_keeps_the_legacy_column_in_step() {
        let pool = memory_pool().await;
        let ts = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        for (id, order) in [("first", 0), ("second", 1)] {
            insert_group(
                &pool,
                &ClipboardGroup {
                    id: id.to_owned(),
                    name: id.to_owned(),
                    icon: "i-lets-icons:folder".to_owned(),
                    color: None,
                    is_hidden: false,
                    sort_order: order,
                    created_at: ts,
                    updated_at: ts,
                },
            )
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO clipboard_items (id, kind, content, content_hash, platform, created_at, \
             updated_at) VALUES ('item', 'text', 'x', 'x', 'macos', ?, ?)",
        )
        .bind(ts)
        .bind(ts)
        .execute(&pool)
        .await
        .unwrap();
        let legacy = || async {
            sqlx::query_scalar::<_, Option<String>>(
                "SELECT group_id FROM clipboard_items WHERE id = 'item'",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };

        assert!(toggle_item_group(&pool, "item", "first").await.unwrap());
        assert_eq!(legacy().await.as_deref(), Some("first"));

        assert!(toggle_item_group(&pool, "item", "second").await.unwrap());
        assert_eq!(legacy().await.as_deref(), Some("first"));

        assert!(!toggle_item_group(&pool, "item", "first").await.unwrap());
        assert_eq!(legacy().await.as_deref(), Some("second"));

        assert!(!toggle_item_group(&pool, "item", "second").await.unwrap());
        assert_eq!(legacy().await, None);
    }

    #[tokio::test]
    async fn default_pinboard_only_when_there_is_none() {
        let pool = memory_pool().await;

        assert!(insert_default_pinboard_if_none(&pool, "Appunti utili")
            .await
            .unwrap());
        assert!(!insert_default_pinboard_if_none(&pool, "Appunti utili")
            .await
            .unwrap());

        let groups = list_groups(&pool).await.unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "Appunti utili");
        assert_eq!(groups[0].color.as_deref(), Some("#ff9f0a"));
    }

    #[tokio::test]
    async fn insert_and_list_orders_by_sort_order() {
        let pool = memory_pool().await;
        insert_group(&pool, &sample_group("b", 2)).await.unwrap();
        insert_group(&pool, &sample_group("a", 1)).await.unwrap();
        insert_group(&pool, &sample_group("c", 3)).await.unwrap();

        assert_eq!(ids(&list_groups(&pool).await.unwrap()), ["a", "b", "c"]);
    }

    #[tokio::test]
    async fn list_breaks_sort_order_ties_by_created_at() {
        let pool = memory_pool().await;
        let mut first = sample_group("first", 0);
        first.created_at = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let mut second = sample_group("second", 0);
        second.created_at = DateTime::from_timestamp(1_700_000_010, 0).unwrap();
        insert_group(&pool, &second).await.unwrap();
        insert_group(&pool, &first).await.unwrap();

        assert_eq!(ids(&list_groups(&pool).await.unwrap()), ["first", "second"]);
    }

    #[tokio::test]
    async fn update_group_updates_metadata() {
        let pool = memory_pool().await;
        insert_group(&pool, &sample_group("g", 0)).await.unwrap();

        update_group(
            &pool,
            "g",
            "renamed",
            "i-lets-icons:star",
            Some("#ff0000"),
            true,
        )
        .await
        .unwrap();

        let group = list_groups(&pool).await.unwrap().remove(0);
        assert_eq!(group.name, "renamed");
        assert_eq!(group.icon, "i-lets-icons:star");
        assert!(group.is_hidden);
    }

    #[tokio::test]
    async fn update_group_layout_reorders_and_hides_groups() {
        let pool = memory_pool().await;
        insert_group(&pool, &sample_group("a", 0)).await.unwrap();
        insert_group(&pool, &sample_group("b", 1)).await.unwrap();
        insert_group(&pool, &sample_group("c", 2)).await.unwrap();

        update_group_layout(
            &pool,
            &["c".to_owned(), "a".to_owned(), "b".to_owned()],
            &["a".to_owned(), "c".to_owned()],
        )
        .await
        .unwrap();

        let groups = list_groups(&pool).await.unwrap();
        assert_eq!(ids(&groups), ["c", "a", "b"]);
        assert!(!groups[0].is_hidden);
        assert!(!groups[1].is_hidden);
        assert!(groups[2].is_hidden);
    }

    #[tokio::test]
    async fn delete_group_removes_it_and_nulls_item_group_id() {
        let pool = memory_pool().await;
        insert_group(&pool, &sample_group("g", 0)).await.unwrap();

        let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let item = ClipboardItem {
            id: "i".to_owned(),
            kind: ClipboardKind::Text,
            sub_kind: None,
            group_id: Some("g".to_owned()),
            source_app_id: None,
            content: "content".to_owned(),
            content_hash: content_hash(ClipboardKind::Text, "content"),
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
        };
        insert_item(&pool, &item).await.unwrap();

        delete_group(&pool, "g").await.unwrap();

        assert!(list_groups(&pool).await.unwrap().is_empty());
        // ON DELETE SET NULL foreign key: after the pinboard is deleted the item stays, with
        // group_id cleared.
        let item = find_item_by_id(&pool, "i").await.unwrap().unwrap();
        assert_eq!(item.group_id, None);
    }

    #[tokio::test]
    async fn item_can_be_in_several_pinboards() {
        let pool = memory_pool().await;
        insert_group(&pool, &sample_group("work", 0)).await.unwrap();
        insert_group(&pool, &sample_group("code", 1)).await.unwrap();
        find_or_insert_text_item(&pool, "x").await;

        assert!(toggle_item_group(&pool, "x", "work").await.unwrap());
        assert!(toggle_item_group(&pool, "x", "code").await.unwrap());
        let mut groups = item_group_ids(&pool, "x").await.unwrap();
        groups.sort();
        assert_eq!(groups, ["code", "work"]);

        let item = find_item_by_id(&pool, "x").await.unwrap().unwrap();
        let mut listed: Vec<&str> = item.group_ids.as_deref().unwrap().split(',').collect();
        listed.sort_unstable();
        assert_eq!(listed, ["code", "work"]);

        // Toggling again removes; deleting a pinboard cascades its memberships.
        assert!(!toggle_item_group(&pool, "x", "code").await.unwrap());
        delete_group(&pool, "work").await.unwrap();
        assert!(item_group_ids(&pool, "x").await.unwrap().is_empty());

        // Unknown pinboards are ignored.
        add_item_groups(&pool, "x", &["missing".to_owned()])
            .await
            .unwrap();
        assert!(item_group_ids(&pool, "x").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn toggle_fails_for_unknown_item_or_pinboard() {
        let pool = memory_pool().await;
        insert_group(&pool, &sample_group("work", 0)).await.unwrap();
        find_or_insert_text_item(&pool, "x").await;

        assert!(toggle_item_group(&pool, "missing", "work").await.is_err());
        assert!(toggle_item_group(&pool, "x", "missing").await.is_err());
        assert!(item_group_ids(&pool, "x").await.unwrap().is_empty());
    }

    async fn find_or_insert_text_item(pool: &SqlitePool, id: &str) -> ClipboardItem {
        let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let item = ClipboardItem {
            id: id.to_owned(),
            kind: ClipboardKind::Text,
            sub_kind: None,
            group_id: None,
            source_app_id: None,
            content: id.to_owned(),
            content_hash: content_hash(ClipboardKind::Text, id),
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
            platform: Platform::Windows,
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
        };
        insert_item(pool, &item).await.unwrap();
        item
    }
}
