//! The QR code of a link: an SVG for its card, and the same drawing as a PNG for pasting. The code
//! holds the link itself, so it works without Plico and never expires.
//!
//! Modules that touch flow into each other and only free corners are round. The three finder
//! patterns are rounded squares. Black on white, which phones read best.

use std::fmt::Write;

use image::{ImageFormat, RgbImage};
use qrcodegen::{QrCode, QrCodeEcc};
use resvg::tiny_skia::{Color, Pixmap, Transform};
use resvg::usvg::{Options, Tree};

use crate::core::{AppError, Result};
use crate::i18n::commands::Key as CommandKey;

/// The pasted image is at least this wide, so it stays sharp in print and on slides.
const MIN_SIDE_PX: u32 = 1024;

/// White border the QR standard asks for, in modules: readers need it on any background.
const PASTED_BORDER: i32 = 4;

/// Border on the card, in modules: narrower, as room is short there.
const CARD_BORDER: i32 = 2;

/// Codes with more modules a side are drawn on the card with plain square modules on whole pixels:
/// there a module is under 3 px on a 1x screen, too small to look round, and blurred edges make the
/// code hard to read. The pasted image is large enough to be round always.
const MAX_ROUND_CARD_MODULES: i32 = 41;

/// Side of a finder pattern, in modules.
const FINDER: i32 = 7;

/// The QR code of `text` as an SVG for its card. Fails with a user-readable error when `text` is
/// too long for any QR code.
pub(crate) fn card_svg(text: &str) -> Result<String> {
    let code = encode(text)?;
    let is_round = code.size() <= MAX_ROUND_CARD_MODULES;

    Ok(draw(&code, CARD_BORDER, is_round))
}

/// The QR code of `text` as a large PNG; fails like [`card_svg`]. Every module is a whole number of
/// pixels, so straight edges stay sharp.
pub(super) fn qr_png(text: &str) -> Result<Vec<u8>> {
    let code = encode(text)?;
    let modules = (code.size() + 2 * PASTED_BORDER).unsigned_abs();
    let scale = MIN_SIDE_PX.div_ceil(modules);
    let side = modules * scale;

    let tree = Tree::from_str(&draw(&code, PASTED_BORDER, true), &Options::default())
        .map_err(AppError::clipboard)?;
    let mut pixmap = Pixmap::new(side, side)
        .ok_or_else(|| AppError::Clipboard("cannot allocate the QR code image".to_owned()))?;
    pixmap.fill(Color::WHITE);
    let zoom = side as f32 / tree.size().width();
    resvg::render(
        &tree,
        Transform::from_scale(zoom, zoom),
        &mut pixmap.as_mut(),
    );

    // Opaque everywhere: the alpha channel says nothing.
    let rgb = pixmap
        .data()
        .chunks_exact(4)
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    let image = RgbImage::from_raw(side, side, rgb)
        .ok_or_else(|| AppError::Clipboard("the QR code image has a wrong size".to_owned()))?;
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(AppError::clipboard)?;

    Ok(png.into_inner())
}

/// `Low` is the minimum: the encoder raises it when the same size has room for more.
fn encode(text: &str) -> Result<QrCode> {
    QrCode::encode_text(text, QrCodeEcc::Low)
        .map_err(|_| AppError::user(CommandKey::PasteAsTooLarge))
}

/// One unit of the SVG is one module.
fn draw(code: &QrCode, border: i32, is_round: bool) -> String {
    let size = code.size();
    let side = size + 2 * border;
    let mut modules = String::new();
    for y in 0..size {
        for x in 0..size {
            if !code.get_module(x, y) || (is_round && is_finder(x, y, size)) {
                continue;
            }
            // Outside the code `get_module` is false.
            let up = code.get_module(x, y - 1);
            let right = code.get_module(x + 1, y);
            let down = code.get_module(x, y + 1);
            let left = code.get_module(x - 1, y);
            let radius = |is_joined: bool| if is_joined || !is_round { 0.0 } else { 0.5 };
            let corners = [
                radius(up || left),
                radius(up || right),
                radius(down || right),
                radius(down || left),
            ];
            push_square(&mut modules, x as f32, y as f32, 1.0, corners);
        }
    }

    let mut finders = String::new();
    let corners = [(0, 0), (size - FINDER, 0), (0, size - FINDER)];
    for (x, y) in corners.into_iter().filter(|_| is_round) {
        let (x, y) = (x as f32, y as f32);
        push_square(&mut finders, x, y, 7.0, [2.0; 4]);
        push_square(&mut finders, x + 1.0, y + 1.0, 5.0, [1.25; 4]);
        push_square(&mut finders, x + 2.0, y + 2.0, 3.0, [1.0; 4]);
    }

    let rendering = if is_round {
        "geometricPrecision"
    } else {
        "crispEdges"
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{start} {start} {side} {side}" shape-rendering="{rendering}"><path fill="#fff" d="M{start} {start}h{side}v{side}h-{side}z"/><path d="{modules}"/><path fill-rule="evenodd" d="{finders}"/></svg>"##,
        start = -border,
    )
}

fn is_finder(x: i32, y: i32, size: i32) -> bool {
    let far = size - FINDER;

    (x < FINDER && (y < FINDER || y >= far)) || (x >= far && y < FINDER)
}

/// Adds a square to an SVG path; `corners` are the radii from the top left, clockwise.
fn push_square(path: &mut String, x: f32, y: f32, side: f32, corners: [f32; 4]) {
    let [tl, tr, br, bl] = corners;
    let (right, bottom) = (x + side, y + side);
    // Writing to a `String` cannot fail.
    let _ = write!(
        path,
        "M{} {y}H{}A{tr} {tr} 0 0 1 {right} {}V{}A{br} {br} 0 0 1 {} {bottom}H{}A{bl} {bl} 0 0 1 {x} {}V{}A{tl} {tl} 0 0 1 {} {y}z",
        x + tl,
        right - tr,
        y + tr,
        bottom - br,
        right - br,
        x + bl,
        bottom - bl,
        y + tl,
        x + tl,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_image_is_large_and_keeps_every_module() {
        let text = "https://example.com/?q=plico";
        let image = image::load_from_memory(&qr_png(text).unwrap())
            .unwrap()
            .to_rgb8();
        let code = encode(text).unwrap();
        let modules = (code.size() + 2 * PASTED_BORDER).unsigned_abs();
        let scale = image.width() / modules;

        assert_eq!(image.width(), image.height());
        assert!(image.width() >= MIN_SIDE_PX);
        assert_eq!(image.width() % modules, 0);
        for row in 0..modules {
            for column in 0..modules {
                let x = column.cast_signed() - PASTED_BORDER;
                let y = row.cast_signed() - PASTED_BORDER;
                if is_finder(x, y, code.size()) && (0..code.size()).contains(&x.min(y)) {
                    continue;
                }
                let expected = if code.get_module(x, y) {
                    [0; 3]
                } else {
                    [255; 3]
                };
                let center = image.get_pixel(column * scale + scale / 2, row * scale + scale / 2);
                assert_eq!(center.0, expected, "module {x},{y}");
            }
        }
    }

    #[test]
    fn only_a_dense_code_on_the_card_has_square_modules() {
        let is_square = |length: usize| {
            card_svg(&"a".repeat(length))
                .unwrap()
                .contains("crispEdges")
        };

        assert!(!is_square(60));
        assert!(is_square(300));
    }

    #[test]
    fn a_link_too_long_for_a_code_is_an_error() {
        let text = "a".repeat(3000);

        assert!(qr_png(&text).is_err());
        assert!(card_svg(&text).is_err());
    }
}
