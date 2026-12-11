//! Cleaning the resource cache: deletes files in the resource folders that no history item or
//! resource index refers to.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::StorageUsage;
use crate::clipboard::{AppIconStore, FileIconStore, ImageStore};
use crate::core::fs::PinnedDir;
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
    let data_root = crate::core::paths::app_data_dir(app)?;
    let image_store = app.state::<ImageStore>();
    let folders: Vec<(PathBuf, HashSet<String>)> = vec![
        (image_store.origin_dir(), image_files.clone()),
        (image_store.thumbnails_dir(), image_files),
        (app.state::<AppIconStore>().dir(), app_icon_files),
        (app.state::<FileIconStore>().dir(), file_icon_files),
    ];

    let sweep_root = data_root.clone();
    let mut removed = super::blocking(move || {
        let mut removed = CleanCacheStats::default();
        for (folder, referenced) in &folders {
            clean_unreferenced_files(&sweep_root, folder, referenced, &mut removed)?;
        }
        Ok(removed)
    })
    .await?;

    let (files, bytes) = crate::clipboard::file_thumbnail::sweep(
        pool,
        &image_store,
        data_root,
        std::time::Duration::ZERO,
    )
    .await?;
    removed.files += files as u64;
    removed.bytes += bytes;

    Ok(CleanCacheResult {
        removed_files: removed.files,
        removed_bytes: removed.bytes,
        storage_usage: super::storage_usage(app).await?,
    })
}

/// Deletes, at any depth under `folder`, the files whose name is not in `referenced`, then the
/// folders left empty (`folder` included).
///
/// `folder` must be a real folder under the data root `data_root`, with no link or junction on the
/// way ([`PinnedDir`]), or it is skipped with a log line; links found inside are left alone and
/// never entered, so an elevated Plico never deletes files outside the data folder.
fn clean_unreferenced_files(
    data_root: &Path,
    folder: &Path,
    referenced: &HashSet<String>,
    removed: &mut CleanCacheStats,
) -> Result<()> {
    let dir = match PinnedDir::open(data_root, folder) {
        Ok(Some(dir)) => dir,
        Ok(None) => return Ok(()),
        Err(err) => {
            log::warn!("cache clean skipped a folder: {err}");
            return Ok(());
        }
    };

    clean_dir(&dir, referenced, removed)?;
    dir.remove_if_empty();

    Ok(())
}

/// [`clean_unreferenced_files`] for one open folder: its files, then its subfolders in turn.
fn clean_dir(
    dir: &PinnedDir,
    referenced: &HashSet<String>,
    removed: &mut CleanCacheStats,
) -> Result<()> {
    let root = dir.path();
    for entry in
        fs::read_dir(root).with_context(|| format!("failed to read directory at {root:?}"))?
    {
        let entry = entry.with_context(|| format!("failed to read entry under {root:?}"))?;
        let path = root.join(entry.file_name());
        // `DirEntry::file_type` does not follow symbolic links (nor junctions on Windows).
        let file_type = entry
            .file_type()
            .with_context(|| format!("failed to inspect {path:?}"))?;

        if file_type.is_dir() {
            let child = match dir.child(&entry.file_name()) {
                Ok(Some(child)) => child,
                Ok(None) => continue,
                Err(err) => {
                    log::warn!("cache clean skipped a folder: {err}");
                    continue;
                }
            };
            clean_dir(&child, referenced, removed)?;
            drop(child);
            dir.remove_empty_dir(&entry.file_name());
            continue;
        }
        if !file_type.is_file() {
            log::warn!("cache clean: skipped {path:?}, a link or special file");
            continue;
        }

        let metadata = entry
            .metadata()
            .with_context(|| format!("failed to read metadata at {path:?}"))?;
        remove_unreferenced_file(dir, &entry.file_name(), metadata.len(), referenced, removed)?;
    }

    Ok(())
}

/// Deletes the file `name` of `dir` when it is not in the referenced set and adds up the count
/// and bytes.
fn remove_unreferenced_file(
    dir: &PinnedDir,
    name: &OsStr,
    file_bytes: u64,
    referenced: &HashSet<String>,
    removed: &mut CleanCacheStats,
) -> Result<()> {
    let Some(file_name) = name.to_str() else {
        return Ok(());
    };
    if referenced.contains(file_name) {
        return Ok(());
    }

    let path = dir.path().join(name);
    if !dir
        .remove_file(name)
        .with_context(|| format!("failed to remove cache file {path:?}"))?
    {
        return Ok(());
    }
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

        clean_unreferenced_files(temp.path(), &root, &referenced, &mut removed).unwrap();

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

        clean_unreferenced_files(temp.path(), &root, &HashSet::new(), &mut removed).unwrap();

        assert_eq!(removed.files, 1);
        assert!(!shard.exists());
        assert!(!root.exists());
    }

    /// A junction inside the folder or as the folder itself is skipped: neither deletes what it
    /// points at.
    #[test]
    fn links_are_never_followed() {
        let temp = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("victim.dll"), b"x").unwrap();
        let root = temp.path().join("app-icons");
        fs::create_dir_all(&root).unwrap();
        crate::core::fs::link_dir(outside.path(), &root.join("ab"));
        let mut removed = CleanCacheStats::default();

        clean_unreferenced_files(temp.path(), &root, &HashSet::new(), &mut removed).unwrap();
        assert_eq!(removed.files, 0);

        let linked = temp.path().join("file-icons");
        crate::core::fs::link_dir(outside.path(), &linked);
        clean_unreferenced_files(temp.path(), &linked, &HashSet::new(), &mut removed).unwrap();
        assert_eq!(removed.files, 0);
        assert!(outside.path().join("victim.dll").exists());
    }
}
