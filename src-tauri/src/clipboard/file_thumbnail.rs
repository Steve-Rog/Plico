//! Thumbnails of the image file a files item points at, so a files card with an image preview
//! never decodes the user's original in the webview.
//!
//! Only a files item with exactly one path gets one, and the path always comes from the item's DB
//! row. The source must be a regular file under its format's size limit with an extension one of
//! the decoders handles (see [`Decoder`]); anything else keeps the file icon. The original is
//! never handed to the webview.
//!
//! Layout: `<images_root>/file-thumbnails/<p[..2]>/<p>-<v>.png`. `p` hashes the path as stored in
//! the DB, so deleting an item or sweeping orphans reads only the DB and Plico's own folder, never
//! the user's file. `v` hashes the resolved path, modification time and size of the source: an
//! edited or replaced file gets a new thumbnail, and writing it removes the older versions.
//!
//! Errors never carry the user's path or file bytes: callers log them with the item id only.

use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::{BufReader, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use anyhow::{bail, Context};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use sqlx::SqlitePool;

#[cfg(target_os = "macos")]
mod image_io;
mod svg;
#[cfg(target_os = "windows")]
mod wic;

use super::blob::write_if_absent;
use super::storage::{ImageStore, THUMBNAIL_MAX};
use crate::core::sync::LockExt;
use crate::core::Result;

/// Bigger raster source files are not read at all; the card keeps its file icon.
const MAX_SOURCE_BYTES: u64 = 256 * 1024 * 1024;

/// Bigger images (pixels) are not decoded: a 64 MP RGBA bitmap is 256 MiB, and some decoders
/// need about as much again for their own buffers.
const MAX_PIXELS: u64 = 64_000_000;

/// Allocation limit handed to the decoder, a backstop for formats with wide pixels.
const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;

/// Extensions the `image` features of this crate decode (see `Cargo.toml`).
const IMAGE_CRATE_EXTENSIONS: &[&str] = &[
    "png", "apng", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "tif", "tiff",
];

/// How the thumbnail of a source is made, chosen by its extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decoder {
    /// The `image` crate; the format comes from the bytes, the extension is a hint.
    ImageCrate,
    /// `resvg`, on both platforms.
    Svg,
    /// The system decoder for HEIC / HEIF / AVIF: ImageIO on macOS, WIC on Windows.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    System,
}

impl Decoder {
    /// The decoder of `path`'s extension on this platform (case-insensitive), if any.
    fn for_path(path: &str) -> Option<Self> {
        let ext = extension(path);
        if IMAGE_CRATE_EXTENSIONS.contains(&ext.as_str()) {
            return Some(Self::ImageCrate);
        }

        match ext.as_str() {
            "svg" => Some(Self::Svg),
            #[cfg(target_os = "macos")]
            "heic" | "heif" | "avif" => Some(Self::System),
            // Only when the Store codecs are installed; without them the files keep their icon.
            #[cfg(target_os = "windows")]
            "heic" | "heif" | "avif" if wic::available(&ext) => Some(Self::System),
            _ => None,
        }
    }

    /// The biggest source this decoder reads.
    fn max_source_bytes(self) -> u64 {
        match self {
            Self::ImageCrate => MAX_SOURCE_BYTES,
            Self::Svg => svg::MAX_SOURCE_BYTES,
            #[cfg(target_os = "macos")]
            Self::System => image_io::MAX_SOURCE_BYTES,
            #[cfg(target_os = "windows")]
            Self::System => wic::MAX_SOURCE_BYTES,
        }
    }
}

/// The system decoder lacks the codec of this file (a Store extension on Windows): the card keeps
/// its icon, and callers log it quietly instead of as a failure.
#[derive(Debug)]
pub(super) struct CodecUnavailable;

impl std::fmt::Display for CodecUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("image codec not installed")
    }
}

impl std::error::Error for CodecUnavailable {}

/// Extension of the marker written next to a thumbnail while it is being made (see [`ensure`]).
const PENDING_EXTENSION: &str = "pending";

/// One decode at a time across the app: the shelf and the main window each have a request queue,
/// and two big decodes at once would double the peak memory.
static DECODE_GATE: Mutex<()> = Mutex::new(());

