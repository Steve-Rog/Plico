//! HEIC / HEIF / AVIF thumbnails made by the system decoder (ImageIO), which has the codecs the
//! `image` crate lacks.
//!
//! The bytes come from the one open handle of the caller; ImageIO never reopens the file. Only the
//! HEIF family and AVIF are decoded: a file with one of these extensions holding any other format
//! is refused, so a renamed file cannot reach ImageIO's other decoders.

use anyhow::{bail, Context};
use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType,
};
use objc2_image_io::{
    kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth,
    kCGImageSourceCreateThumbnailFromImageAlways, kCGImageSourceCreateThumbnailWithTransform,
    kCGImageSourceShouldCache, kCGImageSourceShouldCacheImmediately,
    kCGImageSourceThumbnailMaxPixelSize, kCGImageSourceTypeIdentifierHint, CGImageDestination,
    CGImageSource,
};

use super::super::storage::THUMBNAIL_MAX;
use super::MAX_PIXELS;

/// HEIC from phones and cameras stays far below; a bigger file is not read.
pub(super) const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

/// Uniform type identifiers ImageIO may report for an accepted file. Image sequences
/// (`public.heics`, `public.avis`) are not accepted: they keep the file icon.
const ACCEPTED_TYPES: &[&str] = &["public.heic", "public.heif", "public.avif"];

/// Thumbnail of `bytes` (HEIC, HEIF or AVIF, type hinted by the lowercase `extension`): longest
/// side at most [`THUMBNAIL_MAX`], EXIF orientation applied, encoded PNG. Takes the bytes so they
/// are freed once ImageIO holds its copy, before the decode.
pub(super) fn thumbnail(bytes: Vec<u8>, extension: &str) -> anyhow::Result<Vec<u8>> {
    // Blocking-pool threads have no autorelease pool; the system decoders autorelease objects.
    objc2::rc::autoreleasepool(|_| {
        let data = CFData::from_bytes(&bytes);
        drop(bytes);
        make_thumbnail(&data, extension)
    })
}

