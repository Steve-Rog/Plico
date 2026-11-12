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
pub(super) fn write_if_absent(path: &Path, bytes: &[u8], what: &str) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {what} dir {parent:?}"))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("failed to write {what} {path:?}"))?;
    Ok(())
}
