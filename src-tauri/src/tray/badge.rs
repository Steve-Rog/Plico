//! The update dot drawn on the tray icon while a newer release can be installed. Pure: RGBA
//! pixels in, RGBA pixels out. Windows paints the dot into its colored frames; macOS cuts only
//! the hole into its template glyph (the menu bar tints templates in one color) and lays an
//! orange dot image, made by the same function on a blank canvas, over it.

/// Dot diameter as a share of the icon side.
const DOT_SIZE: f32 = 0.42;
/// Transparent ring cut around the dot, as a share of the icon side (at least one pixel), so
/// the dot stays readable where it overlaps the glyph.
const RING_SIZE: f32 = 0.08;

/// Plico coral (`coral` in `branding/plico/tokens/palette.json`), for a dark background
/// (the Windows dark taskbar; the macOS menu bar can be either, so it uses [`CORAL_DEEP`]).
#[cfg(target_os = "windows")]
pub const CORAL: [u8; 3] = [0xFF, 0x95, 0x63];
/// Deeper Plico orange (`coral-shadow`), readable on a light background too.
pub const CORAL_DEEP: [u8; 3] = [0xEE, 0x5E, 0x35];

/// Returns `rgba` (`side` × `side`, straight alpha) with a transparent ring in the top-right
/// corner and, when `fill` is set, a round dot of that color inside it; with `None` the dot's
/// place stays transparent too. Pixel edges are anti-aliased.
pub fn with_dot(rgba: &[u8], side: u32, fill: Option<[u8; 3]>) -> Vec<u8> {
    let rgb = fill.unwrap_or_default();
    let size = side as f32;
    let radius = size * DOT_SIZE / 2.0;
    let ring = (size * RING_SIZE).max(1.0);
    let (cx, cy) = (size - radius, radius);

    let mut out = rgba.to_vec();
    for (index, pixel) in out.chunks_exact_mut(4).enumerate() {
        let x = (index as u32 % side) as f32 + 0.5;
        let y = (index as u32 / side) as f32 + 0.5;
        let distance = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();

        // Glyph pixels fade out inside the ring, then the dot is painted over them.
        let kept = (distance - radius - ring).clamp(0.0, 1.0);
        let below = f32::from(pixel[3]) / 255.0 * kept;
        let dot = if fill.is_some() {
            (radius - distance + 0.5).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let alpha = dot + below * (1.0 - dot);
        if alpha <= 0.0 {
            pixel.fill(0);
            continue;
        }

        for channel in 0..3 {
            let mixed = (f32::from(rgb[channel]) * dot
                + f32::from(pixel[channel]) * below * (1.0 - dot))
                / alpha;
            pixel[channel] = mixed.round() as u8;
        }
        pixel[3] = (alpha * 255.0).round() as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(rgba: &[u8], side: u32, x: u32, y: u32) -> [u8; 4] {
        let start = ((y * side + x) * 4) as usize;
        rgba[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn dot_sits_in_the_top_right_corner() {
        let side = 32;
        let blank = vec![0u8; (side * side * 4) as usize];
        let badged = with_dot(&blank, side, Some([10, 20, 30]));

        assert_eq!(at(&badged, side, 25, 6), [10, 20, 30, 255]);
        assert_eq!(at(&badged, side, 2, 6)[3], 0);
        assert_eq!(at(&badged, side, 25, 28)[3], 0);
    }

    #[test]
    fn ring_clears_the_glyph_and_the_rest_is_untouched() {
        let side = 32;
        let solid = [200u8, 200, 200, 255].repeat((side * side) as usize);
        let badged = with_dot(&solid, side, Some([0, 0, 0]));
        // Dot radius 6.72 around (25.28, 6.72); the ring ends at 9.28 from the centre.
        assert_eq!(at(&badged, side, 25, 14)[3], 0);
        assert_eq!(at(&badged, side, 4, 28), [200, 200, 200, 255]);
        assert_eq!(badged.len(), solid.len());
    }

    #[test]
    fn without_fill_the_dot_is_a_hole() {
        let side = 32;
        let solid = [200u8, 200, 200, 255].repeat((side * side) as usize);
        let holed = with_dot(&solid, side, None);
        assert_eq!(at(&holed, side, 25, 6)[3], 0);
        assert_eq!(at(&holed, side, 4, 28), [200, 200, 200, 255]);
    }

    #[test]
    fn small_frames_keep_a_one_pixel_ring() {
        let side = 16;
        let solid = [255u8, 255, 255, 255].repeat((side * side) as usize);
        let badged = with_dot(&solid, side, Some([0, 0, 0]));
        // Radius 3.36 around (12.64, 3.36): the pixel just below the dot is in the ring.
        assert_eq!(at(&badged, side, 12, 7)[3], 0);
        assert_eq!(at(&badged, side, 12, 3), [0, 0, 0, 255]);
    }
}
