use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::{anyhow, ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::lan::identity::{device_id_for_spki, is_canonical_spki, ED25519_SPKI_LEN};
use crate::lan::tls::TrustedSpkis;
use crate::lan::wire::DeviceName;

const STORE_VERSION: u32 = 1;

/// A pairing record validated against the device's canonical public key.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::lan) struct PeerRecord {
    /// Stable identifier derived from the canonical public key.
    pub(in crate::lan) device_id: String,
    /// Lowercase hex of the canonical DER SubjectPublicKeyInfo.
    pub(in crate::lan) spki: String,
    /// Device label confirmed during pairing.
    pub(in crate::lan) name: DeviceName,
    /// Time of the most recent confirmed pairing.
    pub(in crate::lan) paired_at: DateTime<Utc>,
    /// Whether this peer may send incoming text.
    pub(in crate::lan) receive_enabled: bool,
}

impl PeerRecord {
    /// Builds trust for the authenticated TLS key after the confirmation exchange.
    pub(in crate::lan) fn paired(spki: &[u8], name: DeviceName) -> Result<Self> {
        ensure!(is_canonical_spki(spki), "invalid LAN peer SPKI");
        Ok(Self {
            device_id: device_id_for_spki(spki),
            spki: hex::encode(spki),
            name,
            paired_at: Utc::now(),
            receive_enabled: true,
        })
    }

    /// Rejects records whose key, canonical hex encoding or device ID is inconsistent.
    pub(in crate::lan) fn checked_spki(&self) -> Result<Vec<u8>> {
        let mut spki = [0; ED25519_SPKI_LEN];
        hex::decode_to_slice(&self.spki, &mut spki)
            .map_err(|_| anyhow!("invalid LAN peer SPKI"))?;
        ensure!(
            is_canonical_spki(&spki) && hex::encode(spki) == self.spki,
            "invalid LAN peer SPKI"
        );
        ensure!(
            device_id_for_spki(&spki) == self.device_id,
            "invalid LAN peer device ID"
        );
        Ok(spki.to_vec())
    }
}

/// V1 validates every record before editing. A bad record prevents removal.
/// A future "reset LAN trust" action will recover by deleting peers.json.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PeerFile {
    version: u32,
    peers: Vec<PeerRecord>,
}

/// One store per installation, shared with delivery TLS.
/// Callers on the async runtime must run synchronous file operations on a blocking thread.
pub(super) struct PeerStore {
    path: PathBuf,
    writes: Mutex<()>,
    trusted: TrustedSpkis,
    records: RwLock<Vec<PeerRecord>>,
}

impl PeerStore {
    /// Loads the installation's store, which lives outside movable data and backups.
    pub(super) fn open(bootstrap_dir: &Path) -> Result<Self> {
        let path = bootstrap_dir.join("lan").join("peers.json");
        let records = Self::read(&path)?;
        let trusted = Self::validated_spkis(&records)?;
        Ok(Self {
            path,
            writes: Mutex::new(()),
            trusted: Arc::new(RwLock::new(trusted)),
            records: RwLock::new(records),
        })
    }

    /// Returns the live trust set used by delivery TLS.
    pub(super) fn trusted_spkis(&self) -> TrustedSpkis {
        Arc::clone(&self.trusted)
    }

    /// Finds the current trusted record without touching disk.
    pub(super) fn find(&self, device_id: &str) -> Option<PeerRecord> {
        self.records
            .read()
            .ok()?
            .iter()
            .find(|peer| peer.device_id == device_id)
            .cloned()
    }

    /// Persists a receive preference. Delivery callers hold the authorization write guard.
    pub(super) fn set_receive_enabled(&self, device_id: &str, enabled: bool) -> Result<bool> {
        self.update(|peers| {
            let Some(peer) = peers.iter_mut().find(|peer| peer.device_id == device_id) else {
                return false;
            };
            let changed = peer.receive_enabled != enabled;
            peer.receive_enabled = enabled;
            changed
        })
    }

    /// Adds or replaces a peer by installation key after a mutually confirmed pairing.
    pub(super) fn save(&self, peer: PeerRecord) -> Result<()> {
        self.update(|peers| {
            peers.retain(|record| record.device_id != peer.device_id);
            peers.push(peer);
            true
        })?;
        Ok(())
    }

    /// Removes a peer, revoking its key for subsequent delivery handshakes.
    pub(super) fn remove(&self, device_id: &str) -> Result<bool> {
        self.update(|peers| {
            let previous = peers.len();
            peers.retain(|record| record.device_id != device_id);
            peers.len() != previous
        })
    }

    /// Checks the version independently of the schema. Only a missing file is an empty store.
    fn read(path: &Path) -> Result<Vec<PeerRecord>> {
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }

        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error).context("failed to read LAN peer store"),
        };
        let header: Header =
            serde_json::from_slice(&bytes).map_err(|_| anyhow!("invalid LAN peer store"))?;
        ensure!(
            header.version == STORE_VERSION,
            "unsupported LAN peer store version"
        );
        let file: PeerFile =
            serde_json::from_slice(&bytes).map_err(|_| anyhow!("invalid LAN peer store"))?;
        Ok(file.peers)
    }

    /// Revalidates the on-disk contract before editing, then publishes trust after an atomic save.
    fn update(&self, edit: impl FnOnce(&mut Vec<PeerRecord>) -> bool) -> Result<bool> {
        let _writer = self
            .writes
            .lock()
            .map_err(|_| anyhow!("LAN peer store unavailable"))?;
        let mut peers = Self::read(&self.path)?;
        Self::validated_spkis(&peers)?;
        if !edit(&mut peers) {
            return Ok(false);
        }

        let next = Self::validated_spkis(&peers)?;
        let dir = self
            .path
            .parent()
            .context("missing LAN peer store directory")?;
        fs::create_dir_all(dir).context("failed to create LAN peer store directory")?;
        let mut staged = NamedTempFile::new_in(dir).context("failed to stage LAN peer store")?;
        let file = PeerFile {
            version: STORE_VERSION,
            peers,
        };
        serde_json::to_writer(&mut staged, &file).context("failed to write LAN peer store")?;
        staged
            .as_file()
            .sync_all()
            .context("failed to sync LAN peer store")?;
        let mut trusted = self
            .trusted
            .write()
            .map_err(|_| anyhow!("LAN peer trust unavailable"))?;
        let mut records = self
            .records
            .write()
            .map_err(|_| anyhow!("LAN peer records unavailable"))?;
        staged
            .persist(&self.path)
            .context("failed to replace LAN peer store")?;
        *trusted = next;
        *records = file.peers;
        Ok(true)
    }

    /// Rejects duplicate or invalid keys before any of the records can authorize delivery.
    fn validated_spkis(peers: &[PeerRecord]) -> Result<HashSet<Vec<u8>>> {
        let mut trusted = HashSet::with_capacity(peers.len());
        for peer in peers {
            ensure!(trusted.insert(peer.checked_spki()?), "duplicate LAN peer");
        }
        Ok(trusted)
    }
}

#[cfg(test)]
mod tests;
