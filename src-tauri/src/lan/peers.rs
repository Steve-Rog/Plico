use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::{anyhow, ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::core::sync::{LockExt, RwLockExt};
use crate::lan::identity::{DeviceId, Spki};
use crate::lan::tls::TrustedSpkis;
use crate::lan::wire::DeviceName;

use super::{auto_send_store, lan_dir, read_lan_file, write_lan_file};

const PEERS_FILE: &str = "peers.json";
const STORE_VERSION: u32 = 1;
const MAX_PEER_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// A pairing record validated against the device's canonical public key.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PeerRecord {
    /// Stable identifier derived from the canonical public key.
    pub(super) device_id: DeviceId,
    /// Lowercase hex of the canonical DER SubjectPublicKeyInfo.
    pub(super) spki: Spki,
    /// Device label confirmed during pairing.
    pub(super) name: DeviceName,
    /// Time of the most recent confirmed pairing.
    pub(super) paired_at: DateTime<Utc>,
    /// Whether this peer may send incoming text.
    pub(super) receive_enabled: bool,
}

impl PeerRecord {
    /// Builds trust for the authenticated TLS key after the confirmation exchange.
    pub(super) fn paired(spki: Spki, name: DeviceName) -> Self {
        Self {
            device_id: DeviceId::from_spki(&spki),
            spki,
            name,
            paired_at: Utc::now(),
            receive_enabled: true,
        }
    }
}

/// V1 validates every record before editing. A bad record prevents removal.
/// An explicit reset can recover by deleting peers.json.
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
    auto_send_path: PathBuf,
    writes: Mutex<()>,
    trusted: TrustedSpkis,
    snapshot: RwLock<PeerSnapshot>,
}

/// Records and recognition publish together after a successful disk edit.
struct PeerSnapshot {
    records: Vec<PeerRecord>,
    one_sided: HashSet<DeviceId>,
    auto_send: HashSet<DeviceId>,
}

impl PeerStore {
    /// Loads the installation's store, which lives outside movable data and backups.
    pub(super) fn open(bootstrap_dir: &Path) -> Result<Self> {
        let path = lan_dir(bootstrap_dir).join(PEERS_FILE);
        let records = Self::read(&path)?;
        let trusted = Self::validated_spkis(&records)?;
        let auto_send_path = lan_dir(bootstrap_dir).join(auto_send_store::FILE_NAME);
        let saved = auto_send_store::read(&auto_send_path).unwrap_or_else(|error| {
            log::warn!("LAN auto-send choices unavailable: {error:#}");
            HashMap::new()
        });
        let auto_send = records
            .iter()
            .filter(|peer| saved.get(&peer.device_id) == Some(&peer.paired_at))
            .map(|peer| peer.device_id.clone())
            .collect();
        Ok(Self::with_records(
            bootstrap_dir,
            records,
            trusted,
            auto_send,
        ))
    }

    /// Provides empty trust when the file is unreadable, keeping the path for explicit reset.
    pub(super) fn unavailable(bootstrap_dir: &Path) -> Self {
        Self::with_records(bootstrap_dir, Vec::new(), HashSet::new(), HashSet::new())
    }

    fn with_records(
        bootstrap_dir: &Path,
        records: Vec<PeerRecord>,
        trusted: HashSet<Spki>,
        auto_send: HashSet<DeviceId>,
    ) -> Self {
        let dir = lan_dir(bootstrap_dir);
        Self {
            path: dir.join(PEERS_FILE),
            auto_send_path: dir.join(auto_send_store::FILE_NAME),
            writes: Mutex::new(()),
            trusted: Arc::new(RwLock::new(trusted)),
            snapshot: RwLock::new(PeerSnapshot {
                records,
                one_sided: HashSet::new(),
                auto_send,
            }),
        }
    }

    /// Includes recognition from the same committed peer snapshot.
    pub(super) fn list_with_recognition(&self) -> Vec<(PeerRecord, bool)> {
        let snapshot = self.snapshot.read_or_recover();
        snapshot
            .records
            .iter()
            .map(|peer| (peer.clone(), !snapshot.one_sided.contains(&peer.device_id)))
            .collect()
    }

