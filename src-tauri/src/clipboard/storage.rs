//! Images on disk: originals and thumbnails, sharded by content hash.
//!
//! Layout (`content` stores the file name `<hash>.png`; the shard folder is derived here, not
//! stored):
//! ```text
//! <app_local_data>/resources/clipboard-images/
//!   origin/<hash[..2]>/<hash>.png       original (PNG), written on copy
//!   thumbnails/<hash[..2]>/<hash>.png   thumbnail (PNG, longest side <= THUMBNAIL_MAX), made
//!                                       when a list card first asks for it
//!   file-thumbnails/<p[..2]>/<p>-<v>.png thumbnail of a copied image file (files item), see
//!                                       `file_thumbnail`
//! ```
//! The file name is the blake3 of the PNG bytes: copying the same image again → same bytes → same
//! name, so writing is idempotent, and it matches the dedup fingerprint (an image's
//! `content_hash` hashes the PNG bytes).
//! 256 subfolders by the first 2 hex chars of the hash, so one folder never gets huge.
//!
//! Thumbnail decode/scale/encode is off the copy hot path: `store` only writes the original, and
//! [`ImageStore::ensure_thumbnail`] makes and caches the thumbnail the first time it is needed.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use super::blob::{blake3_hex, write_if_absent};
use anyhow::Context;
use clipboard_rs::common::{RustImage, RustImageData};
use tauri::AppHandle;

use super::payload::ImagePayload;
use crate::core::fs::{remove_dir_if_empty, PinnedDir};
use crate::core::sync::RwLockExt;
use crate::core::{AppError, Result};

/// Longest thumbnail side in pixels. Only for list previews: sharp enough is enough. Smaller
/// images are scaled up to it; the vertical list reserves a card's height from this
/// (`THUMBNAIL_MAX_SIDE` in `src/constants/`).
pub(super) const THUMBNAIL_MAX: u32 = 300;

/// Clipboard image folder name, under `core::paths::resources_dir` (next to `app-icons`).
const IMAGES_DIR: &str = "clipboard-images";
const ORIGIN_DIR: &str = "origin";
const THUMBNAILS_DIR: &str = "thumbnails";
/// Thumbnails of copied image files; a cache the backup leaves out (see `backup::container`).
pub const FILE_THUMBNAILS_DIR: &str = "file-thumbnails";

/// The result of storing one image, used by ingest to fill the `ClipboardItem`.
pub struct StoredImage {
    /// Stored `content`: the image file name `<hash>.png` (without the shard folder).
    pub file_name: String,
    pub width: i64,
    pub height: i64,
    /// Size of the original in bytes.
    pub size: i64,
}

/// Image store: owns the `resources/clipboard-images` root under the app data dir.
/// Kept in Tauri `State`, shared by the watcher thread and the commands.
#[derive(Clone)]
pub struct ImageStore {
    images_root: Arc<RwLock<PathBuf>>,
}

