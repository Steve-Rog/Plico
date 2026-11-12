//! File-type icons on disk: named by the blake3 hash of the PNG bytes, in a single flat folder.
//!
//! Folder: `<app_local_data>/resources/file-icons/<hash>.png`.
//! Kept apart from `app-icons/` so app icons and file icons do not get mixed up.
//! `file_type_icons.icon_file` stores the bare file name `<hash>.png`, without the folder.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use super::blob::{blake3_hex, write_if_absent};
use tauri::AppHandle;

use crate::core::Result;

const FILE_ICONS_DIR: &str = "file-icons";

#[derive(Clone)]
pub struct FileIconStore {
    root: Arc<RwLock<PathBuf>>,
}

impl FileIconStore {
    pub fn new(app: &AppHandle) -> Result<Self> {
        Ok(Self {
            root: Arc::new(RwLock::new(
                crate::core::paths::resources_dir(app)?.join(FILE_ICONS_DIR),
            )),
        })
    }

    /// Rebinds to the current data root; called by the storage commands after the data dir moves.
    pub fn rebase(&self, app: &AppHandle) -> Result<()> {
        let next = crate::core::paths::resources_dir(app)?.join(FILE_ICONS_DIR);
        *self
            .root
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = next;
        Ok(())
    }

    /// Writes PNG bytes and returns the stored file name `<hash>.png`. Skips existing files.
    pub fn store(&self, png_bytes: &[u8]) -> Result<String> {
        let digest = blake3_hex(png_bytes);
        let file_name = format!("{digest}.png");
        write_if_absent(&self.root().join(&file_name), png_bytes, "file icon")?;
        Ok(file_name)
    }

    pub fn icon_path(&self, file_name: &str) -> PathBuf {
        self.root().join(file_name)
    }

    fn root(&self) -> PathBuf {
        self.root
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}
