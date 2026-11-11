//! The image that follows the pointer while a text card is dragged (Windows).
//!
//! Files and images get their ghost from the `drag` crate; the text data object is ours, so the
//! shell has no image for it unless we hand one over through `IDragSourceHelper`. The card is drawn
//! with GDI: a dark translucent rectangle with the first lines of the text.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject,
    DrawTextW, FillRect, GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS,
    DT_END_ELLIPSIS, DT_NOPREFIX, DT_WORDBREAK, FW_NORMAL, HBITMAP, OUT_DEFAULT_PRECIS,
    TRANSPARENT,
};
use windows::Win32::System::Com::{CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDragSourceHelper, SHDRAGIMAGE};

const GHOST_WIDTH: i32 = 200;
const GHOST_HEIGHT: i32 = 76;
const PADDING: i32 = 10;
/// Opacity of the card, 0–255. Translucent like the macOS drag image.
const ALPHA: u32 = 0xE0;
/// Longest text handed to the renderer; the rest would never be visible.
const MAX_CHARS: usize = 160;

/// Gives the data object a drag image showing the start of `text`. Best effort: without it the drag
/// still works, only the card under the pointer is missing.
pub fn set_text_drag_image(data_object: &IDataObject, text: &str) {
    // SAFETY: plain GDI / shell calls on handles created and released here.
    unsafe {
        let Some((bitmap, _)) = render_text_card(text) else {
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
            sizeDragImage: SIZE {
                cx: GHOST_WIDTH,
                cy: GHOST_HEIGHT,
            },
            // Where the pointer sits inside the image: near the top-left corner, so the card hangs
            // below and to the right and does not cover what the pointer is over.
            ptOffset: POINT { x: 12, y: 12 },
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

/// Draws the card into a 32-bit top-down DIB with premultiplied alpha. The caller owns the bitmap.
pub(super) unsafe fn render_text_card(text: &str) -> Option<(HBITMAP, SIZE)> {
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(screen);
    ReleaseDC(None, screen);
    if dc.is_invalid() {
        return None;
    }

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: GHOST_WIDTH,
            biHeight: -GHOST_HEIGHT,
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

    let previous = SelectObject(dc, bitmap);

    let border = CreateSolidBrush(COLORREF(0x00_E0_BE_9C));
    let brush = CreateSolidBrush(COLORREF(0x00_6E_52_4A));
    let full = RECT {
        left: 0,
        top: 0,
        right: GHOST_WIDTH,
        bottom: GHOST_HEIGHT,
    };
    FillRect(dc, &full, border);
    let inner = RECT {
        left: 1,
        top: 1,
        right: GHOST_WIDTH - 1,
        bottom: GHOST_HEIGHT - 1,
    };
    FillRect(dc, &inner, brush);
    let _ = DeleteObject(border);
    let _ = DeleteObject(brush);

    let font = CreateFontW(
        -15,
        0,
        0,
        0,
        FW_NORMAL.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        5, // CLEARTYPE_QUALITY
        0,
        w!("Segoe UI"),
    );
    let previous_font = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(0x00_FF_FF_FF));

    let snippet: String = text.trim().chars().take(MAX_CHARS).collect();
    let mut wide: Vec<u16> = snippet.encode_utf16().collect();
    let mut area = RECT {
        left: PADDING,
        top: PADDING,
        right: GHOST_WIDTH - PADDING,
        bottom: GHOST_HEIGHT - PADDING,
    };
    DrawTextW(
        dc,
        &mut wide,
        &mut area,
        DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
    );

    // GDI leaves the alpha byte at 0: make every pixel translucent and premultiply its color.
    let pixels =
        std::slice::from_raw_parts_mut(bits as *mut u32, (GHOST_WIDTH * GHOST_HEIGHT) as usize);
    for pixel in pixels {
        let channel = |shift: u32| (((*pixel >> shift) & 0xFF) * ALPHA / 255) << shift;
        *pixel = (ALPHA << 24) | channel(16) | channel(8) | channel(0);
    }

    SelectObject(dc, previous_font);
    let _ = DeleteObject(font);
    SelectObject(dc, previous);
    let _ = DeleteDC(dc);

    Some((
        bitmap,
        SIZE {
            cx: GHOST_WIDTH,
            cy: GHOST_HEIGHT,
        },
    ))
}
