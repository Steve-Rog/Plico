//! Versioned LAN opt-in, independent from movable data and backups.

use std::path::Path;

use anyhow::{anyhow, ensure, Context, Result};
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

/// Missing state is off. Invalid or unknown state must be left on disk as written.
pub(super) fn read(path: &Path) -> Result<bool> {
    let Some(bytes) = read_lan_file(path, MAX_STATE_BYTES).context("failed to read LAN state")?
    else {
        return Ok(false);
    };
    let state: StateFile =
        serde_json::from_slice(&bytes).map_err(|_| anyhow!("invalid LAN state"))?;
    ensure!(state.version == VERSION, "unsupported LAN state version");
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

        assert!(read(&path).is_err());
        assert!(write(&path, true).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
