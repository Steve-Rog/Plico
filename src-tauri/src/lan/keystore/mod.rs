#[cfg(target_os = "macos")]
pub(super) mod macos;
#[cfg(test)]
pub(super) mod memory;
#[cfg(target_os = "windows")]
pub(super) mod windows;

use anyhow::Result;
use zeroize::Zeroizing;

/// Storage for the private installation key, independent of the configured data folder.
pub(super) trait KeyStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>>;

    /// Atomically inserts the key. Returns false if an entry already exists.
    fn store(&self, pkcs8: &[u8]) -> Result<bool>;

    /// Removes an isolated test installation key.
    #[cfg(test)]
    fn delete(&self) -> Result<()>;
}
