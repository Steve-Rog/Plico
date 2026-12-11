use std::sync::Mutex;

use anyhow::{anyhow, Result};
use zeroize::Zeroizing;

use super::KeyStore;

#[derive(Default)]
pub(in crate::lan) struct MemoryKeyStore {
    key: Mutex<Option<Zeroizing<Vec<u8>>>>,
}

impl KeyStore for MemoryKeyStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let key = self
            .key
            .lock()
            .map_err(|_| anyhow!("LAN key store lock poisoned"))?;
        Ok(key.clone())
    }

    fn store(&self, pkcs8: &[u8]) -> Result<bool> {
        let mut key = self
            .key
            .lock()
            .map_err(|_| anyhow!("LAN key store lock poisoned"))?;
        if key.is_some() {
            return Ok(false);
        }
        *key = Some(Zeroizing::new(pkcs8.to_vec()));
        Ok(true)
    }

    fn delete(&self) -> Result<()> {
        let mut key = self
            .key
            .lock()
            .map_err(|_| anyhow!("LAN key store lock poisoned"))?;
        *key = None;
        Ok(())
    }
}
