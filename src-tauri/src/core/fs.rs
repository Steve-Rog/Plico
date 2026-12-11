//! Folder helpers shared by storage relocation, backup import and the EcoPaste data migration.
//!
//! One policy for every recursive walk: only regular files and folders are followed. A symbolic
//! link, a Windows junction or any other special file is never followed, because copying it would
//! copy whatever it points at, possibly outside the data folder: backup import and the EcoPaste
//! migration skip it (with a log line), the data folder move refuses it ([`copy_dir_strict`]),
//! since that caller deletes the source afterwards.

use std::ffi::OsStr;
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

/// A real folder under the data root that a cleanup lists and deletes files from.
///
/// The data root is writable by the user, and an elevated Plico (administrator launch) runs the
/// same cleanups: a link or junction anywhere between the root and the folder would turn "delete
/// the unreferenced files here" into deleting files in a folder only administrators can change.
/// So every folder below the root must be a real folder, and the path used afterwards starts from
/// the path of the root folder actually opened (no link left in it). On Windows the root and each
/// of those folders also stay open without delete sharing until the value is dropped, so none of
/// them can be renamed or replaced in the meantime (an open folder also keeps its parents from
/// being renamed).
///
/// A folder kept open can still be emptied and turned into a junction where it stands, so nothing
/// is deleted by path alone: [`Self::remove_file`], [`Self::remove_empty_dir`] and
/// [`Self::remove_if_empty`] open the entry itself (a link as the link), check that the file system
/// puts it exactly at the expected path, and delete through that handle. Enter subfolders with
/// [`Self::child`] while the parent value is alive.
pub struct PinnedDir {
    path: PathBuf,
    pins: Vec<DirPin>,
}

#[cfg(target_os = "windows")]
type DirPin = fs::File;
#[cfg(not(target_os = "windows"))]
type DirPin = ();

impl PinnedDir {
    /// Opens `dir`, which must be `root` or under it. `Ok(None)` when it (or a folder on the way)
    /// does not exist; an error when a step is a link, a junction or not a folder, or when `dir` is
    /// not under `root`.
    pub fn open(root: &Path, dir: &Path) -> std::io::Result<Option<Self>> {
        let relative = dir.strip_prefix(root).map_err(|_| {
            std::io::Error::new(
                ErrorKind::InvalidInput,
                format!("{dir:?} is not under {root:?}"),
            )
        })?;
        let Some((mut path, root_pin)) = pin_root(root)? else {
            return Ok(None);
        };

        let mut pins = vec![root_pin];
        for component in relative.components() {
            let std::path::Component::Normal(name) = component else {
                return Err(std::io::Error::new(
                    ErrorKind::InvalidInput,
                    format!("{dir:?} is not a plain path under {root:?}"),
                ));
            };
            path.push(name);
            let Some(pin) = pin_real_dir(&path)? else {
                return Ok(None);
            };
            pins.push(pin);
        }

        Ok(Some(Self { path, pins }))
    }

    /// The folder's path, free of links: list it, but delete through the methods below.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The subfolder `name`, opened like [`Self::open`]: `Ok(None)` when missing, an error when it
    /// is a link, a junction or not a folder.
    pub fn child(&self, name: &OsStr) -> std::io::Result<Option<Self>> {
        let path = self.path.join(name);
        let Some(pin) = pin_real_dir(&path)? else {
            return Ok(None);
        };

        Ok(Some(Self {
            path,
            pins: vec![pin],
        }))
    }

    /// Deletes the file (or link) `name` in this folder; `Ok(false)` when it is missing. An error
    /// when it is a folder or no longer sits in this folder (a junction appeared on the way).
    pub fn remove_file(&self, name: &OsStr) -> std::io::Result<bool> {
        delete_entry(&self.path.join(name), false)
    }

    /// Removes the subfolder `name` when it is empty, best effort like [`remove_dir_if_empty`]:
    /// drop its [`PinnedDir`] first.
    pub fn remove_empty_dir(&self, name: &OsStr) {
        let _ = delete_entry(&self.path.join(name), true);
    }

    /// Removes this folder when it is empty, best effort, while the folders above it stay open.
    pub fn remove_if_empty(mut self) {
        self.pins.pop();
        let _ = delete_entry(&self.path, true);
    }
}

/// Opens the data root, following a link to it (where the data lives is the user's choice), keeps
/// it open without delete sharing and returns the path of the folder actually opened, free of
/// links. While it is open neither the root nor a parent can be renamed or replaced, so paths built
/// on it keep pointing at it.
#[cfg(target_os = "windows")]
fn pin_root(root: &Path) -> std::io::Result<Option<(PathBuf, DirPin)>> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    let handle = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
        .open(root)
    {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    check_real_dir(root, &handle.metadata()?)?;
    let path = final_path(&handle)?;

    Ok(Some((path, handle)))
}

