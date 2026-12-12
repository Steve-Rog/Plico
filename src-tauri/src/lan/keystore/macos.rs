use std::path::Path;

use anyhow::{bail, Context, Result};
use security_framework::item::{ItemClass, ItemSearchOptions, SearchResult};
use security_framework::os::macos::keychain::SecKeychain;
use zeroize::Zeroizing;

use super::KeyStore;

const SERVICE: &str = "app.plico.lan";
// Security.framework OSStatus values.
const DUPLICATE_ITEM: i32 = -25299;
const ITEM_NOT_FOUND: i32 = -25300;

/// Keeps the key in the user's default file-based Keychain.
///
/// File-based items are local and use the Keychain lock and the creating application's default
/// ACL. The data-protection accessibility classes require a different Keychain implementation.
/// The release signing identity lets the ACL recognize updates, while dev builds may prompt.
/// If the user changes the default Keychain, it must contain the existing item to reuse the key.
pub(in crate::lan) struct MacKeyStore {
    account: String,
    keychain: SecKeychain,
}

impl MacKeyStore {
    /// Derives the account from the environment folder returned by `core::paths::bootstrap_dir`.
    pub(in crate::lan) fn new(bootstrap_dir: &Path) -> Result<Self> {
        let environment = bootstrap_dir
            .file_name()
            .and_then(|name| name.to_str())
            .context("missing LAN key store environment")?;
        let keychain = SecKeychain::default().context("failed to open default Keychain")?;
        Ok(Self {
            account: format!("device-key-{environment}"),
            keychain,
        })
    }

    /// Scopes queries to the same file-based Keychain used to create the item.
    fn query(&self) -> ItemSearchOptions {
        let mut query = ItemSearchOptions::new();
        query
            .keychains(std::slice::from_ref(&self.keychain))
            .class(ItemClass::generic_password())
            .service(SERVICE)
            .account(&self.account);
        query
    }
}

impl KeyStore for MacKeyStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match self.query().load_data(true).search() {
            Ok(mut items) => match items.pop() {
                Some(SearchResult::Data(bytes)) => Ok(Some(Zeroizing::new(bytes))),
                _ => bail!("Keychain returned no data for LAN device key"),
            },
            Err(err) if err.code() == ITEM_NOT_FOUND => Ok(None),
            Err(err) => Err(err).context("failed to load LAN device key from Keychain"),
        }
    }

    fn store(&self, pkcs8: &[u8]) -> Result<bool> {
        match self
            .keychain
            .add_generic_password(SERVICE, &self.account, pkcs8)
        {
            Ok(()) => Ok(true),
            Err(err) if err.code() == DUPLICATE_ITEM => Ok(false),
            Err(err) => Err(err).context("failed to add LAN device key to Keychain"),
        }
    }

    #[cfg(test)]
    fn delete(&self) -> Result<()> {
        match self.query().delete() {
            Ok(()) => Ok(()),
            Err(err) if err.code() == ITEM_NOT_FOUND => Ok(()),
            Err(err) => Err(err).context("failed to delete LAN device key from Keychain"),
        }
    }
}

#[cfg(test)]
mod tests {
    use anyhow::ensure;

    use super::*;
    use crate::lan::identity::DeviceIdentity;

    #[test]
    #[ignore = "uses the user's default Keychain and may require granting access"]
    fn device_identity_round_trips_through_keychain() -> Result<()> {
        let environment = format!("test-{}", uuid::Uuid::new_v4());
        let store = MacKeyStore::new(Path::new(&environment))?;
        let test = || -> Result<()> {
            let created = DeviceIdentity::load_or_create(&store)?;
            let duplicate = store.store(b"replacement test key")?;
            ensure!(!duplicate, "Keychain entry was replaced");
            let loaded = DeviceIdentity::load_or_create(&store)?;
            ensure!(
                created.device_id() == loaded.device_id(),
                "device ID changed"
            );
            Ok(())
        };

        let result = test();
        store.delete()?;
        ensure!(
            store.load()?.is_none(),
            "test Keychain entry was not removed"
        );
        result
    }
}
