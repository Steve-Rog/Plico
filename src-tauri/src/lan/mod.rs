//! Core for direct clipboard sharing over the local link.
//!
//! An installation key identifies a device. Sharing requires mutual authentication against keys
//! explicitly paired by the user. Discovery, device names, and addresses confer no trust.
//! See the LAN security rules in `.claude/skills/cs-security/SKILL.md`.

mod admission;
mod authorization;
mod auto_send_store;
mod delivery;
mod discovery;
mod firewall;
mod frame;
mod hex_bytes;
mod identity;
mod interfaces;
mod keystore;
mod listener;
mod pairing;
mod peers;
mod receive;
mod send;
mod service;
pub(crate) use send::{send_item, SendReport, SendResult};
mod session;
mod session_error;
mod state;
mod text;
mod tls;
mod wire;

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) use self::authorization::ReceivePause;
pub(crate) use self::identity::DeviceId;
pub(crate) use self::pairing::PairingState;
use self::peers::PeerRecord;
#[cfg(target_os = "macos")]
pub(crate) use self::service::preferences_focused;
pub(crate) use self::service::{
    init, on_captured, stop, LanChange, LanService, LanStatus, PairedDevice, SendDevice, SendHint,
    SendMenu,
};
pub(crate) use self::wire::DeviceName;
use crate::core::AppError;

/// Deadline for an outbound TLS handshake. `admission` bounds the inbound ones.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

pub(crate) const LAN_DIR_NAME: &str = "lan";

fn lan_dir(bootstrap: &Path) -> PathBuf {
    bootstrap.join(LAN_DIR_NAME)
}

/// Treats absent files as empty and caps startup reads even if a file grows while open.
fn read_lan_file(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "LAN file exceeds its size limit",
        ));
    }
    Ok(Some(bytes))
}

/// Stages a bounded JSON replacement on the same volume before publishing it.
fn write_lan_file(path: &Path, data: &impl serde::Serialize, limit: u64) -> anyhow::Result<()> {
    use anyhow::{ensure, Context};

    let dir = path.parent().context("missing LAN store directory")?;
    std::fs::create_dir_all(dir).context("failed to create LAN store directory")?;
    let mut staged = tempfile::NamedTempFile::new_in(dir).context("failed to stage LAN store")?;
    serde_json::to_writer(&mut staged, data).context("failed to write LAN store")?;
    let file = staged.as_file();
    ensure!(file.metadata()?.len() <= limit, "LAN store is too large");
    file.sync_all().context("failed to sync LAN store")?;
    peers::persist(staged, path).context("failed to replace LAN store")
}

/// Logs context and safe SQLx categories. Imported data can appear in raw database errors.
fn log_history_failure(action: std::fmt::Arguments<'_>, error: &AppError) {
    let cause = match error {
        AppError::Other(err) => err.downcast_ref::<sqlx::Error>(),
        AppError::Clipboard(_) | AppError::Lan { .. } => None,
    };
    match cause {
        Some(sqlx::Error::PoolClosed) => log::warn!("{action}: {error} (pool closed)"),
        Some(sqlx::Error::ColumnDecode { .. }) => log::warn!("{action}: {error} (column decode)"),
        Some(sqlx::Error::Database(database_error)) => {
            let code = database_error.code();
            log::warn!("{action}: {error} (SQLite code {code:?})");
        }
        _ => log::warn!("{action}: {error}"),
    }
}

/// Validates archived attribution independently from the installation's trusted peer list.
pub(crate) fn history_device_id(value: String) -> Option<String> {
    identity::DeviceId::parse(value)
        .ok()
        .map(identity::DeviceId::into_string)
}

/// Normalizes an archived device label using the same rules as pairing.
pub(crate) fn history_device_name(value: String) -> Option<String> {
    wire::DeviceName::try_from(value)
        .ok()
        .map(wire::DeviceName::into_string)
}
