//! The card drawn next to the pointer while a card is dragged (Windows).
//!
//! It is used twice: as the shell's drag image for text drags (the data object is ours, so the shell
//! has no image unless we hand one over through `IDragSourceHelper`), and by the overlay window that
//! shows the card while the pointer is over the shelf itself.
//!
//! The card mimics the shelf cards: a rounded rectangle with a gradient in the color of the content
//! type, the type name, the start of the text or a thumbnail, and a thin light border. GDI draws the
//! text into a 32-bit DIB; a final pass shapes the corners and applies premultiplied alpha.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::Mutex;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush,
    GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_END_ELLIPSIS, DT_NOPREFIX,
    DT_SINGLELINE, DT_WORDBREAK, HBITMAP, HDC, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::Com::{CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDragSourceHelper, SHDRAGIMAGE};

use super::tracker::GhostSource;

const WIDTH: i32 = 176;
const HEIGHT: i32 = 140;
const RADIUS: f32 = 14.0;
const PADDING: i32 = 14;
/// Opacity of the card, 0–255.
const ALPHA: f32 = 242.0;
const BASE: (f32, f32, f32) = (28.0, 30.0, 36.0);
const MAX_CHARS: usize = 160;
const FW_NORMAL: i32 = 400;
const FW_SEMIBOLD: i32 = 600;
const CLEARTYPE_QUALITY: u32 = 5;

/// The card of the drag in progress, set by the drag command and read when the OS drag starts.
static CURRENT: Mutex<Option<GhostSource>> = Mutex::new(None);

pub fn remember(source: GhostSource) {
    if let Ok(mut current) = CURRENT.lock() {
        *current = Some(source);
    }
}

fn recall() -> Option<GhostSource> {
    CURRENT.lock().ok().and_then(|current| current.clone())
}

/// Gives the data object the drag image of the card being dragged. Best effort: without it the drag
/// still works, only the card under the pointer is missing outside the shelf.
pub fn set_drag_image(data_object: &IDataObject) {
    let Some(source) = recall() else {
        return;
    };

    // SAFETY: plain GDI / shell calls on handles created and released here.
    unsafe {
        let Some((bitmap, size)) = render_card(&source) else {
            return;
        };
        let helper: IDragSourceHelper =
            match CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) {
                Ok(helper) => helper,
                Err(err) => {
                    log::warn!("drag image: CoCreateInstance(IDragSourceHelper) failed: {err}");
                    let _ = DeleteObject(bitmap);
                    return;
                }
            };

        let image = SHDRAGIMAGE {
            sizeDragImage: size,
            // Where the pointer sits inside the image: at the top-left corner, so the card hangs below
            // and to the right and does not cover what the pointer is over.
            ptOffset: POINT { x: 0, y: 0 },
            hbmpDragImage: bitmap,
            crColorKey: COLORREF(0),
        };

        // On success the shell owns (and frees) the bitmap.
        if let Err(err) = helper.InitializeFromBitmap(&image, data_object) {
            log::warn!("drag image: InitializeFromBitmap failed: {err}");
            let _ = DeleteObject(bitmap);
        }
    }
}

fn mix(a: f32, b: f32, weight: f32) -> f32 {
    a * (1.0 - weight) + b * weight
}

/// Draws the card into a 32-bit top-down DIB with premultiplied alpha. The caller owns the bitmap.
pub(super) unsafe fn render_card(source: &GhostSource) -> Option<(HBITMAP, SIZE)> {
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(screen);
    ReleaseDC(None, screen);
    if dc.is_invalid() {
        return None;
    }

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: WIDTH,
            biHeight: -HEIGHT,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = null_mut();
    let Ok(bitmap) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(dc);
        return None;
    };
    if bits.is_null() {
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        return None;
    }

    let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (WIDTH * HEIGHT) as usize);
    let tint = (
        ((source.tint >> 16) & 0xFF) as f32,
        ((source.tint >> 8) & 0xFF) as f32,
        (source.tint & 0xFF) as f32,
    );
    fill_gradient(pixels, tint);

    let previous = SelectObject(dc, bitmap);
    SetBkMode(dc, TRANSPARENT);
    draw_texts(dc, source);
    // GDI may batch the text drawing; the pixels are read and rewritten directly below.
    let _ = GdiFlush();

    if let Some(png) = &source.png {
        composite_thumbnail(pixels, png);
    }
    shape_and_premultiply(pixels, tint);

    SelectObject(dc, previous);
    let _ = DeleteDC(dc);

    Some((
        bitmap,
        SIZE {
            cx: WIDTH,
            cy: HEIGHT,
        },
    ))
}