impl ImageStore {
    /// Resolves `<app_local_data>/resources/clipboard-images` from the `AppHandle` as the root.
    pub fn new(app: &AppHandle) -> Result<Self> {
        let images_root = crate::core::paths::resources_dir(app)?.join(IMAGES_DIR);
        Ok(Self {
            images_root: Arc::new(RwLock::new(images_root)),
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test(images_root: PathBuf) -> Self {
        Self {
            images_root: Arc::new(RwLock::new(images_root)),
        }
    }

    /// Rebinds to the current data root; called by the storage commands after the data dir moves.
    pub fn rebase(&self, app: &AppHandle) -> Result<()> {
        let next = crate::core::paths::resources_dir(app)?.join(IMAGES_DIR);
        *self.images_root.write_or_recover() = next;
        Ok(())
    }

    /// Writes the original and returns a [`StoredImage`]. Existing files are skipped (idempotent).
    ///
    /// The thumbnail is **not made here**: it is off the copy hot path and made on demand by
    /// [`Self::ensure_thumbnail`] when a list card first asks for it. Copying only hashes and writes the
    /// original, so big images never stall.
    pub fn store(&self, image: &ImagePayload) -> Result<StoredImage> {
        let content_digest = blake3_hex(&image.bytes);
        let file_name = format!("{content_digest}.png");

        let origin_path = self.shard_path(ORIGIN_DIR, &file_name)?;
        write_if_absent(&origin_path, &image.bytes, "image")?;

        Ok(StoredImage {
            file_name,
            width: i64::from(image.width),
            height: i64::from(image.height),
            size: image.bytes.len() as i64,
        })
    }

    /// Makes sure the thumbnail exists and returns its absolute path: returned as is when present,
    /// otherwise read original → decode → scale → encode PNG → write.
    ///
    /// Called through `view::ensure_list_thumbnail` when a listed card has no thumbnail yet. Making
    /// it on the read side moves the work off the copy path and, since the file exists before the
    /// path is returned, the frontend never loads a half-written file.
    pub fn ensure_thumbnail(&self, file_name: &str) -> Result<PathBuf> {
        let thumb_path = self.thumbnail_path(file_name)?;
        if thumb_path.exists() {
            return Ok(thumb_path);
        }

        let origin_path = self.origin_path(file_name)?;
        let origin_bytes = std::fs::read(&origin_path)
            .with_context(|| format!("failed to read origin image {origin_path:?}"))?;
        let thumb_bytes = encode_thumbnail(&origin_bytes)?;
        write_if_absent(&thumb_path, &thumb_bytes, "image")?;
        Ok(thumb_path)
    }

    /// Deletes an image's original and thumbnail. The thumbnail is lazy and may not exist; missing
    /// files count as success (idempotent).
    /// Shard folders left empty (`origin/<ab>`, `thumbnails/<ab>`) are removed too.
    ///
    /// Precondition: the DB holds at most one row for the image (the dedup fingerprint comes from
    /// the PNG bytes and the file name is that hash), so once the row is gone the file is an
    /// orphan and can go, no reference count. Other IO errors go up for the caller to log.
    ///
    /// A name that is not `<hex hash>.png` (bad or hostile data, e.g. from an imported backup)
    /// deletes nothing: it is logged and counts as success, so it never reaches the filesystem.
    pub fn remove(&self, file_name: &str) -> Result<()> {
        let (Ok(origin), Ok(thumb)) = (self.origin_path(file_name), self.thumbnail_path(file_name))
        else {
            log::warn!(
                "skip removing image with an invalid file name ({} bytes)",
                file_name.len()
            );
            return Ok(());
        };
        remove_if_present(&origin)?;
        remove_if_present(&thumb)?;
        // A shard folder may be shared with other images of the same prefix: only an empty one
        // goes.
        for shard in [origin.parent(), thumb.parent()].into_iter().flatten() {
            remove_dir_if_empty(shard);
        }
        Ok(())
    }

    /// Deletes image files (originals and thumbnails) that no image item references any more and
    /// that were last modified more than `min_age` ago. Such files are left behind when the app is
    /// killed during the undo window of a delete. Returns (files removed, bytes freed).
    ///
    /// `min_age` protects a capture that wrote its file but has not inserted its row yet. `data_root`
    /// is the data folder the image folder must be inside of, with no link on the way.
    pub fn sweep_orphans(
        &self,
        data_root: &Path,
        referenced: &std::collections::HashSet<String>,
        min_age: std::time::Duration,
    ) -> Result<(usize, u64)> {
        let root = self.images_root();
        let mut removed = 0usize;
        let mut freed = 0u64;
        for kind_dir in [ORIGIN_DIR, THUMBNAILS_DIR] {
            let (files, bytes) = sweep_unreferenced(
                data_root,
                &root.join(kind_dir),
                |name| referenced.contains(name),
                min_age,
            )?;
            removed += files;
            freed += bytes;
        }

        Ok((removed, freed))
    }

    /// Deletes file thumbnails whose path key (the name before `-`) is not in `referenced` and
    /// that are older than `min_age`. Returns (files, bytes). `data_root` as in
    /// [`Self::sweep_orphans`].
    pub(super) fn sweep_file_thumbnails(
        &self,
        data_root: &Path,
        referenced: &std::collections::HashSet<String>,
        min_age: std::time::Duration,
    ) -> Result<(usize, u64)> {
        sweep_unreferenced(
            data_root,
            &self.images_root().join(FILE_THUMBNAILS_DIR),
            |name| referenced.contains(file_thumbnail_key(name)),
            min_age,
        )
    }

    /// Deletes the thumbnails of a copied image file whose name starts with `<path_key>-`, except
    /// `keep`, and the shard folder when left empty; nothing there is a success.
    pub(super) fn remove_file_thumbnails(&self, path_key: &str, keep: Option<&str>) -> Result<()> {
        let shard = self
            .images_root()
            .join(FILE_THUMBNAILS_DIR)
            .join(shard_dir(path_key));
        let Ok(entries) = std::fs::read_dir(&shard) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if file_thumbnail_key(&name) != path_key || keep == Some(name.as_str()) {
                continue;
            }
            remove_if_present(&entry.path())?;
        }
        remove_dir_if_empty(&shard);
        Ok(())
    }

    /// Absolute path of the thumbnail of a copied image file from its file name
    /// `<path key>-<version>.png` (see `file_thumbnail`). The name is always built by Plico from
    /// hashes, never read from stored `content`, so it skips the image-name check.
    pub(super) fn file_thumbnail_path(&self, file_name: &str) -> PathBuf {
        self.shard_join(FILE_THUMBNAILS_DIR, file_name)
    }

    /// Absolute path of the original from the file name (shard from its first 2 chars). For
    /// writeback/paste. A name that is not `<hex hash>.png` is refused, so stored `content` can
    /// never point outside the image folder.
    pub fn origin_path(&self, file_name: &str) -> Result<PathBuf> {
        self.shard_path(ORIGIN_DIR, file_name)
    }

    /// Absolute path of the thumbnail from the file name. For frontend previews. Refuses the same
    /// names as [`Self::origin_path`].
    pub fn thumbnail_path(&self, file_name: &str) -> Result<PathBuf> {
        self.shard_path(THUMBNAILS_DIR, file_name)
    }

    /// Folder of the image originals (sharded), for the resource cache clean.
    pub fn origin_dir(&self) -> PathBuf {
        self.images_root().join(ORIGIN_DIR)
    }

    /// Folder of the image thumbnails (sharded), for the resource cache clean.
    pub fn thumbnails_dir(&self) -> PathBuf {
        self.images_root().join(THUMBNAILS_DIR)
    }

    /// `<root>/<kind_dir>/<shard>/<file_name>` for a validated image file name.
    fn shard_path(&self, kind_dir: &str, file_name: &str) -> Result<PathBuf> {
        validate_image_file_name(file_name)?;

        Ok(self.shard_join(kind_dir, file_name))
    }

    /// `<root>/<kind_dir>/<shard>/<file_name>` with no check: only for names Plico built itself.
    fn shard_join(&self, kind_dir: &str, file_name: &str) -> PathBuf {
        self.images_root()
            .join(kind_dir)
            .join(shard_dir(shard_key(file_name)))
            .join(file_name)
    }

    fn images_root(&self) -> PathBuf {
        self.images_root.read_or_recover().clone()
    }
}

/// Checks an image file name: `<hex hash>.png`, the only shape [`ImageStore::store`] writes (the
/// hash is the blake3 of the PNG bytes). Anything else (separators, parent references, absolute
/// paths, other characters) is refused before it can reach the filesystem.
pub fn validate_image_file_name(file_name: &str) -> Result<()> {
    let valid = super::blob::is_hash_png_name(file_name);

    if !valid {
        log::warn!("invalid image file name ({} bytes)", file_name.len());
        return Err(AppError::user(crate::i18n::commands::Key::DragImageMissing));
    }
    Ok(())
}

/// Shard folder name: the first 2 characters of the source (a hash is always hex, so 2 exist);
/// an abnormally short string falls back to `00`, so there is always one shard level.
fn shard_dir(src: &str) -> &str {
    src.get(..2).unwrap_or("00")
}

/// The path key of a file thumbnail name `<path key>-<version>.png`.
fn file_thumbnail_key(file_name: &str) -> &str {
    file_name.split('-').next().unwrap_or(file_name)
}

/// The shard source (the hash itself) from the file name `<hash>.png`.
fn shard_key(file_name: &str) -> &str {
    file_name.split('.').next().unwrap_or(file_name)
}

/// Deletes the files of the shard folders under `dir` that `is_referenced` rejects and that were
/// last modified more than `min_age` ago; shard folders left empty go too. Returns (files
/// removed, bytes freed); a missing `dir` is nothing to do.
///
/// `dir` and its shards must be real folders under the data root `root` ([`PinnedDir`]): a link
/// or junction there skips the folder or that shard with a log line, so an elevated Plico never
/// deletes files it was pointed at outside the data folder.
fn sweep_unreferenced(
    root: &Path,
    dir: &Path,
    is_referenced: impl Fn(&str) -> bool,
    min_age: std::time::Duration,
) -> Result<(usize, u64)> {
    let now = std::time::SystemTime::now();
    let mut removed = 0usize;
    let mut freed = 0u64;

    let dir = match PinnedDir::open(root, dir) {
        Ok(Some(dir)) => dir,
        Ok(None) => return Ok((0, 0)),
        Err(err) => {
            log::warn!("image sweep skipped a folder: {err}");
            return Ok((0, 0));
        }
    };
    let Ok(shards) = std::fs::read_dir(dir.path()) else {
        return Ok((0, 0));
    };
    for shard in shards.flatten() {
        // Files are not shards; a link goes on to `child`, which refuses it with a log line.
        if shard.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let entry_name = shard.file_name();
        let shard = match dir.child(&entry_name) {
            Ok(Some(shard)) => shard,
            Ok(None) => continue,
            Err(err) => {
                log::warn!("image sweep skipped a shard: {err}");
                continue;
            }
        };
        let files = std::fs::read_dir(shard.path())
            .with_context(|| format!("failed to read {:?}", shard.path()))?;
        for file in files.flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            let Ok(meta) = file.metadata() else { continue };
            if !meta.is_file() || is_referenced(&name) {
                continue;
            }
            let age = meta
                .modified()
                .ok()
                .and_then(|modified| now.duration_since(modified).ok());
            if age.is_none_or(|age| age < min_age) {
                continue;
            }

            let path = shard.path().join(file.file_name());
            if !shard
                .remove_file(&file.file_name())
                .with_context(|| format!("failed to remove image {path:?}"))?
            {
                continue;
            }
            removed += 1;
            freed += meta.len();
        }
        drop(shard);
        dir.remove_empty_dir(&entry_name);
    }

    Ok((removed, freed))
}

/// Deletes a file; a missing file is a silent success (idempotent); other IO errors go up.
fn remove_if_present(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(AppError::from(
            anyhow::Error::new(err).context(format!("failed to remove image {path:?}")),
        )),
    }
}