/// The body of [`thumbnail`], inside its autorelease pool.
fn make_thumbnail(data: &CFData, extension: &str) -> anyhow::Result<Vec<u8>> {
    let hint = CFString::from_str(match extension {
        "avif" => "public.avif",
        "heif" => "public.heif",
        _ => "public.heic",
    });
    // SAFETY (every `k…` read below): ImageIO's extern constant strings, immutable after load.
    let source_options = dictionary(&[
        (unsafe { kCGImageSourceTypeIdentifierHint }, hint.as_ref()),
        (unsafe { kCGImageSourceShouldCache }, CFBoolean::new(false)),
    ]);
    // SAFETY: the options hold CFString keys with the value types ImageIO documents.
    let source = unsafe { CGImageSource::with_data(data, Some(source_options.as_ref())) }
        .context("unreadable image")?;

    // SAFETY: plain getters on a valid source.
    let kind = unsafe { source.r#type() }.context("unknown image type")?;
    if !ACCEPTED_TYPES.contains(&kind.to_string().as_str()) {
        bail!("image type not accepted for a system thumbnail");
    }
    // SAFETY: as above.
    if unsafe { source.count() } == 0 {
        bail!("image has no frames");
    }
    let (width, height) = pixel_size(&source).context("image size unknown")?;
    if width.saturating_mul(height) > MAX_PIXELS {
        bail!("image too large to decode ({width} x {height})");
    }

    let max_side = CFNumber::new_i32(THUMBNAIL_MAX as i32);
    let thumbnail_options = dictionary(&[
        (
            unsafe { kCGImageSourceCreateThumbnailFromImageAlways },
            CFBoolean::new(true),
        ),
        (
            unsafe { kCGImageSourceCreateThumbnailWithTransform },
            CFBoolean::new(true),
        ),
        (
            unsafe { kCGImageSourceShouldCacheImmediately },
            CFBoolean::new(true),
        ),
        (
            unsafe { kCGImageSourceThumbnailMaxPixelSize },
            max_side.as_ref(),
        ),
    ]);
    // SAFETY: as above; the returned image is owned by `CFRetained` and released on drop.
    let image = unsafe { source.thumbnail_at_index(0, Some(thumbnail_options.as_ref())) }
        .context("failed to decode image")?;

    let out = CFMutableData::new(None, 0).context("failed to allocate the thumbnail")?;
    let png = CFString::from_static_str("public.png");
    // SAFETY: a PNG destination of one image writing into `out`, finalized before `out` is read.
    let written = unsafe {
        let destination = CGImageDestination::with_data(&out, &png, 1, None)
            .context("failed to encode thumbnail")?;
        destination.add_image(&image, None);
        destination.finalize()
    };
    if !written {
        bail!("failed to encode thumbnail");
    }

    Ok(out.to_vec())
}

/// Width and height of the first frame, read from the header without decoding it.
fn pixel_size(source: &CGImageSource) -> Option<(u64, u64)> {
    // SAFETY: no options; the copied dictionary is released on drop.
    let properties = unsafe { source.properties_at_index(0, None) }?;
    // SAFETY: ImageIO property dictionaries have CFString keys; values are checked below.
    let properties: CFRetained<CFDictionary<CFString, CFType>> =
        unsafe { CFRetained::cast_unchecked(properties) };
    let side = |key: &CFString| {
        let value = properties.get(key)?;
        let side = value.downcast_ref::<CFNumber>()?.as_i64()?;

        u64::try_from(side).ok().filter(|side| *side > 0)
    };

    // SAFETY: ImageIO's extern constant strings, immutable after load.
    Some((
        side(unsafe { kCGImagePropertyPixelWidth })?,
        side(unsafe { kCGImagePropertyPixelHeight })?,
    ))
}

/// A CF dictionary of string keys and mixed CF values.
fn dictionary(entries: &[(&CFString, &CFType)]) -> CFRetained<CFDictionary<CFString, CFType>> {
    let keys: Vec<&CFString> = entries.iter().map(|(key, _)| *key).collect();
    let values: Vec<&CFType> = entries.iter().map(|(_, value)| *value).collect();

    CFDictionary::from_slices(&keys, &values)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::Command;

    use super::*;

    /// Writes a PNG of `width` x `height` and converts it with `sips`; `None` when this macOS
    /// cannot write `format`.
    fn fixture(dir: &Path, width: u32, height: u32, format: &str) -> Option<Vec<u8>> {
        let png = dir.join("source.png");
        image::RgbImage::from_pixel(width, height, image::Rgb([10, 120, 200]))
            .save(&png)
            .unwrap();
        let out = dir.join(format!("out.{format}"));
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", format])
            .arg(&png)
            .arg("--out")
            .arg(&out)
            .output()
            .ok()?;
        if !status.status.success() {
            return None;
        }

        std::fs::read(&out).ok()
    }

    /// A temporary folder removed on drop, also when a test panics.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("plico-imageio-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn heic_becomes_a_png_thumbnail_when_sips_can_write_it() {
        let dir = TempDir::new();
        // Writing HEIC needs an HEVC encoder, which a CI virtual machine may lack.
        let Some(bytes) = fixture(&dir.0, 1200, 600, "heic") else {
            eprintln!("sips cannot write HEIC on this Mac: test skipped");
            return;
        };

        let png = thumbnail(bytes, "heic").unwrap();
        let thumb = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (300, 150));
    }

    #[test]
    fn avif_becomes_a_png_thumbnail_when_sips_can_write_it() {
        let dir = TempDir::new();
        let Some(bytes) = fixture(&dir.0, 400, 800, "avif") else {
            eprintln!("sips cannot write AVIF on this macOS: test skipped");
            return;
        };

        let png = thumbnail(bytes, "avif").unwrap();
        let thumb = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (150, 300));
    }

    #[test]
    fn broken_and_other_formats_are_refused() {
        assert!(thumbnail(b"not an image".to_vec(), "heic").is_err());
        assert!(thumbnail(vec![0u8; 64], "avif").is_err());

        // A real JPEG renamed to .heic does not reach ImageIO's JPEG decoder.
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(20, 20, image::Rgb([1, 2, 3]))
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        assert!(thumbnail(jpeg.into_inner(), "heic").is_err());
    }
}
