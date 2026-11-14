//! Content-addressed files shared by the image, app-icon and file-icon stores: the file name is
//! the blake3 of the bytes, so the same content is written once.

use std::path::Path;

use anyhow::Context;

use crate::core::Result;

/// Longest accepted hash stem; real names are 64 hex chars (blake3).
pub(crate) const MAX_HASH_STEM_LEN: usize = 128;

/// Whether `stem` has the shape of a stored content hash: 1..=128 ASCII hex digits.
pub(crate) fn is_hash_stem(stem: &str) -> bool {
    !stem.is_empty()
        && stem.len() <= MAX_HASH_STEM_LEN
        && stem.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `file_name` is `<hash>.png`, the only name the image, app-icon and file-icon stores
/// write. Names read from the database are checked with this before they are joined to a folder,
/// so a crafted backup or a tampered row cannot point outside it.
pub fn is_hash_png_name(file_name: &str) -> bool {
    file_name.strip_suffix(".png").is_some_and(is_hash_stem)
}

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

/// Names that are not `<hex hash>.png`, including absolute, traversal and multibyte ones.
#[cfg(test)]
pub(super) const INVALID_PNG_NAMES: [&str; 15] = [
    "abc.PNG",
    "ab.png:x",
    "\\\\?\\C:\\a.png",
    "",
    ".png",
    "evil.txt",
    "../secret.png",
    "..\\secret.png",
    "sub/dir.png",
    "/etc/passwd",
    "/abs.png",
    "C:\\Windows\\win.ini",
    "éé.png",
    "abc.def.png",
    "abcg.png",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_png_name_accepts_only_what_the_stores_write() {
        let written = format!("{}.png", blake3_hex(b"icon"));
        assert!(is_hash_png_name(&written));
        assert!(is_hash_png_name("ABCDEF01.png"));

        for bad in INVALID_PNG_NAMES {
            assert!(!is_hash_png_name(bad), "{bad:?}");
        }
        let long = format!("{}.png", "a".repeat(MAX_HASH_STEM_LEN + 1));
        assert!(!is_hash_png_name(&long));
    }
}