/// The lowercase extension of `path` as stored in the DB; empty when it has none.
fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Whether a thumbnail of `path` can be made on this platform, by its extension
/// (case-insensitive); on Windows HEIC / AVIF also need the Store codecs.
pub(super) fn is_supported(path: &str) -> bool {
    Decoder::for_path(path).is_some()
}

/// Whether `path`'s extension may have a thumbnail on this platform, whether or not one can be
/// made now: deleting an item and sweeping must still find thumbnails made before a codec went
/// away or Plico was started elevated.
pub(super) fn may_have_thumbnail(path: &str) -> bool {
    is_supported(path)
        || (cfg!(target_os = "windows")
            && matches!(extension(path).as_str(), "heic" | "heif" | "avif"))
}

/// Runs the slow first check of the system decoders (the Windows codec probe) so no async task
/// waits for it. Blocking.
pub fn warm_up() {
    #[cfg(target_os = "windows")]
    wic::available("heic");
}

/// Whether the `image` crate decodes `path`'s extension; OCR reads only these files.
pub(super) fn is_decoded_by_image_crate(path: &str) -> bool {
    Decoder::for_path(path) == Some(Decoder::ImageCrate)
}

/// The only path of a files item's newline-separated content; `None` for zero or several paths.
pub(super) fn single_path(content: &str) -> Option<&str> {
    let mut paths = content.split('\n').filter(|path| !path.is_empty());
    let first = paths.next()?;

    paths.next().is_none().then_some(first)
}

/// The thumbnail of `path` when it is already on disk for the file's current version; a missing,
/// changed or unsupported source gives `None`. Blocking: stats the source.
pub(super) fn cached_path(store: &ImageStore, path: &str) -> Option<PathBuf> {
    let decoder = Decoder::for_path(path)?;
    let resolved = resolve(path).ok()?;
    let metadata = std::fs::metadata(&resolved).ok()?;
    check_source(&metadata, decoder).ok()?;
    let thumb = store.file_thumbnail_path(&file_name(path, &resolved, &metadata));

    thumb.exists().then_some(thumb)
}

/// Makes the thumbnail of `path` when missing and returns its path once fully written; older
/// versions of the same path are removed. Blocking: reads and decodes the whole source, one call
/// at a time, so callers run it on the blocking pool.
pub(super) fn ensure(store: &ImageStore, path: &str) -> anyhow::Result<PathBuf> {
    let Some(decoder) = Decoder::for_path(path) else {
        bail!("unsupported image file type");
    };
    let resolved = resolve(path)?;
    // Checked before opening: opening a FIFO or device would block or have side effects.
    check_source(
        &std::fs::metadata(&resolved).context("source file unavailable")?,
        decoder,
    )?;
    let file = File::open(&resolved).context("source file unavailable")?;
    let metadata = file.metadata().context("source file unreadable")?;
    check_source(&metadata, decoder)?;

    let name = file_name(path, &resolved, &metadata);
    let thumb = store.file_thumbnail_path(&name);
    if thumb.exists() {
        return Ok(thumb);
    }

    let _gate = DECODE_GATE.lock_or_recover();
    // A decoder bug can abort the process (a failed allocation is not a panic). The marker stays
    // behind then, so this version of the file is never tried again: a crash on every launch
    // would follow otherwise, as the newest card asks for its thumbnail each time.
    let pending = thumb.with_extension(PENDING_EXTENSION);
    if pending.exists() {
        bail!("an earlier attempt at this thumbnail did not finish");
    }
    write_if_absent(&pending, b"", "file thumbnail marker")?;
    let bytes = match decoder {
        Decoder::ImageCrate => encode_thumbnail(file, &resolved),
        Decoder::Svg => read_bounded(file, decoder).and_then(|bytes| svg::render(&bytes)),
        #[cfg(target_os = "macos")]
        Decoder::System => read_bounded(file, decoder)
            .and_then(|bytes| image_io::thumbnail(bytes, &extension(path))),
        #[cfg(target_os = "windows")]
        Decoder::System => {
            read_bounded(file, decoder).and_then(|bytes| wic::thumbnail(&bytes, &extension(path)))
        }
    };
    std::fs::remove_file(&pending).ok();
    let bytes = bytes?;
    write_if_absent(&thumb, &bytes, "file thumbnail")?;
    store.remove_file_thumbnails(&path_key(path), Some(&name))?;
    Ok(thumb)
}

