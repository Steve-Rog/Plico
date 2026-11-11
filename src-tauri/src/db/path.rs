use std::path::PathBuf;

use anyhow::Context;
use tauri::AppHandle;

use crate::core::Result;

const DB_FILENAME: &str = "clipboard.db";

pub fn db_path(app: &AppHandle) -> Result<PathBuf> {
    // The database and its two WAL sidecars (-wal/-shm) live in their own db folder.
    // dev/prod are kept apart by core::paths' environment subfolder (dev/ vs prod/), so the file
    // name has no suffix.
    let dir = crate::core::paths::db_dir(app)?;

    std::fs::create_dir_all(&dir).with_context(|| format!("failed to create db dir at {dir:?}"))?;

    Ok(dir.join(DB_FILENAME))
}
