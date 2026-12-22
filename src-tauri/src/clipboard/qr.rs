//! The QR code of a link as an image, for pasting. The shelf draws its own small one.

use image::{ImageFormat, Rgb, RgbImage};
use qrcodegen::{QrCode, QrCodeEcc};

use crate::core::{AppError, Result};
use crate::i18n::commands::Key as CommandKey;

/// The image is at least this wide, so it stays sharp in print and on slides.
const MIN_SIDE_PX: u32 = 1024;

/// White border the QR standard asks for, in modules: readers need it on any background.
const QUIET_ZONE: u32 = 4;

/// Encodes `text` as a black on white PNG. Every module is a whole number of pixels, so its edges
/// stay sharp. Fails with a user-readable error when `text` is too long for any QR code.
pub(super) fn qr_png(text: &str) -> Result<Vec<u8>> {
    // `Low` is the minimum: the encoder raises it when the same size has room for more.
    let code = QrCode::encode_text(text, QrCodeEcc::Low)
        .map_err(|_| AppError::user(CommandKey::PasteAsTooLarge))?;
    let modules = code.size().unsigned_abs() + 2 * QUIET_ZONE;
    let scale = MIN_SIDE_PX.div_ceil(modules);
    let side = modules * scale;

    let module_at = |pixel: u32| (pixel / scale).cast_signed() - QUIET_ZONE.cast_signed();
    let image = RgbImage::from_fn(side, side, |x, y| {
        // Outside the code `get_module` is false: the quiet zone stays white.
        if code.get_module(module_at(x), module_at(y)) {
            Rgb([0; 3])
        } else {
            Rgb([255; 3])
        }
    });

    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(AppError::clipboard)?;

    Ok(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_the_code_large_with_a_white_border() {
        let text = "https://example.com/?q=plico";
        let image = image::load_from_memory(&qr_png(text).unwrap())
            .unwrap()
            .to_rgb8();
        let code = QrCode::encode_text(text, QrCodeEcc::Low).unwrap();
        let modules = code.size().unsigned_abs() + 2 * QUIET_ZONE;
        let scale = image.width() / modules;

        assert_eq!(image.width(), image.height());
        assert!(image.width() >= MIN_SIDE_PX);
        assert_eq!(image.width() % modules, 0);
        for y in 0..modules {
            for x in 0..modules {
                let is_border = [x, y]
                    .iter()
                    .any(|at| *at < QUIET_ZONE || *at >= modules - QUIET_ZONE);
                let is_dark = !is_border
                    && code.get_module(
                        (x - QUIET_ZONE).cast_signed(),
                        (y - QUIET_ZONE).cast_signed(),
                    );
                let expected = if is_dark { [0; 3] } else { [255; 3] };
                let center = image.get_pixel(x * scale + scale / 2, y * scale + scale / 2);
                assert_eq!(center.0, expected, "module {x},{y}");
            }
        }
    }

    #[test]
    fn a_link_too_long_for_a_code_is_an_error() {
        assert!(qr_png(&"a".repeat(3000)).is_err());
    }
}
