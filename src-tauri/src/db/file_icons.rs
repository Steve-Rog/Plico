//! file_type_icons table: icons cached per file type, so system icons are not extracted again.
//!
//! The cache_key rules are in `clipboard::icon::get_icon_cache_key`.

use chrono::Utc;
use sqlx::SqlitePool;

use super::models::Platform;
use crate::core::Result;

/// The icon file name of a cache_key.
pub async fn get_icon(
    pool: &SqlitePool,
    cache_key: &str,
    platform: Platform,
) -> Result<Option<String>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT icon_file FROM file_type_icons WHERE cache_key = ? AND platform = ?",
    )
    .bind(cache_key)
    .bind(platform)
    .fetch_optional(pool)
    .await
    .map_err(|e| {
        log::error!("query file_type_icons failed: {e}");
        anyhow::anyhow!("{e}")
    })?;
    Ok(row.map(|r| r.0))
}

/// upsert: inserts or updates an icon row.
pub async fn upsert_icon(
    pool: &SqlitePool,
    cache_key: &str,
    platform: Platform,
    icon_file: &str,
) -> Result<()> {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO file_type_icons (cache_key, platform, icon_file, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (cache_key, platform) DO UPDATE SET
             icon_file = excluded.icon_file,
             updated_at = excluded.updated_at",
    )
    .bind(cache_key)
    .bind(platform)
    .bind(icon_file)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await
    .map_err(|e| {
        log::error!("upsert file_type_icons failed: {e}");
        anyhow::anyhow!("{e}")
    })?;
    Ok(())
}

/// Icon file names still used by the file-type icon index, for the resource cache clean.
pub async fn icon_file_names(pool: &SqlitePool) -> Result<std::collections::HashSet<String>> {
    let names: Vec<String> = sqlx::query_scalar("SELECT DISTINCT icon_file FROM file_type_icons")
        .fetch_all(pool)
        .await
        .map_err(|e| anyhow::anyhow!("failed to query referenced file icon files: {e}"))?;

    Ok(names.into_iter().collect())
}
