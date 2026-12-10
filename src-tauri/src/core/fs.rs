//! Folder helpers shared by storage relocation, backup import and the EcoPaste data migration.
//!
//! One policy for every recursive walk: only regular files and folders are followed. A symbolic
//! link, a Windows junction or any other special file is never followed, because copying it would
//! copy whatever it points at, possibly outside the data folder: backup import and the EcoPaste
//! migration skip it (with a log line), the data folder move refuses it ([`copy_dir_strict`]),
//! since that caller deletes the source afterwards.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Context;

use super::{AppError, Result};
use crate::i18n::commands::Key;

/// Recursive copy of `src` into `dst`; returns how many files were copied. A missing `src` copies
/// nothing; links and special files are skipped.
pub fn copy_dir(src: &Path, dst: &Path) -> Result<u64> {
    copy_tree(src, dst, &|_| true, false)
}

/// [`copy_dir`] that copies only the files for which `keep(relative path)` is true. Folders are
/// always created, so the copy keeps the source's layout.
pub fn copy_dir_filtered(src: &Path, dst: &Path, keep: &dyn Fn(&Path) -> bool) -> Result<u64> {
    copy_tree(src, dst, keep, false)
}

/// [`copy_dir`] that fails on a link or special file instead of skipping it, for a caller that
/// deletes `src` afterwards: what the link points at would otherwise be left behind unnoticed.
pub fn copy_dir_strict(src: &Path, dst: &Path) -> Result<u64> {
    copy_tree(src, dst, &|_| true, true)
}

fn copy_tree(
    src: &Path,
    dst: &Path,
    keep: &dyn Fn(&Path) -> bool,
    refuse_special: bool,
) -> Result<u64> {
    if !src.exists() {
        return Ok(0);
    }

    let mut copied = 0;
    let mut pending: Vec<PathBuf> = vec![PathBuf::new()];

    while let Some(relative) = pending.pop() {
        let from_dir = src.join(&relative);
        let to_dir = dst.join(&relative);
        fs::create_dir_all(&to_dir).with_context(|| format!("failed to create {to_dir:?}"))?;

        for entry in
            fs::read_dir(&from_dir).with_context(|| format!("failed to read {from_dir:?}"))?
        {
            let entry = entry.with_context(|| format!("failed to read {from_dir:?}"))?;
            let child = relative.join(entry.file_name());
            // `DirEntry::file_type` does not follow symbolic links (nor junctions on Windows).
            let file_type = entry
                .file_type()
                .with_context(|| format!("failed to inspect {:?}", entry.path()))?;

            if file_type.is_dir() {
                pending.push(child);
            } else if !file_type.is_file() {
                if refuse_special {
                    log::warn!("copy refused: {child:?} is a link or special file");
                    return Err(AppError::user(Key::CopyFoundLink));
                }
                log::warn!("copy: skipped {child:?}, not a regular file or folder");
            } else if keep(&child) {
                let target = dst.join(&child);
                fs::copy(entry.path(), &target)
                    .with_context(|| format!("failed to copy {:?} to {target:?}", entry.path()))?;
                copied += 1;
            }
        }
    }

    Ok(copied)
}

/// Total size of the regular files under `path`; a missing folder counts as 0. Files and folders
/// that disappear during the walk (the watcher or the history cleanup deleting an image) are
/// skipped, not an error.
pub fn dir_size(path: &Path) -> Result<u64> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(0),
        Err(err) => {
            return Err(anyhow::Error::new(err)
                .context(format!("failed to read directory at {path:?}"))
                .into())
        }
    };

    let mut total = 0;
    for entry in entries {
        let entry = entry.with_context(|| format!("failed to read entry under {path:?}"))?;
        let entry_path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(anyhow::Error::new(err)
                    .context(format!("failed to inspect {entry_path:?}"))
                    .into())
            }
        };

        if file_type.is_dir() {
            total += dir_size(&entry_path)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }

        match entry.metadata() {
            Ok(metadata) => total += metadata.len(),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                return Err(anyhow::Error::new(err)
                    .context(format!("failed to read metadata at {entry_path:?}"))
                    .into())
            }
        }
    }

    Ok(total)
}

/// Removes a folder only when it is empty, best effort: not empty, missing or no permission all
/// leave it as it is, so cleanup never changes the caller's result.
pub fn remove_dir_if_empty(path: &Path) {
    let _ = fs::remove_dir(path);
}

/// Bytes the current user can still write on the volume holding `dir`: `statvfs`, or more when
/// APFS reports purgeable space (local snapshots, caches) it frees for an important write.
#[cfg(target_os = "macos")]
pub fn available_space(dir: &Path) -> std::io::Result<u64> {
    let free = statvfs_available(dir)?;

    Ok(important_usage_capacity(dir).map_or(free, |important| important.max(free)))
}

/// Free bytes the current user can write on the volume holding `dir`, per `statvfs`.
#[cfg(target_os = "macos")]
fn statvfs_available(dir: &Path) -> std::io::Result<u64> {
    use std::ffi::CString;
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt;

    let path = CString::new(dir.as_os_str().as_bytes())?;
    let mut stats = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is NUL-terminated and outlives the call; `stats` is valid for writes of a
    // whole `statvfs`.
    if unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `statvfs` returned 0, so it filled `stats`.
    let stats = unsafe { stats.assume_init() };

    Ok(u64::from(stats.f_bavail).saturating_mul(stats.f_frsize))
}