    /// Opt-ins whose saved pairing date matches the current pairing.
    pub(super) fn auto_send_devices(&self) -> HashSet<DeviceId> {
        self.snapshot.read_or_recover().auto_send.clone()
    }

    /// Commits the opt-in before exposing it, retaining only currently paired devices.
    pub(super) fn set_auto_send(&self, id: &DeviceId, enabled: bool) -> Result<bool> {
        let _writer = self.writes.lock_or_recover();
        let (mut devices, paired_at) = {
            let snapshot = self.snapshot.read_or_recover();
            let Some(peer) = snapshot.records.iter().find(|peer| &peer.device_id == id) else {
                return Ok(false);
            };
            (snapshot.auto_send_choices(), peer.paired_at)
        };
        let changed = if enabled {
            devices.insert(id.clone(), paired_at).is_none()
        } else {
            devices.remove(id).is_some()
        };
        if changed {
            let opted_in = devices.keys().cloned().collect();
            auto_send_store::write(&self.auto_send_path, devices)?;
            self.snapshot.write_or_recover().auto_send = opted_in;
        }
        Ok(changed)
    }

    /// Updates the snapshot hint. Authorization validates the observation before calling this.
    pub(super) fn set_recognized(&self, id: &DeviceId, recognized: bool) -> bool {
        let mut snapshot = self.snapshot.write_or_recover();
        if recognized {
            snapshot.one_sided.remove(id)
        } else {
            snapshot.one_sided.insert(id.clone())
        }
    }

    /// Deletes persisted trust, including a file that failed validation at startup.
    pub(super) fn reset(&self) -> Result<()> {
        let _writer = self.writes.lock_or_recover();
        match fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("failed to remove LAN peer store"),
        }