/// Removes every thumbnail version of `path`; reads only Plico's folder.
pub(super) fn remove(store: &ImageStore, path: &str) -> Result<()> {
    store.remove_file_thumbnails(&path_key(path), None)
}

/// Deletes the file thumbnails no files item uses any more (deleted or changed item, cleared
/// history) once older than `min_age`. Reads the DB and Plico's folder, never the user's files.
/// `data_root` is the data folder the thumbnails must be inside of (see
/// [`ImageStore::sweep_file_thumbnails`]). Returns (files removed, bytes freed).
pub async fn sweep(
    pool: &SqlitePool,
    store: &ImageStore,
    data_root: PathBuf,
    min_age: std::time::Duration,
) -> Result<(usize, u64)> {
    let referenced: HashSet<String> = crate::db::items::files_contents(pool)
        .await?
        .iter()
        .filter_map(|content| single_path(content))
        .filter(|path| may_have_thumbnail(path))
        .map(path_key)
        .collect();
    let store = store.clone();

    tauri::async_runtime::spawn_blocking(move || {
        store.sweep_file_thumbnails(&data_root, &referenced, min_age)
    })
    .await
    .context("file thumbnail sweep task failed")?
}

/// The file-name stem shared by every version of one path's thumbnail: blake3 of the path as
/// stored in the DB, so it can be found without touching the file.
fn path_key(path: &str) -> String {
    blake3::hash(path.as_bytes()).to_hex()[..32].to_owned()
}

/// `<path key>-<version>.png`: the version hashes the resolved path, modification time and size.
fn file_name(path: &str, resolved: &Path, metadata: &Metadata) -> String {
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    let mut hasher = blake3::Hasher::new();
    hasher.update(resolved.as_os_str().as_encoded_bytes());
    hasher.update(&[0]);
    hasher.update(&modified.to_le_bytes());
    hasher.update(&metadata.len().to_le_bytes());
    let version = hasher.finalize().to_hex();

    format!("{}-{}.png", path_key(path), &version[..16])
}

/// The canonical path; some Windows volumes (RAM disks, some network redirectors) cannot be
/// canonicalised, so the absolute path stands in there.
fn resolve(path: &str) -> anyhow::Result<PathBuf> {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .context("source file unavailable")
}

/// A thumbnail source must be a regular file within its decoder's size limit.
fn check_source(metadata: &Metadata, decoder: Decoder) -> anyhow::Result<()> {
    if !metadata.is_file() {
        bail!("source is not a regular file");
    }
    if metadata.len() > decoder.max_source_bytes() {
        bail!("source file too large ({} bytes)", metadata.len());
    }
    Ok(())
}

/// The whole open source, refused when it grew past the decoder's limit after the size check.
fn read_bounded(file: File, decoder: Decoder) -> anyhow::Result<Vec<u8>> {
    let limit = decoder.max_source_bytes();
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .context("failed to read source file")?;
    if bytes.len() as u64 > limit {
        bail!("source file too large");
    }
    Ok(bytes)
}

