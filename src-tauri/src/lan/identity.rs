use anyhow::{anyhow, Context, Result};
use ring::digest::{digest, SHA256};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use zeroize::Zeroizing;

use super::keystore::KeyStore;

// RFC 8410 SubjectPublicKeyInfo header: Ed25519 OID with absent parameters and a 32-byte key.
const ED25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];
pub(super) const ED25519_SPKI_LEN: usize = ED25519_SPKI_PREFIX.len() + 32;

pub(super) struct DeviceIdentity {
    // The retained PKCS#8 buffer is wiped on drop. Temporary ring values are library-owned.
    pkcs8: Zeroizing<Vec<u8>>,
    spki: [u8; ED25519_SPKI_LEN],
    device_id: String,
}

impl DeviceIdentity {
    /// Loads the installation key, creating it only if the store has no entry.
    pub(super) fn load_or_create(store: &impl KeyStore) -> Result<Self> {
        if let Some(pkcs8) = store.load()? {
            return Self::from_stored_key(pkcs8);
        }

        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
            .map(|document| Zeroizing::new(document.as_ref().to_vec()))
            .map_err(|_| anyhow!("failed to generate LAN device key"))?;
        let identity = Self::from_pkcs8(pkcs8)?;
        if store.store(identity.pkcs8())? {
            return Ok(identity);
        }

        // A concurrent creator stored its key first. Use that identity on both callers.
        let pkcs8 = store
            .load()?
            .context("LAN device key disappeared during creation")?;
        Self::from_stored_key(pkcs8)
    }

    fn from_stored_key(pkcs8: Zeroizing<Vec<u8>>) -> Result<Self> {
        Self::from_pkcs8(pkcs8).inspect_err(|err| log::warn!("{err}"))
    }

    /// Validates the PKCS#8 key and derives its public wire identity in canonical form.
    fn from_pkcs8(pkcs8: Zeroizing<Vec<u8>>) -> Result<Self> {
        let key =
            Ed25519KeyPair::from_pkcs8(&pkcs8).map_err(|_| anyhow!("invalid LAN device key"))?;
        let mut spki = [0; ED25519_SPKI_LEN];
        spki[..ED25519_SPKI_PREFIX.len()].copy_from_slice(&ED25519_SPKI_PREFIX);
        spki[ED25519_SPKI_PREFIX.len()..].copy_from_slice(key.public_key().as_ref());

        let device_id = device_id_for_spki(&spki);

        Ok(Self {
            pkcs8,
            spki,
            device_id,
        })
    }

    pub(super) fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }

    pub(super) fn spki(&self) -> &[u8] {
        &self.spki
    }

    pub(super) fn device_id(&self) -> &str {
        &self.device_id
    }
}

/// Checks the fixed RFC 8410 header and Ed25519 key length.
pub(super) fn is_canonical_spki(spki: &[u8]) -> bool {
    spki.len() == ED25519_SPKI_LEN && spki.starts_with(&ED25519_SPKI_PREFIX)
}

/// Derives the installation ID from the DER key.
pub(super) fn device_id_for_spki(spki: &[u8]) -> String {
    hex::encode(digest(&SHA256, spki))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Barrier;
    use std::thread;

    use super::*;
    use crate::lan::keystore::memory::MemoryKeyStore;

    #[test]
    fn reloading_keeps_the_device_identity() -> Result<()> {
        let store = MemoryKeyStore::default();
        let created = DeviceIdentity::load_or_create(&store)?;
        let loaded = DeviceIdentity::load_or_create(&store)?;

        assert_eq!(loaded.device_id(), created.device_id());
        assert_eq!(loaded.spki(), created.spki());
        assert_eq!(
            &loaded.spki()[..12],
            b"\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00"
        );
        let expected_id: String = digest(&SHA256, loaded.spki())
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(loaded.device_id(), expected_id);
        Ok(())
    }

    #[test]
    fn corrupt_key_is_reported_without_replacing_it() -> Result<()> {
        let store = MemoryKeyStore::default();
        let corrupt_key = b"invalid test key";
        assert!(store.store(corrupt_key)?);

        assert!(DeviceIdentity::load_or_create(&store).is_err());
        let stored = store.load()?.context("test key was removed")?;
        assert!(stored.as_slice() == corrupt_key);
        Ok(())
    }

    #[test]
    fn concurrent_creators_get_the_same_identity() -> Result<()> {
        struct ContendedStore {
            inner: MemoryKeyStore,
            initial_reads: Barrier,
            reads: AtomicUsize,
        }

        impl KeyStore for ContendedStore {
            fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
                let key = self.inner.load()?;
                if self.reads.fetch_add(1, Ordering::Relaxed) < WORKERS {
                    self.initial_reads.wait();
                }
                Ok(key)
            }

            fn store(&self, pkcs8: &[u8]) -> Result<bool> {
                self.inner.store(pkcs8)
            }

            fn delete(&self) -> Result<()> {
                self.inner.delete()
            }
        }

        const WORKERS: usize = 4;
        let store = ContendedStore {
            inner: MemoryKeyStore::default(),
            initial_reads: Barrier::new(WORKERS),
            reads: AtomicUsize::new(0),
        };
        thread::scope(|scope| {
            let workers: Vec<_> = (0..WORKERS)
                .map(|_| scope.spawn(|| DeviceIdentity::load_or_create(&store)))
                .collect();

            for worker in workers {
                let identity = worker.join().expect("identity worker should finish")?;
                assert_eq!(
                    identity.device_id(),
                    DeviceIdentity::load_or_create(&store.inner)?.device_id()
                );
            }
            Ok(())
        })
    }
}
