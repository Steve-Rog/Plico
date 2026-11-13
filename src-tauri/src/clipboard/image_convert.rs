//! Turns a non-PNG clipboard image ([`RawImage`]: TIFF on macOS, a DIB on Windows) into the PNG
//! payload that is stored.
//!
//! This is the slow part of capturing such an image (an 8K TIFF takes seconds), so it runs on the
//! image worker thread, never on the clipboard watcher thread. The image size limit applies to the
//! PNG, whose size is only known once it is encoded (the encoder compresses the whole image
//! before writing anything), so ingest checks it right after this conversion.
//!
//! The PNG is encoded exactly like `clipboard_rs`'s `to_png` (RGBA8, the `image` crate's default
//! PNG settings), so an image copied again hashes to the same file name as before.

use std::io::Cursor;
use std::time::Instant;

use image::codecs::bmp::BmpDecoder;
use image::codecs::png::PngEncoder;
use image::{
    DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageError, ImageFormat, Limits,
};

use super::payload::{ImagePayload, RawImage, RawImageFormat};
use crate::core::{AppError, Result};

/// Most memory one decoded image may take: the `image` crate's default allocation limit, applied
/// to every format. Raw clipboard bytes above it can never decode, so the reader drops them.
pub const MAX_DECODED_BYTES: u64 = 512 * 1024 * 1024;

/// Decodes `raw` and encodes it to PNG; `None` for an empty image. A decode failure is an error.
pub fn raw_to_png(raw: &RawImage) -> Result<Option<ImagePayload>> {
    let started = Instant::now();

    let image = decode(raw).map_err(AppError::clipboard)?;
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return Ok(None);
    }
    let decoded_ms = started.elapsed().as_millis();

    let rgba = image.into_rgba8();
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(rgba.as_raw(), width, height, ExtendedColorType::Rgba8)
        .map_err(AppError::clipboard)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    log::info!(
        "clipboard image converted to PNG: {width}x{height}, {} bytes, decode {decoded_ms} ms, \
         total {} ms",
        bytes.len(),
        started.elapsed().as_millis()
    );

    Ok(Some(ImagePayload {
        bytes,
        width,
        height,
    }))
}

/// Decodes the raw clipboard bytes with the decoder of their format only, within
/// [`MAX_DECODED_BYTES`]: clipboard content is untrusted, and a few header bytes can claim a huge
/// image.
fn decode(raw: &RawImage) -> std::result::Result<DynamicImage, ImageError> {
    let format = match raw.format {
        RawImageFormat::Png => ImageFormat::Png,
        RawImageFormat::Tiff => ImageFormat::Tiff,
        RawImageFormat::Bmp => ImageFormat::Bmp,
        RawImageFormat::DibV5 => {
            let mut decoder =
                BmpDecoder::new_without_file_header(Cursor::new(raw.bytes.as_slice()))?;
            // Decoding straight from a decoder skips the limits `ImageReader` applies.
            let mut limits = Limits::default();
            limits.max_alloc = Some(MAX_DECODED_BYTES);
            limits.reserve(decoder.total_bytes())?;
            decoder.set_limits(limits)?;
            return DynamicImage::from_decoder(decoder);
        }
    };

    let mut reader = image::ImageReader::with_format(Cursor::new(raw.bytes.as_slice()), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    reader.limits(limits);
    reader.decode()
}

#[cfg(test)]
mod tests {
    use clipboard_rs::common::RustImage;
    use clipboard_rs::RustImageData;
    use image::{ImageFormat, Rgba, RgbaImage};

    use super::*;

    /// A small image with varied pixels, so PNG compression has real work to do.
    fn sample_image(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, y| {
            Rgba([(x * 7) as u8, (y * 13) as u8, ((x ^ y) * 3) as u8, 255])
        }))
    }

    fn encode(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn raw(bytes: Vec<u8>, format: RawImageFormat) -> RawImage {
        RawImage { bytes, format }
    }

    #[test]
    fn tiff_converts_to_the_same_png_as_clipboard_rs() {
        let tiff = encode(&sample_image(64, 40), ImageFormat::Tiff);
        let library_png = RustImageData::from_bytes(&tiff)
            .unwrap()
            .to_png()
            .unwrap()
            .get_bytes()
            .to_vec();

        let payload = raw_to_png(&raw(tiff, RawImageFormat::Tiff))
            .unwrap()
            .expect("tiff should convert");

        assert_eq!((payload.width, payload.height), (64, 40));
        assert_eq!(payload.bytes, library_png);
    }

    #[test]
    fn bmp_file_converts_to_png_with_the_same_pixels() {
        let image = sample_image(33, 17);
        let bmp = encode(&image, ImageFormat::Bmp);

        let payload = raw_to_png(&raw(bmp, RawImageFormat::Bmp))
            .unwrap()
            .expect("bmp should convert");

        let decoded = image::load_from_memory(&payload.bytes).unwrap();
        assert_eq!(decoded.to_rgba8(), image.to_rgba8());
    }

    #[test]
    fn dib_without_file_header_converts_to_png() {
        // A CF_DIBV5 block is a BMP without its 14-byte file header; with BI_BITFIELDS Windows
        // also puts the red/green/blue masks right after the info header, before the pixels.
        // The RGBA BMP from the encoder has a 108-byte V4 header and no such trailing masks.
        const FILE_HEADER: usize = 14;
        const V4_HEADER: usize = 108;
        let image = sample_image(20, 12);
        let bmp = encode(&image, ImageFormat::Bmp);
        let mut dib = bmp[FILE_HEADER..FILE_HEADER + V4_HEADER].to_vec();
        for mask in [0x00ff_0000_u32, 0x0000_ff00, 0x0000_00ff] {
            dib.extend_from_slice(&mask.to_le_bytes());
        }
        dib.extend_from_slice(&bmp[FILE_HEADER + V4_HEADER..]);

        let payload = raw_to_png(&raw(dib, RawImageFormat::DibV5))
            .unwrap()
            .expect("dib should convert");

        assert_eq!((payload.width, payload.height), (20, 12));
        let decoded = image::load_from_memory(&payload.bytes).unwrap();
        assert_eq!(decoded.to_rgba8(), image.to_rgba8());
    }

    #[test]
    fn dib_header_claiming_a_huge_image_is_refused_before_allocating() {
        // A bare BITMAPINFOHEADER (no pixels) claiming 65535 x 65535 at 32 bpp, about 17 GB.
        let mut dib = Vec::new();
        dib.extend_from_slice(&40_u32.to_le_bytes());
        dib.extend_from_slice(&65_535_i32.to_le_bytes());
        dib.extend_from_slice(&65_535_i32.to_le_bytes());
        dib.extend_from_slice(&1_u16.to_le_bytes());
        dib.extend_from_slice(&32_u16.to_le_bytes());
        dib.extend_from_slice(&[0; 24]);

        let result = raw_to_png(&raw(dib, RawImageFormat::DibV5));

        assert!(result.is_err());
    }

    #[test]
    fn bytes_are_only_decoded_as_their_own_format() {
        let bmp = encode(&sample_image(8, 8), ImageFormat::Bmp);

        assert!(raw_to_png(&raw(bmp, RawImageFormat::Tiff)).is_err());
    }

    #[test]
    fn undecodable_bytes_are_an_error() {
        let result = raw_to_png(&raw(b"not an image".to_vec(), RawImageFormat::Tiff));
        assert!(result.is_err());
    }
}