/// The root's canonical path; nothing needs to stay open (see the non-Windows [`pin_real_dir`]).
#[cfg(not(target_os = "windows"))]
fn pin_root(root: &Path) -> std::io::Result<Option<(PathBuf, DirPin)>> {
    match fs::canonicalize(root) {
        Ok(path) => Ok(Some((path, ()))),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Opens the folder itself (a link or junction is opened as the link, not followed), checks it is
/// a real folder at exactly `path`, and keeps it open without delete sharing so it cannot be
/// renamed or replaced.
#[cfg(target_os = "windows")]
fn pin_real_dir(path: &Path) -> std::io::Result<Option<DirPin>> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    let handle = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)
        .open(path)
    {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    check_real_dir(path, &handle.metadata()?)?;
    check_final_path(path, &handle)?;

    Ok(Some(handle))
}

/// Checks the folder is a real one; macOS Plico never runs with more rights than the user, so
/// nothing needs to stay open.
#[cfg(not(target_os = "windows"))]
fn pin_real_dir(path: &Path) -> std::io::Result<Option<DirPin>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => check_real_dir(path, &metadata).map(Some),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// A real folder: not a file, and not a symbolic link or (on Windows) a junction or other
/// name-surrogate reparse point. OneDrive placeholders and similar reparse points are real.
fn check_real_dir(path: &Path, metadata: &fs::Metadata) -> std::io::Result<()> {
    if metadata.is_dir() && !metadata.file_type().is_symlink() {
        return Ok(());
    }

    Err(std::io::Error::new(
        ErrorKind::InvalidData,
        format!("{path:?} is a link or not a folder"),
    ))
}

/// Deletes the entry at `path` through a handle to the entry itself (a link is opened, and
/// deleted, as the link): only when the file system puts it exactly at `path`, so a junction that
/// appeared on the way since the folder was checked makes it refuse. `directory` says whether a
/// folder (removed only when empty) or a file is expected. `Ok(false)` when missing.
#[cfg(target_os = "windows")]
fn delete_entry(path: &Path, directory: bool) -> std::io::Result<bool> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{BOOLEAN, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };

    let mut flags = FILE_FLAG_OPEN_REPARSE_POINT.0;
    if directory {
        flags |= FILE_FLAG_BACKUP_SEMANTICS.0;
    }
    let handle = match fs::OpenOptions::new()
        .access_mode(DELETE.0 | FILE_READ_ATTRIBUTES.0)
        .custom_flags(flags)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0)
        .open(path)
    {
        Ok(handle) => handle,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    // A real folder is never deleted as a file; a link (to a file or a folder) may go either way,
    // since only the link itself is deleted.
    let metadata = handle.metadata()?;
    if !directory && metadata.is_dir() {
        return Err(std::io::Error::new(
            ErrorKind::InvalidData,
            format!("{path:?} is a folder"),
        ));
    }
    check_final_path(path, &handle)?;

    let info = FILE_DISPOSITION_INFO {
        DeleteFile: BOOLEAN(1),
    };
    // SAFETY: the handle is open with DELETE access for the whole call and `info` is a valid
    // FILE_DISPOSITION_INFO of the size passed; the entry goes when the handle closes.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(handle.as_raw_handle() as isize),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    }
    .map_err(std::io::Error::other)?;

    Ok(true)
}

/// Deletes the entry by path; macOS Plico never runs with more rights than the user.
#[cfg(not(target_os = "windows"))]
fn delete_entry(path: &Path, directory: bool) -> std::io::Result<bool> {
    let result = if directory {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}

/// Fails unless the file system reports the open `file` at exactly `expected` (letter case aside).
#[cfg(target_os = "windows")]
fn check_final_path(expected: &Path, file: &fs::File) -> std::io::Result<()> {
    let actual = final_path(file)?;
    if actual
        .as_os_str()
        .eq_ignore_ascii_case(expected.as_os_str())
    {
        return Ok(());
    }

    Err(std::io::Error::new(
        ErrorKind::InvalidData,
        format!("{expected:?} resolves to {actual:?}"),
    ))
}

/// The normalized `\\?\` path of an open file or folder, as the file system reports it.
#[cfg(target_os = "windows")]
fn final_path(file: &fs::File) -> std::io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{GetFinalPathNameByHandleW, FILE_NAME_NORMALIZED};

    let handle = HANDLE(file.as_raw_handle() as isize);
    let mut buffer = vec![0u16; 512];
    loop {
        // SAFETY: the handle is open for the whole call and the buffer is a valid mutable slice;
        // the result is the length written, or the size needed (with the NUL) when too small.
        // `FILE_NAME_NORMALIZED` is 0, as is `VOLUME_NAME_DOS`: a `\\?\C:\...` path.
        let len = unsafe { GetFinalPathNameByHandleW(handle, &mut buffer, FILE_NAME_NORMALIZED) }
            as usize;
        if len == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if len < buffer.len() {
            return Ok(PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len])));
        }
        buffer.resize(len, 0);
    }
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

