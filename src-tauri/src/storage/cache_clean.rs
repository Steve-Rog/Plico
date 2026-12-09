//! Cleaning the resource cache: deletes files in the resource folders that no history item or
//! resource index refers to.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::StorageUsage;
use crate::clipboard::{AppIconStore, FileIconStore, ImageStore};
use crate::core::fs::remove_dir_if_empty;
use crate::core::Result;

/// Result of cleaning the resource cache, shown by the frontend, which refreshes the sidebar usage.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanCacheResult {
    pub removed_files: u64,
    pub removed_bytes: u64,
    pub storage_usage: StorageUsage,
}

#[derive(Default)]
struct CleanCacheStats {
    files: u64,
    bytes: u64,
}

/// Deletes the image originals / thumbnails, file thumbnails, app icons and file-type icons that
/// nothing in the database refers to any more.
pub async fn clean_resource_cache(app: &AppHandle, pool: &SqlitePool) -> Result<CleanCacheResult> {
    let image_files = crate::db::items::image_file_names(pool).await?;
    let app_icon_files = crate::db::apps::icon_file_names(pool).await?;
    let file_icon_files = crate::db::file_icons::icon_file_names(pool).await?;
    let image_store = app.state::<ImageStore>();
    let folders: Vec<(PathBuf, HashSet<String>)> = vec![
        (image_store.origin_dir(), image_files.clone()),
        (image_store.thumbnails_dir(), image_files),
        (app.state::<AppIconStore>().dir(), app_icon_files),
        (app.state::<FileIconStore>().dir(), file_icon_files),
    ];

    let mut removed = super::blocking(move || {
        let mut removed = CleanCacheStats::default();
        for (root, referenced) in &folders {
            clean_unreferenced_files(root, referenced, &mut removed)?;
        }
        Ok(removed)
    })
    .await?;

    let (files, bytes) =
        crate::clipboard::file_thumbnail::sweep(pool, &image_store, std::time::Duration::ZERO)
            .await?;
    removed.files += files as u64;
    removed.bytes += bytes;

    Ok(CleanCacheResult {
        removed_files: removed.files,
        removed_bytes: removed.bytes,
        storage_usage: super::storage_usage(app).await?,
    })
}

/// Deletes, at any depth under `root`, the files whose name is not in `referenced`, then the
/// folders left empty (`root` included).
fn clean_unreferenced_files(
    root: &Path,
    referenced: &HashSet<String>,
    removed: &mut CleanCacheStats,
) -> Result<()> {
    if !root.exists() {
        return Ok(());
    }

    for entry in
        fs::read_dir(root).with_context(|| format!("failed to read directory at {root:?}"))?
    {
        let entry = entry.with_context(|| format!("failed to read entry under {root:?}"))?;
        let path = entry.path();
        let metadata = entry
            .metadata()
            .with_context(|| format!("failed to read metadata at {path:?}"))?;

        if metadata.is_dir() {
            clean_unreferenced_files(&path, referenced, removed)?;
            remove_dir_if_empty(&path);
            continue;
        }

        remove_unreferenced_file(&path, metadata.len(), referenced, removed)?;
    }

    remove_dir_if_empty(root);

    Ok(())
}

/// Deletes a file whose name is not in the referenced set and adds up the count and bytes.
fn remove_unreferenced_file(
    path: &Path,
    file_bytes: u64,
    referenced: &HashSet<String>,
    removed: &mut CleanCacheStats,
) -> Result<()> {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return Ok(());
    };
    if referenced.contains(file_name) {
        return Ok(());
    }

    fs::remove_file(path).with_context(|| format!("failed to remove cache file {path:?}"))?;
    removed.files += 1;
    removed.bytes += file_bytes;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn flat_folder_keeps_only_referenced_files() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("app-icons");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("keep.png"), b"keep").unwrap();
        fs::write(root.join("drop.png"), b"drop-this").unwrap();

        let referenced = HashSet::from(["keep.png".to_string()]);
        let mut removed = CleanCacheStats::default();

        clean_unreferenced_files(&root, &referenced, &mut removed).unwrap();

        assert!(root.join("keep.png").exists());
        assert!(!root.join("drop.png").exists());
        assert_eq!(removed.files, 1);
        assert_eq!(removed.bytes, 9);
    }

    #[test]
    fn sharded_folder_loses_its_empty_shards() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("clipboard-images").join("origin");
        let shard = root.join("ab");
        fs::create_dir_all(&shard).unwrap();
        fs::write(shard.join("abandoned.png"), b"x").unwrap();

        let mut removed = CleanCacheStats::default();

        clean_unreferenced_files(&root, &HashSet::new(), &mut removed).unwrap();

        assert_eq!(removed.files, 1);
        assert!(!shard.exists());
        assert!(!root.exists());
    }
}