        let mut trusted = self.trusted.write_or_recover();
        let mut snapshot = self.snapshot.write_or_recover();
        trusted.clear();
        snapshot.records.clear();
        snapshot.one_sided.clear();
        snapshot.auto_send.clear();
        drop(snapshot);
        drop(trusted);
        if let Err(error) = auto_send_store::reset(&self.auto_send_path) {
            log::warn!("LAN trust reset could not remove auto-send choices: {error:#}");
        }
        Ok(())
    }

    /// Returns the live trust set used by delivery TLS.
    pub(super) fn trusted_spkis(&self) -> TrustedSpkis {
        Arc::clone(&self.trusted)
    }

    /// Finds the current trusted record without touching disk.
    pub(super) fn find(&self, device_id: &DeviceId) -> Option<PeerRecord> {
        self.snapshot
            .read_or_recover()
            .records
            .iter()
            .find(|peer| &peer.device_id == device_id)
            .cloned()
    }

    /// Persists a receive preference. Delivery callers hold the authorization write guard.
    pub(super) fn set_receive_enabled(&self, device_id: &DeviceId, enabled: bool) -> Result<bool> {
        self.update(None, |peers| {
            let Some(peer) = peers.iter_mut().find(|peer| &peer.device_id == device_id) else {
                return false;
            };
            let changed = peer.receive_enabled != enabled;
            peer.receive_enabled = enabled;
            changed
        })
    }

    /// Adds or replaces a peer by installation key after a mutually confirmed pairing.
    pub(super) fn save(&self, mut peer: PeerRecord) -> Result<()> {
        let id = peer.device_id.clone();
        self.update(Some(&id), |peers| {
            if let Some(record) = peers
                .iter_mut()
                .find(|record| record.device_id == peer.device_id)
            {
                peer.receive_enabled = record.receive_enabled;
                *record = peer;
            } else {
                peers.push(peer);
            }
            true
        })?;
        Ok(())
    }

    /// Removes a peer, revoking its key for subsequent delivery handshakes.
    pub(super) fn remove(&self, device_id: &DeviceId) -> Result<bool> {
        self.update(Some(device_id), |peers| {
            let previous = peers.len();
            peers.retain(|record| &record.device_id != device_id);
            peers.len() != previous
        })
    }

    /// Checks the version independently of the schema. Only a missing file is an empty store.
    fn read(path: &Path) -> Result<Vec<PeerRecord>> {
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }

        let Some(bytes) =
            read_lan_file(path, MAX_PEER_FILE_BYTES).context("failed to read LAN peer store")?
        else {
            return Ok(Vec::new());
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
    fn update(
        &self,
        clear_recognition: Option<&DeviceId>,
        edit: impl FnOnce(&mut Vec<PeerRecord>) -> bool,
    ) -> Result<bool> {
        let _writer = self.writes.lock_or_recover();
        let mut peers = Self::read(&self.path)?;
        Self::validated_spkis(&peers)?;
        if !edit(&mut peers) {
            return Ok(false);
        }

        let next = Self::validated_spkis(&peers)?;
        let file = PeerFile {
            version: STORE_VERSION,
            peers,
        };
        write_lan_file(&self.path, &file, MAX_PEER_FILE_BYTES)
            .context("failed to save LAN peer store")?;
        let mut trusted = self.trusted.write_or_recover();
        let mut snapshot = self.snapshot.write_or_recover();
        *trusted = next;
        snapshot.records = file.peers;
        if let Some(id) = clear_recognition {
            snapshot.one_sided.remove(id);
            if snapshot.auto_send.remove(id) {
                let choices = snapshot.auto_send_choices();
                drop(snapshot);
                drop(trusted);
                // Best effort: a stale entry keeps the old pairing date, so a new pairing never
                // matches it and automatic sending stays off.
                if let Err(error) = auto_send_store::write(&self.auto_send_path, choices) {
                    log::warn!("LAN trust edit could not remove auto-send choice: {error:#}");
                }
            }
        }
        Ok(true)
    }

    /// Rejects duplicate or invalid keys before any of the records can authorize delivery.
    fn validated_spkis(peers: &[PeerRecord]) -> Result<HashSet<Spki>> {
        let mut trusted = HashSet::with_capacity(peers.len());
        for peer in peers {
            ensure!(
                DeviceId::from_spki(&peer.spki) == peer.device_id,
                "invalid LAN peer device ID"
            );
            ensure!(trusted.insert(peer.spki), "duplicate LAN peer");
        }
        Ok(trusted)
    }
}

impl PeerSnapshot {
    /// Only confirmed pairings can give an opt-in its persistence identity.
    fn auto_send_choices(&self) -> HashMap<DeviceId, DateTime<Utc>> {
        self.records
            .iter()
            .filter(|peer| self.auto_send.contains(&peer.device_id))
            .map(|peer| (peer.device_id.clone(), peer.paired_at))
            .collect()
    }
}

/// Replaces the store before taking the live trust locks.
pub(super) fn persist(staged: NamedTempFile, path: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        retry_persist(staged, |file| file.persist(path), std::thread::sleep)
    }

    #[cfg(not(target_os = "windows"))]
    {
        staged
            .persist(path)
            .map(|_| ())
            .map_err(|error| error.error)
    }
}

/// Retries temporary Windows access, sharing and lock violations with the same staged file.
#[cfg(any(target_os = "windows", test))]
fn retry_persist(
    mut staged: NamedTempFile,
    mut replace: impl FnMut(NamedTempFile) -> Result<fs::File, tempfile::PersistError>,
    mut wait: impl FnMut(std::time::Duration),
) -> io::Result<()> {
    for delay_ms in [75, 150] {
        match replace(staged) {
            Ok(_) => return Ok(()),
            // Windows can report access denied while another process holds the target.
            Err(error) if matches!(error.error.raw_os_error(), Some(5 | 32 | 33)) => {
                if delay_ms == 75 {
                    log::info!("LAN store outcome=persist_retry");
                }
                staged = error.file;
                wait(std::time::Duration::from_millis(delay_ms));
            }
            Err(error) => return Err(error.error),
        }
    }

    replace(staged).map(|_| ()).map_err(|error| error.error)
}

#[cfg(test)]
mod tests;
