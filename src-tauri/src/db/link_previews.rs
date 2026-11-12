//! Repository of `link_previews` (migration 0004): one row per copied link URL.

use anyhow::Context;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;

use crate::core::Result;
use crate::db::models::LinkPreviewRow;

/// Key of a link: blake3 of the trimmed URL, hex.
pub fn url_hash(url: &str) -> String {
    blake3::hash(url.trim().as_bytes()).to_hex().to_string()
}

pub async fn find_preview(pool: &SqlitePool, url_hash: &str) -> Result<Option<LinkPreviewRow>> {
    let row = sqlx::query_as::<_, LinkPreviewRow>(
        "SELECT url_hash, url, status, title, description, site_name, image_file, icon_file, \
         fetched_at, created_at, updated_at FROM link_previews WHERE url_hash = ?",
    )
    .bind(url_hash)
    .fetch_optional(pool)
    .await
    .context("failed to read link preview")?;
    Ok(row)
}

/// Fields of a successful fetch.
pub struct NewPreview<'a> {
    pub url: &'a str,
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub image_file: Option<String>,
    pub icon_file: Option<String>,
}

/// Saves a successful preview, replacing an earlier row for the same URL.
pub async fn save_preview(
    pool: &SqlitePool,
    preview: &NewPreview<'_>,
    now: DateTime<Utc>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO link_previews (url_hash, url, status, title, description, site_name, image_file, \
         icon_file, fetched_at, created_at, updated_at) VALUES (?, ?, 'ok', ?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(url_hash) DO UPDATE SET status = 'ok', title = excluded.title, \
         description = excluded.description, site_name = excluded.site_name, \
         image_file = excluded.image_file, icon_file = excluded.icon_file, \
         fetched_at = excluded.fetched_at, updated_at = excluded.updated_at",
    )
    .bind(url_hash(preview.url))
    .bind(preview.url.trim())
    .bind(&preview.title)
    .bind(&preview.description)
    .bind(&preview.site_name)
    .bind(&preview.image_file)
    .bind(&preview.icon_file)
    .bind(now)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await
    .context("failed to save link preview")?;
    Ok(())
}

/// Remembers that a URL could not be previewed, so it is not retried before the cool-down. An
/// earlier successful preview is kept.
pub async fn mark_failed(pool: &SqlitePool, url: &str, now: DateTime<Utc>) -> Result<()> {
    sqlx::query(
        "INSERT INTO link_previews (url_hash, url, status, fetched_at, created_at, updated_at) \
         VALUES (?, ?, 'failed', ?, ?, ?) \
         ON CONFLICT(url_hash) DO UPDATE SET fetched_at = excluded.fetched_at, \
         updated_at = excluded.updated_at WHERE link_previews.status = 'failed'",
    )
    .bind(url_hash(url))
    .bind(url.trim())
    .bind(now)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await
    .context("failed to record link preview failure")?;
    Ok(())
}

/// Deletes previews whose URL is no longer in the history and returns their files.
pub async fn delete_unused(pool: &SqlitePool) -> Result<Vec<String>> {
    let rows: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "DELETE FROM link_previews WHERE url NOT IN \
         (SELECT trim(content) FROM clipboard_items WHERE kind = 'text' AND sub_kind = 'url') \
         RETURNING image_file, icon_file",
    )
    .fetch_all(pool)
    .await
    .context("failed to delete unused link previews")?;

    Ok(rows
        .into_iter()
        .flat_map(|(image, icon)| [image, icon])
        .flatten()
        .collect())
}

/// Deletes the preview of one URL when no link item in the history still has it, and returns its
/// files. Used when a deleted link item is committed, so its preview does not wait for the next
/// startup sweep.
pub async fn delete_if_unused(pool: &SqlitePool, url: &str) -> Result<Vec<String>> {
    let url = url.trim();
    let rows: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "DELETE FROM link_previews WHERE url_hash = ? AND NOT EXISTS \
         (SELECT 1 FROM clipboard_items WHERE kind = 'text' AND sub_kind = 'url' \
          AND trim(content) = ?) \
         RETURNING image_file, icon_file",
    )
    .bind(url_hash(url))
    .bind(url)
    .fetch_all(pool)
    .await
    .context("failed to delete link preview")?;

    Ok(rows
        .into_iter()
        .flat_map(|(image, icon)| [image, icon])
        .flatten()
        .collect())
}

