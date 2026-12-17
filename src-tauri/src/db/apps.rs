//! Source-app repository: deduplicated by macOS bundle id / Windows exe path as primary key.
//! Writing the same id again keeps created_at and refreshes name / icon_file / updated_at,
//! so a renamed app or a new icon needs no new row and `clipboard_items.source_app_id` follows.

use std::collections::HashSet;

use anyhow::Context;
use chrono::Utc;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::core::Result;
use crate::db::models::ClipboardApp;
#[cfg(any(target_os = "windows", test))]
use crate::db::pinboard_rules::app_match_key;

const SELECT_APP: &str = "SELECT id, name, icon_file, platform, created_at, updated_at \
     FROM clipboard_apps";

/// Finds one record by id.
#[cfg(test)]
async fn find_app_by_id(pool: &SqlitePool, id: &str) -> Result<Option<ClipboardApp>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_APP);
    qb.push(" WHERE id = ").push_bind(id.to_owned());
    let row = qb
        .build_query_as::<ClipboardApp>()
        .fetch_optional(pool)
        .await
        .context("failed to find clipboard app by id")?;
    Ok(row)
}

/// Apps that are the source of at least one history item, most recently used first.
/// Feeds the app filter in the search bar, which filters by name: apps with the same name (the
/// versions of a packaged app) select the same cards, so only the most recent one is listed.
pub async fn list_apps_with_items(pool: &SqlitePool) -> Result<Vec<ClipboardApp>> {
    let rows = sqlx::query_as::<_, ClipboardApp>(
        "SELECT apps.id, apps.name, apps.icon_file, apps.platform, apps.created_at, apps.updated_at \
         FROM clipboard_apps AS apps \
         JOIN (SELECT source_app_id, MAX(updated_at) AS last_used FROM clipboard_items \
               WHERE source_app_id IS NOT NULL GROUP BY source_app_id) AS used \
           ON used.source_app_id = apps.id \
         ORDER BY used.last_used DESC, apps.name COLLATE NOCASE ASC",
    )
    .fetch_all(pool)
    .await
    .context("failed to list apps with history items")?;

    let mut names = HashSet::new();
    Ok(rows
        .into_iter()
        .filter(|app| names.insert(app.name.clone()))
        .collect())
}

/// Lists every known app (caught while watching, added by hand or excluded by default).
/// Sorted by name, case-insensitive, so the frontend's filter picker has a stable order.
pub async fn list_all_apps(pool: &SqlitePool) -> Result<Vec<ClipboardApp>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(SELECT_APP);
    qb.push(" ORDER BY name COLLATE NOCASE ASC, id ASC");
    let rows = qb
        .build_query_as::<ClipboardApp>()
        .fetch_all(pool)
        .await
        .context("failed to list all clipboard apps")?;
    Ok(rows)
}

/// Deletes source apps no history item refers to and returns the deleted ids.
pub async fn delete_unreferenced_apps(pool: &SqlitePool, ids: &[String]) -> Result<Vec<String>> {
    let mut deleted = Vec::new();

    for id in ids {
        let result = sqlx::query(
            "DELETE FROM clipboard_apps \
             WHERE id = ? \
               AND NOT EXISTS (SELECT 1 FROM clipboard_items WHERE source_app_id = ? LIMIT 1)",
        )
        .bind(id)
        .bind(id)
        .execute(pool)
        .await
        .context("failed to delete unreferenced clipboard app")?;

        if result.rows_affected() > 0 {
            deleted.push(id.clone());
        }
    }

    Ok(deleted)
}