/// Decodes the first frame of the open source (format from its bytes, extension as fallback),
/// scales it to fit [`THUMBNAIL_MAX`], applies the EXIF orientation and encodes PNG.
fn encode_thumbnail(file: File, resolved: &Path) -> anyhow::Result<Vec<u8>> {
    let mut reader = ImageReader::new(BufReader::new(file));
    if let Ok(format) = ImageFormat::from_path(resolved) {
        reader.set_format(format);
    }
    let mut reader = reader
        .with_guessed_format()
        .context("failed to read source file")?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);

    let mut decoder = reader.into_decoder().context("unsupported image")?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        bail!("image too large to decode ({width} x {height})");
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let image = DynamicImage::from_decoder(decoder).context("failed to decode image")?;

    // Scaled first (the bound is square, so the result is the same), then turned: rotating the
    // full bitmap would allocate a second one.
    let mut thumb = image.thumbnail(THUMBNAIL_MAX, THUMBNAIL_MAX);
    drop(image);
    thumb.apply_orientation(orientation);
    let thumb = if thumb.color().has_alpha() {
        DynamicImage::ImageRgba8(thumb.into_rgba8())
    } else {
        DynamicImage::ImageRgb8(thumb.into_rgb8())
    };
    let mut out = Cursor::new(Vec::new());
    thumb
        .write_to(&mut out, ImageFormat::Png)
        .context("failed to encode thumbnail")?;

    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("plico-filethumb-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn setup() -> (TempDir, ImageStore) {
        let dir = TempDir::new();
        let store = ImageStore::for_test(dir.0.join("clipboard-images"));
        (dir, store)
    }

    fn write_image(path: &Path, width: u32, height: u32, format: ImageFormat) {
        let buffer = image::RgbImage::from_pixel(width, height, image::Rgb([200, 10, 10]));
        DynamicImage::ImageRgb8(buffer)
            .save_with_format(path, format)
            .unwrap();
    }

    fn as_str(path: &Path) -> &str {
        path.to_str().unwrap()
    }

    fn thumbnails_dir(dir: &TempDir) -> PathBuf {
        dir.0.join("clipboard-images").join("file-thumbnails")
    }

    fn count_thumbnails(dir: &TempDir) -> usize {
        walk(&thumbnails_dir(dir))
    }

    fn walk(dir: &Path) -> usize {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .flatten()
            .map(|entry| {
                if entry.path().is_dir() {
                    walk(&entry.path())
                } else {
                    1
                }
            })
            .sum()
    }

    /// Whether this platform's system decoder takes `extension` here (on Windows it depends on the
    /// Store codecs of the machine running the tests).
    #[cfg(target_os = "windows")]
    fn system_decodes(extension: &str) -> bool {
        wic::available(extension)
    }

    #[cfg(not(target_os = "windows"))]
    fn system_decodes(_extension: &str) -> bool {
        cfg!(target_os = "macos")
    }

    #[test]
    fn single_path_accepts_only_one_path() {
        assert_eq!(single_path("/a.png"), Some("/a.png"));
        assert_eq!(single_path("/a.png\n"), Some("/a.png"));
        assert_eq!(single_path("/a.png\n/b.png"), None);
        assert_eq!(single_path(""), None);
    }

    #[test]
    fn supported_extensions_are_case_insensitive() {
        assert!(is_supported("/x/Photo.JPG"));
        assert!(is_supported("/x/a.webp"));
        assert!(is_supported("/x/Logo.SVG"));
        assert_eq!(is_supported("/x/a.HEIC"), system_decodes("heic"));
        assert_eq!(is_supported("/x/a.avif"), system_decodes("avif"));
        assert!(!is_supported("/x/a.psd"));
        assert!(!is_supported("/x/noext"));
    }

    #[test]
    fn heic_thumbnails_are_cleaned_up_without_the_codecs() {
        assert!(may_have_thumbnail("/x/a.png"));
        assert!(may_have_thumbnail("/x/a.svg"));
        assert_eq!(
            may_have_thumbnail("/x/a.HEIC"),
            cfg!(any(target_os = "macos", target_os = "windows"))
        );
        assert!(!may_have_thumbnail("/x/a.psd"));
    }

    #[test]
    fn only_image_crate_formats_go_to_ocr() {
        assert!(is_decoded_by_image_crate("/x/a.png"));
        assert!(!is_decoded_by_image_crate("/x/a.svg"));
        assert!(!is_decoded_by_image_crate("/x/a.heic"));
    }

    #[test]
    fn an_svg_file_gets_a_cached_thumbnail() {
        let (dir, store) = setup();
        let source = dir.0.join("logo.svg");
        std::fs::write(
            &source,
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"/>"#,
        )
        .unwrap();

        let thumb = ensure(&store, as_str(&source)).unwrap();
        assert!(thumb.starts_with(thumbnails_dir(&dir)));
        assert_eq!(image::image_dimensions(&thumb).unwrap(), (300, 150));
        assert_eq!(cached_path(&store, as_str(&source)), Some(thumb));
    }

    #[test]
    fn an_svg_over_its_limit_is_not_read() {
        let (dir, store) = setup();
        let source = dir.0.join("big.svg");
        let mut svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4">"#.to_vec();
        svg.resize(svg::MAX_SOURCE_BYTES as usize + 1, b' ');
        svg.extend_from_slice(b"</svg>");
        std::fs::write(&source, svg).unwrap();

        assert!(ensure(&store, as_str(&source)).is_err());
        assert_eq!(count_thumbnails(&dir), 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_heic_file_gets_a_cached_thumbnail_when_sips_can_write_it() {
        let (dir, store) = setup();
        let png = dir.0.join("photo.png");
        write_image(&png, 600, 1200, ImageFormat::Png);
        let source = dir.0.join("photo.HEIC");
        let status = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "heic"])
            .arg(&png)
            .arg("--out")
            .arg(&source)
            .output()
            .unwrap();
        // Writing HEIC needs an HEVC encoder, which a CI virtual machine may lack.
        if !status.status.success() {
            eprintln!("sips cannot write HEIC on this Mac: test skipped");
            return;
        }

        let thumb = ensure(&store, as_str(&source)).unwrap();
        assert_eq!(image::image_dimensions(&thumb).unwrap(), (150, 300));
        assert_eq!(cached_path(&store, as_str(&source)), Some(thumb));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn a_heif_file_gets_a_cached_thumbnail_when_wic_can_write_it() {
        let (dir, store) = setup();
        let Some(bytes) = wic::tests::heif_fixture(600, 1200, None) else {
            return;
        };
        let source = dir.0.join("photo.HEIF");
        std::fs::write(&source, bytes).unwrap();

        let thumb = ensure(&store, as_str(&source)).unwrap();
        assert!(thumb.starts_with(thumbnails_dir(&dir)));
        assert_eq!(image::image_dimensions(&thumb).unwrap(), (150, 300));
        assert_eq!(cached_path(&store, as_str(&source)), Some(thumb));
        assert!(!thumbnails_dir(&dir)
            .read_dir()
            .unwrap()
            .flatten()
            .flat_map(|shard| shard.path().read_dir().unwrap().flatten())
            .any(|entry| entry
                .path()
                .extension()
                .is_some_and(|ext| ext == PENDING_EXTENSION)));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn a_heif_file_over_its_limit_is_not_read() {
        let (dir, store) = setup();
        let source = dir.0.join("big.heif");
        let file = File::create(&source).unwrap();
        file.set_len(wic::MAX_SOURCE_BYTES + 1).unwrap();

        let err = ensure(&store, as_str(&source)).unwrap_err();
        if wic::available("heif") {
            assert!(format!("{err:#}").contains("too large"), "{err:#}");
        }
        assert_eq!(count_thumbnails(&dir), 0);
    }

    #[test]
    fn makes_a_scaled_thumbnail_and_caches_it() {
        let (dir, store) = setup();
        let source = dir.0.join("photo.jpg");
        write_image(&source, 1200, 600, ImageFormat::Jpeg);

        assert_eq!(cached_path(&store, as_str(&source)), None);
        let thumb = ensure(&store, as_str(&source)).unwrap();
        assert!(thumb.starts_with(thumbnails_dir(&dir)));
        assert_eq!(image::image_dimensions(&thumb).unwrap(), (300, 150));
        assert_eq!(cached_path(&store, as_str(&source)), Some(thumb.clone()));
        assert_eq!(ensure(&store, as_str(&source)).unwrap(), thumb);
    }

    #[test]
    fn a_changed_source_replaces_its_thumbnail() {
        let (dir, store) = setup();
        let source = dir.0.join("photo.png");
        write_image(&source, 40, 40, ImageFormat::Png);
        let first = ensure(&store, as_str(&source)).unwrap();

        write_image(&source, 80, 20, ImageFormat::Png);
        assert_eq!(cached_path(&store, as_str(&source)), None);
        let second = ensure(&store, as_str(&source)).unwrap();
        assert_ne!(first, second);
        assert!(!first.exists(), "the old version is removed");
        assert_eq!(image::image_dimensions(&second).unwrap(), (300, 75));
        assert_eq!(count_thumbnails(&dir), 1);
    }

    #[test]
    fn missing_folder_and_non_image_sources_fail_without_a_file() {
        let (dir, store) = setup();
        let missing = dir.0.join("gone.png");
        assert!(ensure(&store, as_str(&missing)).is_err());

        let folder = dir.0.join("folder.png");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(ensure(&store, as_str(&folder)).is_err());

        let fake = dir.0.join("notes.png");
        std::fs::write(&fake, b"not an image at all").unwrap();
        assert!(ensure(&store, as_str(&fake)).is_err());

        for name in ["photo.heic", "photo.avif", "drawing.svg", "photo.psd"] {
            let broken = dir.0.join(name);
            std::fs::write(&broken, b"whatever").unwrap();
            assert!(ensure(&store, as_str(&broken)).is_err(), "{name}");
        }

        assert_eq!(count_thumbnails(&dir), 0);
    }

    #[test]
    fn error_messages_do_not_carry_the_path() {
        let (dir, store) = setup();
        let fake = dir.0.join("secret-name.png");
        std::fs::write(&fake, b"not an image").unwrap();

        let err = ensure(&store, as_str(&fake)).unwrap_err();
        assert!(!format!("{err:#}").contains("secret-name"));
        let err = ensure(&store, as_str(&dir.0.join("secret-gone.png"))).unwrap_err();
        assert!(!format!("{err:#}").contains("secret-gone"));
    }

    #[test]
    fn an_attempt_that_never_finished_is_not_retried() {
        let (dir, store) = setup();
        let source = dir.0.join("crashed.png");
        write_image(&source, 20, 20, ImageFormat::Png);
        let resolved = resolve(as_str(&source)).unwrap();
        let metadata = std::fs::metadata(&resolved).unwrap();
        let thumb = store.file_thumbnail_path(&file_name(as_str(&source), &resolved, &metadata));
        std::fs::create_dir_all(thumb.parent().unwrap()).unwrap();
        std::fs::write(thumb.with_extension(PENDING_EXTENSION), b"").unwrap();

        assert!(ensure(&store, as_str(&source)).is_err());
        assert!(!thumb.exists());

        // A new version of the file is tried again, and the stale marker goes with the old one.
        write_image(&source, 30, 20, ImageFormat::Png);
        let made = ensure(&store, as_str(&source)).unwrap();
        assert!(made.exists());
        assert_eq!(count_thumbnails(&dir), 1);
    }

    #[test]
    fn a_failed_decode_leaves_no_marker() {
        let (dir, store) = setup();
        let fake = dir.0.join("broken.svg");
        std::fs::write(&fake, b"not svg").unwrap();

        assert!(ensure(&store, as_str(&fake)).is_err());
        assert!(ensure(&store, as_str(&fake)).is_err());
        assert_eq!(count_thumbnails(&dir), 0);
    }

    #[test]
    fn a_renamed_format_is_decoded_from_its_bytes() {
        let (dir, store) = setup();
        let source = dir.0.join("actually-png.jpg");
        write_image(&source, 30, 60, ImageFormat::Png);

        let thumb = ensure(&store, as_str(&source)).unwrap();
        assert_eq!(image::image_dimensions(&thumb).unwrap(), (150, 300));
    }

    #[test]
    fn remove_and_sweep_need_no_access_to_the_source() {
        let (dir, store) = setup();
        let kept = dir.0.join("kept.png");
        let dropped = dir.0.join("dropped.png");
        write_image(&kept, 10, 10, ImageFormat::Png);
        write_image(&dropped, 12, 10, ImageFormat::Png);
        let kept_thumb = ensure(&store, as_str(&kept)).unwrap();
        let dropped_thumb = ensure(&store, as_str(&dropped)).unwrap();

        // The source is gone: the thumbnail is still found by the stored path.
        std::fs::remove_file(&dropped).unwrap();
        remove(&store, as_str(&dropped)).unwrap();
        assert!(!dropped_thumb.exists());
        assert!(kept_thumb.exists());

        write_image(&dropped, 12, 10, ImageFormat::Png);
        let orphan = ensure(&store, as_str(&dropped)).unwrap();
        let referenced: HashSet<String> = [path_key(as_str(&kept))].into_iter().collect();
        let (removed, _) = store
            .sweep_file_thumbnails(&dir.0, &referenced, std::time::Duration::from_secs(600))
            .unwrap();
        assert_eq!(removed, 0);
        let (removed, freed) = store
            .sweep_file_thumbnails(&dir.0, &referenced, std::time::Duration::ZERO)
            .unwrap();
        assert_eq!(removed, 1);
        assert!(freed > 0);
        assert!(!orphan.exists());
        assert!(kept_thumb.exists());
    }
}