/// Test helper: makes `link` a link to the folder `target`: a junction on Windows (any user can
/// make one, like an attacker without administrator rights), a symbolic link elsewhere.
#[cfg(test)]
pub(crate) fn link_dir(target: &Path, link: &Path) {
    #[cfg(target_os = "windows")]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "mklink /J failed");
    }
    #[cfg(not(target_os = "windows"))]
    std::os::unix::fs::symlink(target, link).unwrap();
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

    #[test]
    fn pinned_dir_opens_real_folders_under_the_root() {
        let root = tempdir().unwrap();
        let dir = root.path().join("resources").join("link-previews");
        fs::create_dir_all(dir.join("ab")).unwrap();

        let pinned = PinnedDir::open(root.path(), &dir).unwrap().unwrap();
        assert_eq!(
            pinned.path(),
            fs::canonicalize(root.path())
                .unwrap()
                .join("resources")
                .join("link-previews")
        );
        assert!(pinned.child("ab".as_ref()).unwrap().is_some());
        assert!(pinned.child("gone".as_ref()).unwrap().is_none());
        assert!(PinnedDir::open(root.path(), &root.path().join("gone"))
            .unwrap()
            .is_none());
        assert!(PinnedDir::open(root.path(), root.path()).unwrap().is_some());
    }

    #[test]
    fn pinned_dir_refuses_links_at_any_level_and_paths_outside_the_root() {
        let root = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::create_dir_all(outside.path().join("images").join("ab")).unwrap();
        fs::create_dir_all(root.path().join("real")).unwrap();
        link_dir(outside.path(), &root.path().join("resources"));
        link_dir(outside.path(), &root.path().join("real").join("shard"));

        let through_link = root.path().join("resources").join("images");
        assert!(PinnedDir::open(root.path(), &through_link).is_err());
        assert!(PinnedDir::open(root.path(), &root.path().join("resources")).is_err());
        let real = PinnedDir::open(root.path(), &root.path().join("real"))
            .unwrap()
            .unwrap();
        assert!(real.child("shard".as_ref()).is_err());
        assert!(PinnedDir::open(root.path(), outside.path()).is_err());
        assert!(PinnedDir::open(root.path(), &root.path().join("real").join("..")).is_err());
        assert!(outside.path().join("images").join("ab").is_dir());
    }

    /// A data root that is itself a link is followed (the user may keep the data elsewhere), and
    /// the path is the real folder it points at.
    #[test]
    fn pinned_dir_resolves_a_linked_root_to_the_real_folder() {
        let base = tempdir().unwrap();
        let real = base.path().join("real");
        fs::create_dir_all(real.join("resources")).unwrap();
        let root = base.path().join("linked-root");
        link_dir(&real, &root);

        let pinned = PinnedDir::open(&root, &root.join("resources"))
            .unwrap()
            .unwrap();
        assert_eq!(
            pinned.path(),
            fs::canonicalize(&real).unwrap().join("resources")
        );
    }

    #[test]
    fn pinned_dir_deletes_files_and_empty_folders() {
        let root = tempdir().unwrap();
        let dir = root.path().join("resources");
        fs::create_dir_all(dir.join("ab").join("cd")).unwrap();
        fs::write(dir.join("ab").join("a.png"), b"x").unwrap();
        let pinned = PinnedDir::open(root.path(), &dir).unwrap().unwrap();
        let shard = pinned.child("ab".as_ref()).unwrap().unwrap();

        assert!(shard.remove_file("a.png".as_ref()).unwrap());
        assert!(!shard.remove_file("a.png".as_ref()).unwrap());
        assert!(shard.remove_file("cd".as_ref()).is_err());
        shard.remove_empty_dir("cd".as_ref());
        drop(shard);
        pinned.remove_empty_dir("ab".as_ref());
        pinned.remove_if_empty();

        assert!(!dir.exists());
        assert!(root.path().is_dir());
    }

    /// A folder emptied and turned into a junction after it was opened: deletes through it are
    /// refused, because the entry is no longer where the folder was.
    #[cfg(target_os = "windows")]
    #[test]
    fn pinned_dir_refuses_deletes_through_a_folder_turned_into_a_junction() {
        let root = tempdir().unwrap();
        let outside = tempdir().unwrap();
        fs::write(outside.path().join("victim.dll"), b"x").unwrap();
        fs::create_dir_all(outside.path().join("empty")).unwrap();
        link_dir(outside.path(), &root.path().join("swapped"));
        let swapped = PinnedDir {
            path: fs::canonicalize(root.path()).unwrap().join("swapped"),
            pins: Vec::new(),
        };

        assert!(swapped.remove_file("victim.dll".as_ref()).is_err());
        swapped.remove_empty_dir("empty".as_ref());

        assert!(outside.path().join("victim.dll").exists());
        assert!(outside.path().join("empty").is_dir());
    }

    /// While open, neither the folder nor a parent can be renamed and replaced by a junction.
    #[cfg(target_os = "windows")]
    #[test]
    fn pinned_dir_keeps_the_folder_and_its_parents_in_place() {
        let root = tempdir().unwrap();
        let dir = root.path().join("resources").join("link-previews");
        fs::create_dir_all(&dir).unwrap();

        let pinned = PinnedDir::open(root.path(), &dir).unwrap().unwrap();
        assert!(fs::rename(&dir, root.path().join("moved")).is_err());
        assert!(fs::rename(root.path().join("resources"), root.path().join("moved")).is_err());

        drop(pinned);
        fs::rename(root.path().join("resources"), root.path().join("moved")).unwrap();
    }
}
