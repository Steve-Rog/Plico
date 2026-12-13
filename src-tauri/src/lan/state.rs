//! Versioned LAN opt-in, independent from movable data and backups.

use std::path::Path;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use super::read_lan_file;

const VERSION: u32 = 1;
const MAX_STATE_BYTES: u64 = 4 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateFile {
    version: u32,
    enabled: bool,
}

/// Why the saved opt-in could not be used.
#[derive(Debug, thiserror::Error)]
pub(super) enum StateError {
    /// Written by a newer Plico; the file is kept as written.
    #[error("unsupported LAN state version")]
    Version,
    /// Unreadable, oversized or corrupt.
    #[error(transparent)]
    Unreadable(#[from] anyhow::Error),
}

/// Missing state is off. Invalid or unknown state must be left on disk as written.
/// The version is checked before the schema, so a newer file is never reported as corrupt.
pub(super) fn read(path: &Path) -> std::result::Result<bool, StateError> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }

    let Some(bytes) = read_lan_file(path, MAX_STATE_BYTES).context("failed to read LAN state")?
    else {
        return Ok(false);
    };
    let header: Header =
        serde_json::from_slice(&bytes).map_err(|_| anyhow!("invalid LAN state"))?;
    if header.version != VERSION {
        return Err(StateError::Version);
    }
    let state: StateFile =
        serde_json::from_slice(&bytes).map_err(|_| anyhow!("invalid LAN state"))?;
    Ok(state.enabled)
}

/// Stages a complete replacement on the same volume before publishing the new setting.
pub(super) fn write(path: &Path, enabled: bool) -> Result<()> {
    read(path)?;
    let dir = path.parent().context("missing LAN state directory")?;
    std::fs::create_dir_all(dir).context("failed to create LAN state directory")?;
    let mut staged = NamedTempFile::new_in(dir).context("failed to stage LAN state")?;
    serde_json::to_writer(
        &mut staged,
        &StateFile {
            version: VERSION,
            enabled,
        },
    )
    .context("failed to write LAN state")?;
    staged
        .as_file()
        .sync_all()
        .context("failed to sync LAN state")?;
    staged
        .persist(path)
        .context("failed to replace LAN state")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_state_is_preserved_and_refused() {
        let bootstrap = tempfile::tempdir().unwrap();
        let path = bootstrap.path().join("state.json");
        let mut bytes = br#"{"version":1,"enabled":false}"#.to_vec();
        bytes.resize(MAX_STATE_BYTES as usize + 1, b' ');
        std::fs::write(&path, &bytes).unwrap();

        assert!(matches!(read(&path), Err(StateError::Unreadable(_))));
        assert!(write(&path, true).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn newer_version_is_told_apart_from_corrupt_state() {
        let bootstrap = tempfile::tempdir().unwrap();
        let path = bootstrap.path().join("state.json");
        std::fs::write(&path, br#"{"version":2,"enabled":true,"future":20}"#).unwrap();
        assert!(matches!(read(&path), Err(StateError::Version)));

        std::fs::write(&path, b"synthetic corrupt state").unwrap();
        assert!(matches!(read(&path), Err(StateError::Unreadable(_))));
        std::fs::write(&path, br#"{"version":1,"enabled":"yes"}"#).unwrap();
        assert!(matches!(read(&path), Err(StateError::Unreadable(_))));
    }
}