/// Decodes the original PNG bytes → makes a thumbnail (longest side <= [`THUMBNAIL_MAX`], same
/// ratio) → encodes PNG again.
fn encode_thumbnail(png_bytes: &[u8]) -> Result<Vec<u8>> {
    let image = RustImageData::from_bytes(png_bytes).map_err(AppError::clipboard)?;
    let thumb = image
        .thumbnail(THUMBNAIL_MAX, THUMBNAIL_MAX)
        .map_err(AppError::clipboard)?;
    Ok(thumb
        .to_png()
        .map_err(AppError::clipboard)?
        .get_bytes()
        .to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Makes a solid-color PNG with the image crate as test input.
    fn sample_png(w: u32, h: u32) -> Vec<u8> {
        use std::io::Cursor;
        let buf = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255]));
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(buf)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    fn temp_store() -> (tempdir_guard::TempDir, ImageStore) {
        let dir = tempdir_guard::TempDir::new();
        let store = ImageStore::for_test(dir.path().join("resources").join("clipboard-images"));
        (dir, store)
    }

    #[test]
    fn orphan_sweep_removes_only_old_unreferenced_files() {
        let (dir, store) = temp_store();
        let image = |w| ImagePayload {
            bytes: sample_png(w, 8),
            width: w,
            height: 8,
        };
        let kept = store.store(&image(8)).unwrap();
        let orphan = store.store(&image(16)).unwrap();
        store.ensure_thumbnail(&orphan.file_name).unwrap();
        let referenced: std::collections::HashSet<String> =
            [kept.file_name.clone()].into_iter().collect();

        // Fresh files are protected by the minimum age.
        let (removed, _) = store
            .sweep_orphans(dir.path(), &referenced, std::time::Duration::from_secs(600))
            .unwrap();
        assert_eq!(removed, 0);
        assert!(store.origin_path(&orphan.file_name).unwrap().exists());

        let (removed, freed) = store
            .sweep_orphans(dir.path(), &referenced, std::time::Duration::ZERO)
            .unwrap();
        assert_eq!(removed, 2);
        assert!(freed > 0);
        assert!(!store.origin_path(&orphan.file_name).unwrap().exists());
        assert!(!store.thumbnail_path(&orphan.file_name).unwrap().exists());
        assert!(store.origin_path(&kept.file_name).unwrap().exists());
    }

    /// A junction shard or image folder (any user can make one in the data folder) never makes the
    /// sweep delete the files it points at.
    #[test]
    fn orphan_sweep_never_follows_links_out_of_the_data_root() {
        let (dir, store) = temp_store();
        let outside = tempdir_guard::TempDir::new();
        let victim_shard = outside.path().join("ab");
        std::fs::create_dir_all(&victim_shard).unwrap();
        std::fs::write(victim_shard.join("victim.dll"), b"x").unwrap();
        std::fs::write(outside.path().join("top.dll"), b"x").unwrap();
        let none = std::collections::HashSet::new();

        std::fs::create_dir_all(store.origin_dir()).unwrap();
        crate::core::fs::link_dir(&victim_shard, &store.origin_dir().join("cd"));
        assert_eq!(
            store
                .sweep_orphans(dir.path(), &none, std::time::Duration::ZERO)
                .unwrap(),
            (0, 0)
        );

        crate::core::fs::link_dir(outside.path(), &store.thumbnails_dir());
        assert_eq!(
            store
                .sweep_orphans(dir.path(), &none, std::time::Duration::ZERO)
                .unwrap(),
            (0, 0)
        );
        assert!(victim_shard.join("victim.dll").exists());
        assert!(outside.path().join("top.dll").exists());
    }

    #[test]
    fn stores_origin_under_hash_shard_without_thumbnail() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(64, 48),
            width: 64,
            height: 48,
        };

        let stored = store.store(&payload).unwrap();
        let digest = blake3_hex(&payload.bytes);
        assert_eq!(stored.file_name, format!("{digest}.png"));
        assert_eq!(stored.width, 64);
        assert_eq!(stored.height, 48);
        assert!(stored.size > 0);

        // The original sits in <first 2>/<file_name>; no thumbnail yet (off the hot path).
        let origin = store.origin_path(&stored.file_name).unwrap();
        let thumb = store.thumbnail_path(&stored.file_name).unwrap();
        assert!(origin.exists(), "origin should exist: {origin:?}");
        assert!(
            !thumb.exists(),
            "thumbnail should NOT exist before ensure_thumbnail: {thumb:?}"
        );
        assert_eq!(
            origin.parent().unwrap().file_name().unwrap().to_str(),
            Some(&digest[..2])
        );
        // The original bytes equal the input (untouched).
        assert_eq!(std::fs::read(&origin).unwrap(), payload.bytes);
    }

    #[test]
    fn ensure_thumbnail_generates_then_caches() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(64, 48),
            width: 64,
            height: 48,
        };
        let stored = store.store(&payload).unwrap();

        // First call: the thumbnail is made from the original and its path returned.
        let thumb = store.ensure_thumbnail(&stored.file_name).unwrap();
        assert!(thumb.exists(), "thumbnail should be generated: {thumb:?}");
        assert_eq!(thumb, store.thumbnail_path(&stored.file_name).unwrap());
        let first_bytes = std::fs::read(&thumb).unwrap();
        assert!(!first_bytes.is_empty());

        // Second call: cache hit, same path and content (idempotent, no second encode).
        let thumb2 = store.ensure_thumbnail(&stored.file_name).unwrap();
        assert_eq!(thumb, thumb2);
        assert_eq!(std::fs::read(&thumb2).unwrap(), first_bytes);
    }

    #[test]
    fn ensure_thumbnail_errors_when_origin_missing() {
        let (_dir, store) = temp_store();
        // The original was never written: ensure_thumbnail cannot read it and errors, no panic.
        let result = store.ensure_thumbnail("0000000000000000.png");
        assert!(result.is_err());
    }

    #[test]
    fn store_is_idempotent_for_same_bytes() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(32, 32),
            width: 32,
            height: 32,
        };

        let a = store.store(&payload).unwrap();
        let b = store.store(&payload).unwrap();
        // Same bytes → same file name (the digest), idempotent.
        assert_eq!(a.file_name, b.file_name);
    }

    #[test]
    fn remove_deletes_origin_and_thumbnail_idempotently() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(40, 30),
            width: 40,
            height: 30,
        };
        let stored = store.store(&payload).unwrap();
        store.ensure_thumbnail(&stored.file_name).unwrap();

        let origin = store.origin_path(&stored.file_name).unwrap();
        let thumb = store.thumbnail_path(&stored.file_name).unwrap();
        assert!(origin.exists() && thumb.exists());

        store.remove(&stored.file_name).unwrap();
        assert!(!origin.exists(), "origin should be removed");
        assert!(!thumb.exists(), "thumbnail should be removed");
        // The shard folder is empty now → removed too.
        assert!(
            !origin.parent().unwrap().exists(),
            "empty origin shard dir should be removed"
        );
        assert!(
            !thumb.parent().unwrap().exists(),
            "empty thumbnail shard dir should be removed"
        );

        // Deleting again: the file is gone, still a success (idempotent).
        store.remove(&stored.file_name).unwrap();
    }

    #[test]
    fn remove_keeps_shard_dir_when_other_image_shares_prefix() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(40, 30),
            width: 40,
            height: 30,
        };
        let stored = store.store(&payload).unwrap();
        let shard = store
            .origin_path(&stored.file_name)
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();

        // Another image with the same prefix uses the same shard folder.
        let sibling = shard.join("sibling.png");
        std::fs::write(&sibling, b"x").unwrap();

        store.remove(&stored.file_name).unwrap();
        // The target image is gone but the shard folder is not empty → kept, sibling untouched.
        assert!(!store.origin_path(&stored.file_name).unwrap().exists());
        assert!(shard.exists(), "non-empty shard dir must be kept");
        assert!(sibling.exists(), "sibling image must survive");
    }

    #[test]
    fn remove_succeeds_when_thumbnail_never_generated() {
        let (_dir, store) = temp_store();
        let payload = ImagePayload {
            bytes: sample_png(16, 16),
            width: 16,
            height: 16,
        };
        let stored = store.store(&payload).unwrap();
        // Only the original was written, no thumbnail; remove must not fail because it is missing.
        assert!(!store.thumbnail_path(&stored.file_name).unwrap().exists());
        store.remove(&stored.file_name).unwrap();
        assert!(!store.origin_path(&stored.file_name).unwrap().exists());
    }

    #[test]
    fn path_resolution_matches_store_layout() {
        let (_dir, store) = temp_store();
        let file_name = "abcdef0123456789.png";
        assert_eq!(
            store.origin_path(file_name).unwrap(),
            store
                .images_root()
                .join("origin")
                .join("ab")
                .join(file_name)
        );
        assert_eq!(
            store.thumbnail_path(file_name).unwrap(),
            store
                .images_root()
                .join("thumbnails")
                .join("ab")
                .join(file_name)
        );
    }

    use crate::clipboard::blob::INVALID_PNG_NAMES as BAD_NAMES;

    #[test]
    fn path_builders_refuse_invalid_names() {
        let (_dir, store) = temp_store();
        for bad in BAD_NAMES {
            assert!(store.origin_path(bad).is_err(), "origin: {bad:?}");
            assert!(store.thumbnail_path(bad).is_err(), "thumbnail: {bad:?}");
            assert!(store.ensure_thumbnail(bad).is_err(), "ensure: {bad:?}");
        }
        let long = format!(
            "{}.png",
            "a".repeat(crate::clipboard::blob::MAX_HASH_STEM_LEN + 1)
        );
        assert!(store.origin_path(&long).is_err());
        assert!(store.origin_path("ABCDEF01.png").is_ok());
    }

    #[test]
    fn remove_with_invalid_name_touches_nothing() {
        let (dir, store) = temp_store();
        let victim = dir.path().join("victim.png");
        std::fs::write(&victim, b"keep").unwrap();

        let absolute = victim.to_str().unwrap().to_owned();
        store.remove(&absolute).unwrap();
        store.remove("../../victim.png").unwrap();
        for bad in BAD_NAMES {
            store.remove(bad).unwrap();
        }
        assert!(victim.exists(), "a file outside the store must survive");
    }

    #[test]
    fn shard_dir_falls_back_on_short_names() {
        assert_eq!(shard_dir("abcdef"), "ab");
        assert_eq!(shard_dir("ab"), "ab");
        assert_eq!(shard_dir("a"), "00");
        assert_eq!(shard_dir(""), "00");
    }

    /// Minimal self-cleaning temp dir (no tempfile dependency).
    mod tempdir_guard {
        use std::path::{Path, PathBuf};

        pub struct TempDir(PathBuf);

        impl TempDir {
            pub fn new() -> Self {
                let path =
                    std::env::temp_dir().join(format!("plico-imgstore-{}", uuid::Uuid::new_v4()));
                std::fs::create_dir_all(&path).unwrap();
                Self(path)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }

        impl Drop for TempDir {
            fn drop(&mut self) {
                std::fs::remove_dir_all(&self.0).ok();
            }
        }
    }
}