/// Every preview file still referenced by a row.
pub async fn referenced_files(pool: &SqlitePool) -> Result<std::collections::HashSet<String>> {
    let rows: Vec<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT image_file, icon_file FROM link_previews")
            .fetch_all(pool)
            .await
            .context("failed to list link preview files")?;
    Ok(rows
        .into_iter()
        .flat_map(|(image, icon)| [image, icon])
        .flatten()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_support::memory_pool;

    async fn insert_url_item(pool: &SqlitePool, url: &str) {
        sqlx::query(
            "INSERT INTO clipboard_items (id, kind, sub_kind, content, content_hash, platform, \
             created_at, updated_at) VALUES (?, 'text', 'url', ?, ?, 'macos', ?, ?)",
        )
        .bind(url)
        .bind(url)
        .bind(url)
        .bind(Utc::now())
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
    }

    fn preview(url: &str) -> NewPreview<'_> {
        NewPreview {
            url,
            title: Some("Title".to_owned()),
            description: None,
            site_name: Some("Site".to_owned()),
            image_file: Some(format!("{}.jpg", url_hash(url))),
            icon_file: None,
        }
    }

    #[tokio::test]
    async fn saved_preview_is_found_and_a_failure_does_not_erase_it() {
        let pool = memory_pool().await;
        let url = "https://example.com/a";

        save_preview(&pool, &preview(url), Utc::now())
            .await
            .unwrap();
        mark_failed(&pool, url, Utc::now()).await.unwrap();

        let row = find_preview(&pool, &url_hash(url)).await.unwrap().unwrap();
        assert_eq!(row.status, "ok");
        assert_eq!(row.title.as_deref(), Some("Title"));
    }

    #[tokio::test]
    async fn failure_then_success_becomes_ok() {
        let pool = memory_pool().await;
        let url = " https://example.com/b ";

        mark_failed(&pool, url, Utc::now()).await.unwrap();
        assert_eq!(
            find_preview(&pool, &url_hash(url))
                .await
                .unwrap()
                .unwrap()
                .status,
            "failed"
        );

        save_preview(&pool, &preview(url), Utc::now())
            .await
            .unwrap();
        let row = find_preview(&pool, &url_hash("https://example.com/b"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.status, "ok");
        assert_eq!(row.url, "https://example.com/b");
    }

    #[tokio::test]
    async fn previews_of_links_no_longer_in_history_are_removed_with_their_files() {
        let pool = memory_pool().await;
        insert_url_item(&pool, "https://kept.example.com/").await;
        save_preview(&pool, &preview("https://kept.example.com/"), Utc::now())
            .await
            .unwrap();
        save_preview(&pool, &preview("https://gone.example.com/"), Utc::now())
            .await
            .unwrap();

        let files = delete_unused(&pool).await.unwrap();

        assert_eq!(
            files,
            [format!("{}.jpg", url_hash("https://gone.example.com/"))]
        );
        assert!(find_preview(&pool, &url_hash("https://kept.example.com/"))
            .await
            .unwrap()
            .is_some());
        assert_eq!(referenced_files(&pool).await.unwrap().len(), 1);
    }
    #[tokio::test]
    async fn a_deleted_link_drops_its_preview_only_when_no_item_has_it() {
        let pool = memory_pool().await;
        insert_url_item(&pool, "https://kept.example.com/").await;
        save_preview(&pool, &preview("https://kept.example.com/"), Utc::now())
            .await
            .unwrap();
        save_preview(&pool, &preview("https://gone.example.com/"), Utc::now())
            .await
            .unwrap();

        assert!(delete_if_unused(&pool, " https://kept.example.com/ ")
            .await
            .unwrap()
            .is_empty());
        let files = delete_if_unused(&pool, "https://gone.example.com/")
            .await
            .unwrap();

        assert_eq!(
            files,
            [format!("{}.jpg", url_hash("https://gone.example.com/"))]
        );
        assert!(find_preview(&pool, &url_hash("https://gone.example.com/"))
            .await
            .unwrap()
            .is_none());
        assert!(find_preview(&pool, &url_hash("https://kept.example.com/"))
            .await
            .unwrap()
            .is_some());
    }
}
