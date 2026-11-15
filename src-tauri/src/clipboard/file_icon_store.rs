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

    #[cfg(test)]
    pub(crate) fn for_test(root: PathBuf) -> Self {
        Self {
            root: Arc::new(RwLock::new(root)),
        }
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

    /// Path of a stored icon; `None` for a name that is not `<hash>.png` (a crafted backup or a
    /// tampered row), so it never reaches the filesystem.
    pub fn icon_path(&self, file_name: &str) -> Option<PathBuf> {
        if !super::blob::is_hash_png_name(file_name) {
            // `debug`: a tampered database would log this for every row on every list render.
            log::debug!("invalid file icon file name ({} bytes)", file_name.len());
            return None;
        }

        Some(self.root().join(file_name))
    }

    fn root(&self) -> PathBuf {
        self.root
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_path_refuses_names_the_store_never_writes() {
        let store = FileIconStore::for_test(std::env::temp_dir().join("plico-file-icons-test"));
        for bad in crate::clipboard::blob::INVALID_PNG_NAMES {
            assert_eq!(store.icon_path(bad), None, "{bad:?}");
        }
        let name = format!("{}.png", super::super::blob::blake3_hex(b"icon"));
        assert_eq!(
            store.icon_path(&name),
            Some(
                std::env::temp_dir()
                    .join("plico-file-icons-test")
                    .join(&name)
            )
        );
    }
}
