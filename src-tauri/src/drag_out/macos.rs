//! macOS drag-out (vendored from the macOS path of `drag` v2.1.1, with two changes):
//!
//! 1. **Preview size independent of DPI**: it always calls `NSImage::setSize(POINT_SIZE ×
//!    POINT_SIZE)`,
//!    drawing a high-resolution PNG (e.g. 256 px) as Retina @2x in a [`POINT_SIZE`] pt box:
//!    `POINT_SIZE` sets the size next to the cursor, the source PNG's pixels set the sharpness.
//!    The `drag` crate uses `img.size()` as the display size (pixels == points),
//!    so a 256 px PNG flies at 256 pt: it cannot be both sharp and not too big.
//! 2. **`WebviewWindow::ns_view` directly**, without `raw-window-handle` (one crate less).
//!
//! The rest (NSDraggingItem / NSPasteboardItem / DragRsSource, ...) is copied one to one,
//! only the use paths are tidied.

use std::ffi::c_void;
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApp, NSAttributedStringNSStringDrawing, NSBezierPath, NSColor, NSDraggingContext,
    NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent, NSEventModifierFlags,
    NSEventType, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSImage,
    NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSPasteboardItem, NSView,
};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSMutableArray, NSPoint, NSRect, NSSize, NSString, NSURL,
};
use tauri::WebviewWindow;

use crate::core::{AppError, Result};

/// Display size of the drag preview (pt). The source PNG needs `POINT_SIZE * scale` pixels
/// (scale=2 on Retina)
/// to stay sharp; the caller currently passes a 256 px PNG, a 128 pt box at @2x.
const POINT_SIZE: f64 = 128.0;

/// `public.utf8-plain-text` UTI; NSPasteboard's built-in UTF-8 text type.
const UTI_UTF8_PLAIN_TEXT: &str = "public.utf8-plain-text";
/// `public.html` UTI; NSPasteboard's built-in HTML type.
const UTI_HTML: &str = "public.html";
/// `public.rtf` UTI; NSPasteboard's built-in RTF type.
const UTI_RTF: &str = "public.rtf";

type OnDropCallback = Box<dyn Fn(DragResult) + Send>;

#[derive(Debug, Clone, Copy)]
pub enum DragResult {
    Dropped,
    Cancel,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PlicoDragSource"]
    #[ivars = DragSourceIvars]
    struct DragSource;

    unsafe impl NSObjectProtocol for DragSource {}

    unsafe impl NSDraggingSource for DragSource {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        unsafe fn dragging_session(
            &self,
            _session: &NSDraggingSession,
            _context: NSDraggingContext,
        ) -> objc2_app_kit::NSDragOperation {
            objc2_app_kit::NSDragOperation::Copy
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        unsafe fn dragging_session_end(
            &self,
            _session: &NSDraggingSession,
            _ended_at_point: NSPoint,
            operation: objc2_app_kit::NSDragOperation,
        ) {
            let callback = &self.ivars().on_drop;
            if operation == objc2_app_kit::NSDragOperation::None {
                (callback)(DragResult::Cancel);
            } else {
                (callback)(DragResult::Dropped);
            }
        }
    }
);

struct DragSourceIvars {
    on_drop: OnDropCallback,
}

impl DragSource {
    fn new<F: Fn(DragResult) + Send + 'static>(
        on_drop: F,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DragSourceIvars {
            on_drop: Box::new(on_drop),
        });
        unsafe { msg_send![super(this), init] }
    }
}

/// Starts a file drag-out on `window`.
///
/// `preview_png` is the high-resolution source image (256 px recommended), fitted into the
/// [`POINT_SIZE`] box;
/// with `None` `NSImage` references the first path itself (images / PDFs get a QuickLook
/// thumbnail,
/// other file types may be blank).
///
/// **Must run on the main thread.** The commands dispatch it with `app.run_on_main_thread`.
pub fn start_drag_files<F: Fn(DragResult) + Send + 'static>(
    window: &WebviewWindow,
    paths: Vec<PathBuf>,
    preview_png: Option<Vec<u8>>,
    on_drop: F,
) -> Result<()> {
    if paths.is_empty() {
        return Err(AppError::Clipboard("drag-out: empty path list".to_string()));
    }

    unsafe {
        let img = build_preview_image(preview_png, paths.first())?;

        let dragging_items = NSMutableArray::new();
        for path in &paths {
            let nsurl = NSURL::fileURLWithPath_isDirectory(
                &NSString::from_str(&path.display().to_string()),
                false,
            );
            let item = NSDraggingItem::initWithPasteboardWriter(
                NSDraggingItem::alloc(),
                &ProtocolObject::from_retained(nsurl),
            );
            dragging_items.addObject(&*item);
        }

        begin_drag_session(window, &dragging_items, &img, on_drop)
    }
}

