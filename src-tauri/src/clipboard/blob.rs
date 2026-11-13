//! Content-addressed files shared by the image, app-icon and file-icon stores: the file name is
//! the blake3 of the bytes, so the same content is written once.

use std::path::Path;

use anyhow::Context;

use crate::core::Result;

/// blake3 of `bytes` as lowercase hex, used as the stored file name stem.
pub(super) fn blake3_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// Writes `bytes` to `path` unless the file already exists (same name = same content), creating
/// the parent folder first. `what` names the file kind in the error context.
///
/// The bytes go to a temp file in the same folder that is then renamed into place, so `path`
/// never exists half-written: readers check only `exists()` (a list card may show a thumbnail
/// while it is being made), and a crash mid-write leaves a temp file the orphan sweep removes.
pub(super) fn write_if_absent(path: &Path, bytes: &[u8], what: &str) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {what} dir {parent:?}"))?;
    }

    let tmp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));
    std::fs::write(&tmp, bytes).with_context(|| format!("failed to write {what} {tmp:?}"))?;
    if let Err(err) = std::fs::rename(&tmp, path) {
        std::fs::remove_file(&tmp).ok();
        // Another writer put the same content in place first; on Windows the rename over a file
        // someone has open fails, but the file is already there.
        if path.exists() {
            return Ok(());
        }
        return Err(anyhow::Error::new(err)
            .context(format!("failed to move {what} into place {path:?}"))
            .into());
    }
    Ok(())
}
