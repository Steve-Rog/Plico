//! Data folder services behind the Preferences storage commands: usage, moving the data folder,
//! cleaning the resource cache. `commands::storage` only forwards here.

mod cache_clean;
mod relocate;
mod usage;

pub use cache_clean::{clean_resource_cache, CleanCacheResult};
pub use relocate::{change_location, ChangeStorageLocationResult};
pub use usage::{storage_usage, StorageUsage};

use crate::core::{AppError, Result};

/// Runs blocking file-system work (walks over tens of thousands of files, folder copies) off the
/// async runtime.
async fn blocking<T, F>(work: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| {
            log::error!("storage task did not finish: {err}");
            AppError::clipboard(err)
        })?
}