/// Starts a text drag-out on `window` (plain + optional html / rtf).
///
/// Several `setString:forType:` on one `NSPasteboardItem` let AppKit offer the receiver its
/// preferred format:
/// Word / Pages take RTF, browsers / rich editors take HTML, plain-text apps fall back to plain.
///
/// **Must run on the main thread.**
pub fn start_drag_text<F: Fn(DragResult) + Send + 'static>(
    window: &WebviewWindow,
    plain: String,
    html: Option<String>,
    rtf: Option<String>,
    preview_png: Option<Vec<u8>>,
    on_drop: F,
) -> Result<()> {
    if plain.is_empty() {
        return Err(AppError::Clipboard("drag-out: empty text".to_string()));
    }

    unsafe {
        // The caller's PNG first; when missing or undecodable, a text card is drawn from plain,
        // more telling than a generic app icon (like Safari's text drag preview).
        let img = build_preview_image(preview_png, None)
            .unwrap_or_else(|_| render_text_preview_image(&plain));

        let pb_item = NSPasteboardItem::new();
        let _ = pb_item.setString_forType(
            &NSString::from_str(&plain),
            &NSString::from_str(UTI_UTF8_PLAIN_TEXT),
        );
        if let Some(html) = html.as_deref() {
            let _ =
                pb_item.setString_forType(&NSString::from_str(html), &NSString::from_str(UTI_HTML));
        }
        if let Some(rtf) = rtf.as_deref() {
            let _ =
                pb_item.setString_forType(&NSString::from_str(rtf), &NSString::from_str(UTI_RTF));
        }

        let dragging_items = NSMutableArray::new();
        let item = NSDraggingItem::initWithPasteboardWriter(
            NSDraggingItem::alloc(),
            &ProtocolObject::from_retained(pb_item),
        );
        dragging_items.addObject(&*item);

        begin_drag_session(window, &dragging_items, &img, on_drop)
    }
}

/// Common dragging-session start: takes ns_view / contentView, builds a mouseDragged NSEvent,
/// gives every dragging item the same preview (centered on the cursor), calls
/// `beginDraggingSession`.
unsafe fn begin_drag_session<F: Fn(DragResult) + Send + 'static>(
    window: &WebviewWindow,
    dragging_items: &NSMutableArray<NSDraggingItem>,
    img: &NSImage,
    on_drop: F,
) -> Result<()> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| AppError::Clipboard("start_drag must run on main thread".to_string()))?;

    let ns_view_ptr = window.ns_view().map_err(|err| {
        log::error!("drag: get ns_view failed: {err}");
        AppError::clipboard(err)
    })?;
    let ns_view = &*(ns_view_ptr as *const c_void as *const NSView);
    let ns_window = ns_view
        .window()
        .ok_or_else(|| AppError::Clipboard("ns_view has no window".to_string()))?;
    let content_view = ns_window
        .contentView()
        .ok_or_else(|| AppError::Clipboard("ns_window has no contentView".to_string()))?;

    let cursor: NSPoint = ns_window.mouseLocationOutsideOfEventStream();

    // Key point: normalize the NSImage's logical size: the long side is POINT_SIZE pt, the short
    // side scaled by the PNG's ratio,
    // independent of the source pixels. A square source (an OS file icon) gives
    // POINT_SIZE×POINT_SIZE;
    // a long rectangle (a card snapshot) keeps its ratio instead of being squashed.
    let raw = img.size();
    let (disp_w, disp_h) = if raw.width > 0.0 && raw.height > 0.0 {
        let longest = raw.width.max(raw.height);
        let scale = POINT_SIZE / longest;
        (raw.width * scale, raw.height * scale)
    } else {
        (POINT_SIZE, POINT_SIZE)
    };
    img.setSize(NSSize::new(disp_w, disp_h));

    let image_rect = NSRect::new(
        NSPoint::new(cursor.x - disp_w / 2.0, cursor.y - disp_h / 2.0),
        NSSize::new(disp_w, disp_h),
    );
    for i in 0..dragging_items.count() {
        let item = dragging_items.objectAtIndex(i);
        item.setDraggingFrame_contents(image_rect, Some(img));
    }

    let current_event = NSApp(mtm).currentEvent();
    let timestamp = current_event.map(|e| e.timestamp()).unwrap_or(0.0);
    let window_number = ns_window.windowNumber();

    let drag_event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDragged,
        cursor,
        NSEventModifierFlags::empty(),
        timestamp,
        window_number,
        None,
        0,
        1,
        1.0,
    ).ok_or_else(|| AppError::Clipboard("create NSEvent failed".to_string()))?;

    let source = DragSource::new(on_drop, mtm);

    let _ = content_view.beginDraggingSessionWithItems_event_source(
        dragging_items,
        &drag_event,
        &ProtocolObject::<dyn NSDraggingSource>::from_retained(source),
    );

    Ok(())
}