/// The volume's `NSURLVolumeAvailableCapacityForImportantUsageKey`, purgeable space included;
/// `None` when the volume does not report it.
#[cfg(target_os = "macos")]
fn important_usage_capacity(dir: &Path) -> Option<u64> {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{
        NSArray, NSNumber, NSString, NSURLVolumeAvailableCapacityForImportantUsageKey, NSURL,
    };

    let path = dir.to_str()?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        // SAFETY: a Foundation string constant, valid for the whole program.
        let key = unsafe { NSURLVolumeAvailableCapacityForImportantUsageKey };
        let values = url
            .resourceValuesForKeys_error(&NSArray::from_slice(&[key]))
            .ok()?;
        let capacity = values.objectForKey(key)?.downcast::<NSNumber>().ok()?;

        u64::try_from(capacity.longLongValue()).ok()
    })
}

/// Bytes the current user can still write on the volume holding `dir` (`GetDiskFreeSpaceExW`,
/// which honors disk quotas).
#[cfg(target_os = "windows")]
pub fn available_space(dir: &Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut available = 0u64;
    // SAFETY: `wide` is NUL-terminated and outlives the call; `available` is a valid out pointer
    // and the other two outputs are not requested.
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut available as *mut u64),
            None,
            None,
        )
    }
    .map_err(std::io::Error::from)?;

    Ok(available)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn copy_dir_copies_nested_files_and_empty_folders() {
        let root = tempdir().unwrap();
        let src = root.path().join("src");
        fs::create_dir_all(src.join("ab/cd")).unwrap();
        fs::create_dir_all(src.join("empty")).unwrap();
        fs::write(src.join("top.txt"), b"top").unwrap();
        fs::write(src.join("ab/cd/deep.png"), b"png").unwrap();

        let dst = root.path().join("dst");
        assert_eq!(copy_dir(&src, &dst).unwrap(), 2);
        assert_eq!(fs::read(dst.join("top.txt")).unwrap(), b"top");
        assert_eq!(fs::read(dst.join("ab/cd/deep.png")).unwrap(), b"png");
        assert!(dst.join("empty").is_dir());
    }

    #[test]
    fn copy_dir_of_a_missing_folder_copies_nothing() {
        let root = tempdir().unwrap();
        let dst = root.path().join("dst");

        assert_eq!(copy_dir(&root.path().join("gone"), &dst).unwrap(), 0);
        assert!(!dst.exists());
    }

    #[test]
    fn copy_dir_filtered_skips_rejected_relative_paths() {
        let root = tempdir().unwrap();
        let src = root.path().join("src");
        fs::create_dir_all(src.join("db")).unwrap();
        fs::write(src.join("db/live.db-wal"), b"wal").unwrap();
        fs::write(src.join("db/keep.txt"), b"keep").unwrap();

        let dst = root.path().join("dst");
        let copied =
            copy_dir_filtered(&src, &dst, &|rel| rel != Path::new("db/live.db-wal")).unwrap();

        assert_eq!(copied, 1);
        assert!(dst.join("db/keep.txt").exists());
        assert!(!dst.join("db/live.db-wal").exists());
    }

    #[cfg(unix)]
    #[test]
    fn copy_dir_skips_symbolic_links() {
        let root = tempdir().unwrap();
        let outside = root.path().join("private.txt");
        fs::write(&outside, b"secret").unwrap();
        let outside_dir = root.path().join("private");
        fs::create_dir_all(&outside_dir).unwrap();
        fs::write(outside_dir.join("x.txt"), b"x").unwrap();
        let src = root.path().join("src");
        fs::create_dir_all(src.join("ab")).unwrap();
        fs::write(src.join("ab/ab.png"), b"png").unwrap();
        std::os::unix::fs::symlink(&outside, src.join("ab/cd.png")).unwrap();
        std::os::unix::fs::symlink(&outside_dir, src.join("linked")).unwrap();

        let dst = root.path().join("dst");
        assert_eq!(copy_dir(&src, &dst).unwrap(), 1);
        assert!(dst.join("ab/ab.png").exists());
        assert!(!dst.join("ab/cd.png").exists());
        assert!(!dst.join("linked").exists());
    }

    #[cfg(unix)]
    #[test]
    fn copy_dir_strict_refuses_a_link() {
        let root = tempdir().unwrap();
        let outside = root.path().join("private.txt");
        fs::write(&outside, b"secret").unwrap();
        let src = root.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("a.png"), b"png").unwrap();
        std::os::unix::fs::symlink(&outside, src.join("b.png")).unwrap();

        assert!(copy_dir_strict(&src, &root.path().join("dst")).is_err());
        fs::remove_file(src.join("b.png")).unwrap();
        assert_eq!(copy_dir_strict(&src, &root.path().join("dst2")).unwrap(), 1);
    }

    #[test]
    fn dir_size_sums_nested_files_and_counts_a_missing_folder_as_zero() {
        let root = tempdir().unwrap();
        let nested = root.path().join("resources").join("images");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.path().join("settings.json"), b"12345").unwrap();
        fs::write(nested.join("a.png"), b"1234567890").unwrap();

        assert_eq!(dir_size(root.path()).unwrap(), 15);
        assert_eq!(dir_size(&root.path().join("gone")).unwrap(), 0);
    }

    #[test]
    fn remove_dir_if_empty_keeps_a_folder_with_files() {
        let root = tempdir().unwrap();
        let full = root.path().join("full");
        let empty = root.path().join("empty");
        fs::create_dir_all(&full).unwrap();
        fs::create_dir_all(&empty).unwrap();
        fs::write(full.join("a"), b"a").unwrap();

        remove_dir_if_empty(&full);
        remove_dir_if_empty(&empty);
        remove_dir_if_empty(&root.path().join("gone"));

        assert!(full.is_dir());
        assert!(!empty.exists());
    }
}
