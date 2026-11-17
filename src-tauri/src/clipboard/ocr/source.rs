//! The PNG bytes the engine reads for an item.
//!
//! An image item is Plico's own stored PNG. A files item's image is a user file: it is only read
//! from a local disk (never a network share or a cloud placeholder, which reading would
//! download), decoded by the memory-safe `image` crate with limits, and handed to the engine as
//! a PNG Plico encoded, so the OS image decoders never parse the user's file.

use std::fs::{File, Metadata};
use std::io::{BufReader, Cursor, Read};
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use tauri::{AppHandle, Manager};

use super::super::file_thumbnail;
use super::super::storage::ImageStore;
use crate::db::items::OcrCandidate;
use crate::db::models::ClipboardKind;

/// Bigger images are skipped: recognition time and memory grow with the pixels.
const MAX_PIXELS: u64 = 40_000_000;
/// Bigger image files are skipped before they are read.
const MAX_FILE_BYTES: u64 = 40 * 1024 * 1024;
/// Allocation limit for decoding a user's image file.
const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;
/// A user's image is scaled to fit this side before recognition; text stays readable and the
/// PNG handed to the engine stays small.
const MAX_SIDE: u32 = 4096;

/// The PNG to recognize, or why the item is skipped.
pub(super) fn load_png(app: &AppHandle, candidate: &OcrCandidate) -> Result<Vec<u8>, &'static str> {
    match candidate.kind {
        ClipboardKind::Image => {
            let pixels = candidate.width.unwrap_or(0).max(0) as u64
                * candidate.height.unwrap_or(0).max(0) as u64;
            if pixels > MAX_PIXELS {
                return Err("image too large");
            }
            let store = app.try_state::<ImageStore>().ok_or("no image store")?;
            let path = store
                .origin_path(&candidate.content)
                .map_err(|_| "unexpected image file name")?;
            let file = File::open(&path).map_err(|_| "image file missing")?;
            read_bounded(file)
        }
        ClipboardKind::Files => {
            let path = file_thumbnail::single_path(&candidate.content)
                .filter(|path| file_thumbnail::is_decoded_by_image_crate(path))
                .ok_or("not one image file")?;
            user_image_png(path)
        }
        ClipboardKind::Text => Err("not an image"),
    }
}

/// Reads an open file of at most [`MAX_FILE_BYTES`], checked on the open handle and while
/// reading, so a file that grows or is swapped meanwhile is not read whole.
fn read_bounded(file: File) -> Result<Vec<u8>, &'static str> {
    let metadata = file.metadata().map_err(|_| "image file unreadable")?;
    if !metadata.is_file() {
        return Err("not a file");
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err("image file too big");
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "image file unreadable")?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("image file too big");
    }
    Ok(bytes)
}

/// Decodes a user's image file with limits and encodes it as PNG for the engine.
fn user_image_png(path: &str) -> Result<Vec<u8>, &'static str> {
    if !is_local_path(path) {
        return Err("not a local file");
    }
    // Checked before opening too: on Windows opening a cloud placeholder already downloads it,
    // and a folder cannot be opened as a file at all.
    let before = std::fs::metadata(path).map_err(|_| "image file missing")?;
    if !before.is_file() {
        return Err("not a file");
    }
    if is_cloud_placeholder(&before) {
        return Err("file only in the cloud");
    }
    let file = File::open(path).map_err(|_| "image file missing")?;
    let metadata = file.metadata().map_err(|_| "image file unreadable")?;
    if !metadata.is_file() {
        return Err("not a file");
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err("image file too big");
    }
    if is_cloud_placeholder(&metadata) {
        return Err("file only in the cloud");
    }

    let mut reader = ImageReader::new(BufReader::new(file.take(MAX_FILE_BYTES)));
    if let Ok(format) = ImageFormat::from_path(path) {
        reader.set_format(format);
    }
    let mut reader = reader
        .with_guessed_format()
        .map_err(|_| "image file unreadable")?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);

    let mut decoder = reader.into_decoder().map_err(|_| "unsupported image")?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("image too large");
    }
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| "image file unreadable")?;
    if width.max(height) > MAX_SIDE {
        image = image.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    image.apply_orientation(orientation);
    let image = DynamicImage::ImageRgb8(image.into_rgb8());

    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| "image encode failed")?;
    Ok(png.into_inner())
}

/// An absolute path on this machine: no relative path and, on Windows, no `\\server\share` (just
/// opening it would connect to the server and send the user's credentials).
fn is_local_path(path: &str) -> bool {
    if path.starts_with("\\\\") || path.starts_with("//") {
        return false;
    }
    Path::new(path).is_absolute()
}

/// A file whose content is only in the cloud (iCloud "optimize storage", OneDrive files on
/// demand, offline files): reading it would download it.
#[cfg(target_os = "macos")]
fn is_cloud_placeholder(metadata: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;

    /// `SF_DATALESS` from `<sys/stat.h>`.
    const SF_DATALESS: u32 = 0x4000_0000;
    metadata.st_flags() & SF_DATALESS != 0
}

/// A file whose content is only in the cloud (iCloud "optimize storage", OneDrive files on
/// demand, offline files): reading it would download it.
#[cfg(target_os = "windows")]
fn is_cloud_placeholder(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_OFFLINE: u32 = 0x0000_1000;
    const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
    const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    metadata.file_attributes()
        & (FILE_ATTRIBUTE_OFFLINE
            | FILE_ATTRIBUTE_RECALL_ON_OPEN
            | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_image(path: &Path, width: u32, height: u32) {
        image::RgbImage::from_pixel(width, height, image::Rgb([240, 240, 240]))
            .save_with_format(path, ImageFormat::Jpeg)
            .unwrap();
    }

    #[test]
    fn only_local_absolute_paths_are_read() {
        assert!(!is_local_path("\\\\server\\share\\shot.png"));
        assert!(!is_local_path("//server/share/shot.png"));
        assert!(!is_local_path("shot.png"));
        #[cfg(target_os = "macos")]
        assert!(is_local_path("/Users/me/Desktop/shot.png"));
        #[cfg(target_os = "windows")]
        assert!(is_local_path("C:\\Users\\me\\Desktop\\shot.png"));
    }

    #[test]
    fn a_user_image_is_re_encoded_as_png_and_scaled() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.jpg");
        write_image(&path, 5000, 1000);

        let png = user_image_png(path.to_str().unwrap()).unwrap();
        let decoded = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (MAX_SIDE, 819));
    }

    #[test]
    fn missing_or_wrong_user_files_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.png");
        assert_eq!(
            user_image_png(missing.to_str().unwrap()),
            Err("image file missing")
        );

        let fake = dir.path().join("fake.png");
        std::fs::write(&fake, b"not an image").unwrap();
        assert!(user_image_png(fake.to_str().unwrap()).is_err());

        assert_eq!(
            user_image_png(dir.path().to_str().unwrap()),
            Err("not a file")
        );
    }

    #[test]
    fn read_bounded_reads_small_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.png");
        std::fs::write(&path, b"12345").unwrap();
        assert_eq!(
            read_bounded(File::open(&path).unwrap()).unwrap(),
            b"12345".to_vec()
        );
    }
}
