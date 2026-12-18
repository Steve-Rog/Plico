//! Versioned per-device opt-ins, separate from the published peer store.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use anyhow::{anyhow, ensure, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::identity::DeviceId;
use super::{read_lan_file, write_lan_file};

pub(super) const FILE_NAME: &str = "auto_send.json";
const VERSION: u32 = 1;
const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AutoSendFile {
    version: u32,
    /// The pairing date distinguishes new trust in the same key after a downgrade or repair.
    devices: HashMap<DeviceId, DateTime<Utc>>,
}

/// Missing means all off. Invalid files are preserved for explicit trust reset.
pub(super) fn read(path: &Path) -> Result<HashMap<DeviceId, DateTime<Utc>>> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }

    let Some(bytes) =
        read_lan_file(path, MAX_BYTES).context("failed to read LAN auto-send choices")?
    else {
        return Ok(HashMap::new());
    };
    let invalid = |_| anyhow!("invalid LAN auto-send choices");
    let header: Header = serde_json::from_slice(&bytes).map_err(invalid)?;
    ensure!(
        header.version == VERSION,
        "unsupported LAN auto-send version"
    );
    let file: AutoSendFile = serde_json::from_slice(&bytes).map_err(invalid)?;
    Ok(file.devices)
}

/// Saves a validated replacement without rewriting a corrupt or newer version.
pub(super) fn write(path: &Path, devices: HashMap<DeviceId, DateTime<Utc>>) -> Result<()> {
    read(path)?;
    write_lan_file(
        path,
        &AutoSendFile {
            version: VERSION,
            devices,
        },
        MAX_BYTES,
    )
    .context("failed to save LAN auto-send choices")
}

/// Explicit reset may delete a file of any version.
pub(super) fn reset(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).context("failed to reset LAN auto-send choices"),
    }
}