/// The given PNG bytes first; when empty or undecodable, `initByReferencingFile` on the first path.
unsafe fn build_preview_image(
    preview_png: Option<Vec<u8>>,
    fallback_path: Option<&PathBuf>,
) -> Result<Retained<NSImage>> {
    if let Some(bytes) = preview_png {
        let data = objc2_foundation::NSData::from_vec(bytes);
        if let Some(img) = NSImage::initWithData(NSImage::alloc(), &data) {
            return Ok(img);
        }
    }

    let path =
        fallback_path.ok_or_else(|| AppError::Clipboard("no preview image source".to_string()))?;
    NSImage::initByReferencingFile(
        NSImage::alloc(),
        &NSString::from_str(&path.to_string_lossy()),
    )
    .ok_or_else(|| AppError::Clipboard("NSImage init failed".to_string()))
}

/// Side of the text preview (pt, square). `begin_drag_session` scales it to `POINT_SIZE`;
/// it is drawn on a 2× `POINT_SIZE` NSImage so the preview stays Retina-sharp.
const TEXT_PREVIEW_PT: f64 = POINT_SIZE * 2.0;
/// Most characters in the text preview; longer text is cut with an ellipsis, so huge content
/// does not slow layout.
const TEXT_PREVIEW_MAX_CHARS: usize = 280;

/// Draws `text` into a text-card NSImage for the drag preview,
/// looking like Safari's text drag (white rounded card + black text + margins).
///
/// How: `NSImage::lockFocus` → fill white → `NSAttributedString::drawInRect`.
/// Must run on the main thread (same side as `begin_drag_session`).
#[allow(
    deprecated,
    reason = "lockFocus/unlockFocus still work; the drawingHandler block API is too heavy from Rust"
)]
unsafe fn render_text_preview_image(text: &str) -> Retained<NSImage> {
    let size = NSSize::new(TEXT_PREVIEW_PT, TEXT_PREVIEW_PT);
    let img = NSImage::initWithSize(NSImage::alloc(), size);

    let snippet = clamp_text(text, TEXT_PREVIEW_MAX_CHARS);
    let ns_text = NSString::from_str(&snippet);

    // Font size from the preview box: about 7 visible lines, with some air.
    let font = NSFont::systemFontOfSize(20.0);
    let color = NSColor::labelColor();
    let para = NSMutableParagraphStyle::new();
    para.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByWordWrapping);

    let keys: [&objc2_foundation::NSAttributedStringKey; 3] = [
        NSFontAttributeName,
        NSForegroundColorAttributeName,
        NSParagraphStyleAttributeName,
    ];
    let values: [Retained<objc2::runtime::AnyObject>; 3] = [
        Retained::cast_unchecked(font),
        Retained::cast_unchecked(color),
        Retained::cast_unchecked(para),
    ];
    let attrs = NSDictionary::from_retained_objects(&keys, &values);

    let attr_str = NSAttributedString::initWithString_attributes(
        NSAttributedString::alloc(),
        &ns_text,
        Some(&attrs),
    );

    img.lockFocus();

    // Rounded white card: clip to the rounded path, then fill the background; the text then
    // stays inside the corners.
    // Colors are NSColor semantic colors (textBackgroundColor / labelColor),
    // so they follow the system appearance like the app's theme.
    let full_rect = NSRect::new(NSPoint::ZERO, size);
    let corner_radius = 20.0;
    let clip_path = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
        full_rect,
        corner_radius,
        corner_radius,
    );
    clip_path.addClip();

    // Glass-like: the dragged card lets the content below show through (matches the shelf cards).
    let bg = NSColor::textBackgroundColor().colorWithAlphaComponent(0.72);
    bg.setFill();
    clip_path.fill();

    // Text area: 16 pt margin on every side
    let padding = 16.0;
    let text_rect = NSRect::new(
        NSPoint::new(padding, padding),
        NSSize::new(size.width - padding * 2.0, size.height - padding * 2.0),
    );
    attr_str.drawInRect(text_rect);

    img.unlockFocus();

    img
}

/// Cuts and tidies lines: overlong text gets an ellipsis; runs of blank lines become one newline,
/// so the preview is not all blank.
fn clamp_text(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut last_was_newline = false;
    for ch in text.chars() {
        if out.chars().count() >= max_chars {
            out.push('…');
            break;
        }
        if ch == '\n' {
            if last_was_newline {
                continue;
            }
            last_was_newline = true;
            out.push('\n');
        } else if ch == '\r' {
            continue;
        } else {
            last_was_newline = false;
            out.push(ch);
        }
    }
    out
}