/// upsert: an existing id only refreshes name / icon_file / updated_at; a new one is inserted.
/// One statement, so two copies of a new app at the same time cannot both insert it. Not
/// `INSERT OR REPLACE`, which would reset created_at and could trigger foreign-key cascades.
pub async fn upsert_app(pool: &SqlitePool, app: &ClipboardApp) -> Result<()> {
    sqlx::query(
        "INSERT INTO clipboard_apps (id, name, icon_file, platform, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?) \
         ON CONFLICT(id) DO UPDATE SET \
           name = excluded.name, icon_file = excluded.icon_file, updated_at = ?",
    )
    .bind(app.id.as_str())
    .bind(app.name.as_str())
    .bind(app.icon_file.as_deref())
    .bind(app.platform)
    .bind(app.created_at)
    .bind(app.updated_at)
    .bind(Utc::now())
    .execute(pool)
    .await
    .context("failed to upsert clipboard app")?;
    Ok(())
}

/// Gives the name and the icon of `app` to every stored row of the same app, older versions of a
/// packaged app included. Without an icon the rows keep theirs. `updated_at` stays: it tells which
/// version was used last.
#[cfg(any(target_os = "windows", test))]
pub async fn refresh_same_app(pool: &SqlitePool, app: &ClipboardApp) -> Result<()> {
    let key = app_match_key(app.platform, &app.id);
    let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM clipboard_apps WHERE platform = ?")
        .bind(app.platform)
        .fetch_all(pool)
        .await
        .context("failed to list clipboard app ids")?;

    for id in ids {
        if app_match_key(app.platform, &id) != key {
            continue;
        }
        sqlx::query(
            "UPDATE clipboard_apps SET name = ?, icon_file = COALESCE(?, icon_file) WHERE id = ?",
        )
        .bind(app.name.as_str())
        .bind(app.icon_file.as_deref())
        .bind(id)
        .execute(pool)
        .await
        .context("failed to refresh the versions of a clipboard app")?;
    }

    Ok(())
}

