//! Size of the data folder, split into the parts the Preferences sidebar shows.

use std::fs;
use std::path::Path;

use anyhow::Context;
use serde::Serialize;
use tauri::AppHandle;

use crate::core::fs::dir_size;
use crate::core::Result;

/// Local storage usage shown in the Preferences sidebar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageUsage {
    pub total_bytes: u64,
    pub database_bytes: u64,
    pub resources_bytes: u64,
    pub settings_bytes: u64,
}

/// Total recursive size of the current data folder, split into the usual parts for the sidebar.
pub async fn storage_usage(app: &AppHandle) -> Result<StorageUsage> {
    let data_dir = crate::core::paths::app_data_dir(app)?;
    let resources_dir = crate::core::paths::resources_dir(app)?;
    let db_path = crate::db::db_path(app)?;
    let settings_path = crate::core::paths::config_dir(app)?.join("settings.json");

    super::blocking(move || {
        Ok(StorageUsage {
            total_bytes: dir_size(&data_dir)?,
            database_bytes: database_bytes(&db_path)?,
            resources_bytes: dir_size(&resources_dir)?,
            settings_bytes: file_size(&settings_path)?,
        })
    })
    .await
}

/// Sums the SQLite main file and its WAL / SHM sidecars, the real database size.
fn database_bytes(db_path: &Path) -> Result<u64> {
    let mut total = file_size(db_path)?;

    for suffix in ["-wal", "-shm"] {
        total += file_size(Path::new(&format!("{}{}", db_path.display(), suffix)))?;
    }

    Ok(total)
}

/// A missing file counts as 0, so the first launch shows no error.
fn file_size(path: &Path) -> Result<u64> {
    if !path.exists() {
        return Ok(0);
    }

    Ok(fs::metadata(path)
        .with_context(|| format!("failed to read metadata at {path:?}"))?
        .len())
}
