//! App icons on disk: named by the blake3 hash of the PNG bytes, in a single flat folder.
//!
//! Folder: `<app_local_data>/resources/app-icons/<hash>.png`.
//! Identical icons (same bytes) are deduplicated for free: apps sharing an icon binary store it once.
//! `clipboard_apps.icon_file` stores the bare file name `<hash>.png`, without the folder.
//!
//! Unlike clipboard images there is no sharding by hash prefix: the number of icons is bounded by
//! how many different apps the user copied from (tens to a few hundred), so one folder is enough.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use super::blob::{blake3_hex, write_if_absent};
use tauri::AppHandle;

use crate::core::Result;

/// App icon folder name, under `core::paths::resources_dir` (next to `clipboard-images`).
const APP_ICONS_DIR: &str = "app-icons";

#[derive(Clone)]
pub struct AppIconStore {
    root: Arc<RwLock<PathBuf>>,
}

impl AppIconStore {
    pub fn new(app: &AppHandle) -> Result<Self> {
        Ok(Self {
            root: Arc::new(RwLock::new(
                crate::core::paths::resources_dir(app)?.join(APP_ICONS_DIR),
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
        let next = crate::core::paths::resources_dir(app)?.join(APP_ICONS_DIR);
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
        write_if_absent(&self.root().join(&file_name), png_bytes, "app icon")?;
        Ok(file_name)
    }

    /// Path of a stored icon; `None` for a name that is not `<hash>.png` (a crafted backup or a
    /// tampered row), so it never reaches the filesystem.
    pub fn icon_path(&self, file_name: &str) -> Option<PathBuf> {
        if !super::blob::is_hash_png_name(file_name) {
            // `debug`: a tampered database would log this for every row on every list render.
            log::debug!("invalid app icon file name ({} bytes)", file_name.len());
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

    fn temp_store() -> (TempDir, AppIconStore) {
        let dir = TempDir::new();
        let store = AppIconStore::for_test(dir.path().join("app-icons"));
        (dir, store)
    }

    #[test]
    fn stores_flat_under_root_and_is_idempotent() {
        let (_d, store) = temp_store();
        let bytes = b"fake-png-bytes-for-test".to_vec();

        let a = store.store(&bytes).unwrap();
        let b = store.store(&bytes).unwrap();
        assert_eq!(a, b, "same bytes -> same file name");
        assert!(a.ends_with(".png"));

        let path = store.icon_path(&a).unwrap();
        assert!(path.exists());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        // Flat: files sit directly under root, no shard subfolders.
        assert_eq!(path, store.root().join(&a));
    }

    #[test]
    fn icon_path_refuses_names_the_store_never_writes() {
        let (_d, store) = temp_store();
        for bad in crate::clipboard::blob::INVALID_PNG_NAMES {
            assert_eq!(store.icon_path(bad), None, "{bad:?}");
        }
        assert!(store.icon_path("ABCDEF01.png").is_some());
    }

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("plico-appicon-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }
}