/// Vertical gradient: the content type's color at the top fading into the dark base.
fn fill_gradient(pixels: &mut [u32], tint: (f32, f32, f32)) {
    for y in 0..HEIGHT {
        let t = y as f32 / HEIGHT as f32;
        let weight = if t < 0.45 {
            mix(0.50, 0.14, t / 0.45)
        } else {
            mix(0.14, 0.0, (t - 0.45) / 0.55)
        };
        let r = mix(BASE.0, tint.0, weight) as u32;
        let g = mix(BASE.1, tint.1, weight) as u32;
        let b = mix(BASE.2, tint.2, weight) as u32;
        let row = (r << 16) | (g << 8) | b;

        let start = (y * WIDTH) as usize;
        pixels[start..start + WIDTH as usize].fill(row);
    }
}

unsafe fn draw_texts(dc: HDC, source: &GhostSource) {
    let make_font = |height: i32, weight: i32| {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    };

    let title_font = make_font(-15, FW_SEMIBOLD);
    let previous = SelectObject(dc, title_font);
    SetTextColor(dc, COLORREF(0x00_FF_FF_FF));
    let mut title: Vec<u16> = source.title.encode_utf16().collect();
    let mut title_area = RECT {
        left: PADDING,
        top: 11,
        right: WIDTH - PADDING,
        bottom: 33,
    };
    DrawTextW(
        dc,
        &mut title,
        &mut title_area,
        DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    if let Some(text) = &source.text {
        let body_font = make_font(-13, FW_NORMAL);
        SelectObject(dc, body_font);
        SetTextColor(dc, COLORREF(0x00_F0_EC_EA));
        let snippet: String = text.trim().chars().take(MAX_CHARS).collect();
        let mut wide: Vec<u16> = snippet.encode_utf16().collect();
        let mut area = RECT {
            left: PADDING,
            top: 40,
            right: WIDTH - PADDING,
            bottom: HEIGHT - 12,
        };
        DrawTextW(
            dc,
            &mut wide,
            &mut area,
            DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(dc, previous);
        let _ = DeleteObject(body_font);
    } else {
        SelectObject(dc, previous);
    }
    let _ = DeleteObject(title_font);
}

/// Draws a thumbnail (PNG bytes) centered in the body area.
fn composite_thumbnail(pixels: &mut [u32], png: &[u8]) {
    let Ok(image) = image::load_from_memory(png) else {
        return;
    };
    let max_width = (WIDTH - 2 * PADDING) as u32;
    let max_height = (HEIGHT - 52) as u32;
    let rgba = image.thumbnail(max_width, max_height).to_rgba8();
    let (width, height) = (rgba.width() as i32, rgba.height() as i32);
    let left = (WIDTH - width) / 2;
    let top = 40 + (max_height as i32 - height) / 2;

    for (index, source) in rgba.pixels().enumerate() {
        let x = left + index as i32 % width;
        let y = top + index as i32 / width;
        if x < 0 || y < 0 || x >= WIDTH || y >= HEIGHT {
            continue;
        }

        let [r, g, b, a] = source.0;
        let weight = f32::from(a) / 255.0;
        let target = &mut pixels[(y * WIDTH + x) as usize];
        let blend = |source: u8, shift: u32| {
            let current = ((*target >> shift) & 0xFF) as f32;
            mix(current, f32::from(source), weight) as u32
        };
        *target = (blend(r, 16) << 16) | (blend(g, 8) << 8) | blend(b, 0);
    }
}

/// Rounds the corners, adds the thin light border and premultiplies the color by the alpha.
fn shape_and_premultiply(pixels: &mut [u32], tint: (f32, f32, f32)) {
    let border = (
        mix(tint.0, 255.0, 0.55),
        mix(tint.1, 255.0, 0.55),
        mix(tint.2, 255.0, 0.55),
    );
    let half_width = WIDTH as f32 / 2.0;
    let half_height = HEIGHT as f32 / 2.0;

    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            // Signed distance to the rounded rectangle (negative inside).
            let px = (x as f32 + 0.5 - half_width).abs() - (half_width - RADIUS);
            let py = (y as f32 + 0.5 - half_height).abs() - (half_height - RADIUS);
            let outside = (px.max(0.0).powi(2) + py.max(0.0).powi(2)).sqrt();
            let distance = outside + px.max(py).min(0.0) - RADIUS;

            let coverage = (0.5 - distance).clamp(0.0, 1.0);
            let edge = (1.3 + distance).clamp(0.0, 1.0);
            let alpha = coverage * ALPHA / 255.0;

            let pixel = &mut pixels[(y * WIDTH + x) as usize];
            let channel = |shift: u32, light: f32| {
                let base = ((*pixel >> shift) & 0xFF) as f32;
                (mix(base, light, edge * 0.85) * alpha) as u32
            };
            let (r, g, b) = (
                channel(16, border.0),
                channel(8, border.1),
                channel(0, border.2),
            );
            *pixel = (((alpha * 255.0) as u32) << 24) | (r << 16) | (g << 8) | b;
        }
    }
}