/// Icon file names still used by source apps, for the resource cache clean.
pub async fn icon_file_names(pool: &SqlitePool) -> Result<HashSet<String>> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT icon_file FROM clipboard_apps WHERE icon_file IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .context("failed to query referenced app icon files")?;

    Ok(names.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::Platform;
    use crate::db::test_support::memory_pool;
    use chrono::DateTime;

    fn sample_app(id: &str) -> ClipboardApp {
        let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        ClipboardApp {
            id: id.to_owned(),
            name: format!("name-{id}"),
            icon_file: Some(format!("{id}.png")),
            platform: Platform::Macos,
            created_at: ts,
            updated_at: ts,
        }
    }

    #[tokio::test]
    async fn apps_with_items_lists_only_sources_newest_first() {
        let pool = memory_pool().await;
        for id in ["old", "new", "unused"] {
            upsert_app(&pool, &sample_app(id)).await.unwrap();
        }
        for (item, app, ts) in [("a", "old", 1_700_000_000), ("b", "new", 1_700_000_500)] {
            sqlx::query(
                "INSERT INTO clipboard_items (id, kind, content, content_hash, source_app_id, \
                 platform, created_at, updated_at) VALUES (?, 'text', ?, ?, ?, 'macos', ?, ?)",
            )
            .bind(item)
            .bind(item)
            .bind(item)
            .bind(app)
            .bind(DateTime::from_timestamp(ts, 0).unwrap())
            .bind(DateTime::from_timestamp(ts, 0).unwrap())
            .execute(&pool)
            .await
            .unwrap();
        }

        let apps = list_apps_with_items(&pool).await.unwrap();
        let ids: Vec<_> = apps.iter().map(|app| app.id.as_str()).collect();
        assert_eq!(ids, ["new", "old"]);

        // Two versions of one app have the same name: the one used last stands for both.
        sqlx::query("UPDATE clipboard_apps SET name = 'Teams'")
            .execute(&pool)
            .await
            .unwrap();
        let apps = list_apps_with_items(&pool).await.unwrap();
        let ids: Vec<_> = apps.iter().map(|app| app.id.as_str()).collect();
        assert_eq!(ids, ["new"]);
    }

    #[tokio::test]
    async fn a_new_version_renames_the_rows_of_the_older_ones() {
        let pool = memory_pool().await;
        let row = |id: &str, name: &str, icon: Option<&str>| ClipboardApp {
            name: name.to_owned(),
            icon_file: icon.map(str::to_owned),
            platform: Platform::Windows,
            ..sample_app(id)
        };
        let old = r"C:\Program Files\WindowsApps\Teams_1.0.0.0_x64__8wekyb3d8bbwe\teams.exe";
        let new = r"C:\Program Files\WindowsApps\Teams_2.0.0.0_x64__8wekyb3d8bbwe\teams.exe";
        let other = r"C:\Tools\teams.exe";
        for id in [old, other] {
            upsert_app(&pool, &row(id, "teams", Some("old.png")))
                .await
                .unwrap();
        }
        let before = find_app_by_id(&pool, old).await.unwrap().unwrap();

        refresh_same_app(&pool, &row(new, "Microsoft Teams", Some("new.png")))
            .await
            .unwrap();
        let after = find_app_by_id(&pool, old).await.unwrap().unwrap();
        assert_eq!(after.name, "Microsoft Teams");
        assert_eq!(after.icon_file.as_deref(), Some("new.png"));
        assert_eq!(after.updated_at, before.updated_at);
        let untouched = find_app_by_id(&pool, other).await.unwrap().unwrap();
        assert_eq!(untouched.name, "teams");
        // Only rows that exist are refreshed: a running app is not stored for being seen.
        assert!(find_app_by_id(&pool, new).await.unwrap().is_none());

        refresh_same_app(&pool, &row(new, "Teams", None))
            .await
            .unwrap();
        let after = find_app_by_id(&pool, old).await.unwrap().unwrap();
        assert_eq!(after.name, "Teams");
        assert_eq!(after.icon_file.as_deref(), Some("new.png"));
    }

    #[tokio::test]
    async fn insert_then_find_roundtrip() {
        let pool = memory_pool().await;
        let app = sample_app("com.example.foo");
        upsert_app(&pool, &app).await.unwrap();

        let got = find_app_by_id(&pool, &app.id).await.unwrap().unwrap();
        assert_eq!(got.id, app.id);
        assert_eq!(got.name, "name-com.example.foo");
        assert_eq!(got.icon_file.as_deref(), Some("com.example.foo.png"));
    }

    #[tokio::test]
    async fn two_copies_of_a_new_app_at_once_both_keep_their_source() {
        let pool = memory_pool().await;
        let app = sample_app("com.example.new");

        let (first, second) = tokio::join!(upsert_app(&pool, &app), upsert_app(&pool, &app));

        assert!(first.is_ok(), "{first:?}");
        assert!(second.is_ok(), "{second:?}");
    }

    #[tokio::test]
    async fn upsert_refreshes_name_and_icon_but_keeps_created_at() {
        let pool = memory_pool().await;
        let mut app = sample_app("com.example.bar");
        upsert_app(&pool, &app).await.unwrap();
        let first = find_app_by_id(&pool, &app.id).await.unwrap().unwrap();

        // Same id again: renamed, new icon.
        app.name = "renamed".to_owned();
        app.icon_file = Some("other.png".to_owned());
        upsert_app(&pool, &app).await.unwrap();

        let after = find_app_by_id(&pool, &app.id).await.unwrap().unwrap();
        assert_eq!(after.name, "renamed");
        assert_eq!(after.icon_file.as_deref(), Some("other.png"));
        // created_at unchanged; updated_at refreshed (>= the old value, against clock jitter).
        assert_eq!(after.created_at, first.created_at);
        assert!(after.updated_at >= first.updated_at);
    }

    #[tokio::test]
    async fn find_missing_returns_none() {
        let pool = memory_pool().await;
        assert!(find_app_by_id(&pool, "nope").await.unwrap().is_none());
    }
}
