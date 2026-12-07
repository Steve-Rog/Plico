//! Reports where the pointer is while a card is being dragged, so the shelf can highlight the
//! pinboard tab under it and handle a drop on its own window.
//!
//! The drag itself is the OS-native drag-out (`macos` / `windows` / the `drag` crate). Those APIs
//! do not tell the shelf about hovering, and Tauri's drag events only cover file drags on Windows,
//! so a small thread polls the cursor while the drag runs. The window frame is read once at the
//! start (it does not move during a drag), which keeps window calls off the polling thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::core::Result;

/// What the dragged card looks like next to the pointer (Windows draws it itself).
// Only the Windows drag image reads the fields; macOS lets AppKit draw the drag image.
#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "used only on Windows")
)]
#[derive(Debug, Clone)]
pub struct GhostSource {
    /// Type name shown at the top, already translated.
    pub title: String,
    /// Color of the content type, `0xRRGGBB`.
    pub tint: u32,
    /// Start of the text, for text cards.
    pub text: Option<String>,
    /// PNG bytes of the thumbnail, for image and file cards.
    pub png: Option<Vec<u8>>,
}

pub const DRAG_MOVED_EVENT: &str = "drag-out://moved";
pub const DRAG_ENDED_EVENT: &str = "drag-out://ended";

const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Pointer position in the window's client area, logical px (what `elementFromPoint` expects).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DragPoint {
    pub x: f64,
    pub y: f64,
    pub inside: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DragEndedPayload {
    item_id: String,
    #[serde(flatten)]
    point: DragPoint,
}

/// Client-area frame of the window at drag start.
#[derive(Debug, Clone, Copy)]
struct Frame {
    /// Top-left of the client area, physical px in Tauri's screen space.
    origin_x: f64,
    origin_y: f64,
    scale: f64,
    /// Client size, logical px.
    width: f64,
    height: f64,
}

struct Inner {
    app: AppHandle,
    label: String,
    item_id: String,
    frame: Frame,
    /// The Paste Stack panel, when it was on screen at drag start: a drop there adds the card.
    paste_stack_frame: Option<Frame>,
    active: AtomicBool,
    last: Mutex<Option<DragPoint>>,
}

/// One drag of one card. Clone freely; [`DragTracker::finish`] stops polling and reports the drop.
#[derive(Clone)]
pub struct DragTracker {
    inner: Arc<Inner>,
}

impl DragTracker {
    /// Reads the window frame and starts polling the cursor.
    pub fn start(
        app: &AppHandle,
        window: &WebviewWindow,
        item_id: String,
        ghost: Option<GhostSource>,
    ) -> Result<Self> {
        let frame = frame_of(window)?;
        let paste_stack_frame =
            crate::window::paste_stack::visible_window(app).and_then(|panel| frame_of(&panel).ok());

        let tracker = Self {
            inner: Arc::new(Inner {
                app: app.clone(),
                label: window.label().to_owned(),
                item_id,
                frame,
                paste_stack_frame,
                active: AtomicBool::new(true),
                last: Mutex::new(None),
            }),
        };

        let poller = tracker.clone();
        std::thread::spawn(move || {
            #[cfg(target_os = "windows")]
            let mut overlay = ghost
                .as_ref()
                .and_then(super::windows_overlay::GhostOverlay::new);
            #[cfg(not(target_os = "windows"))]
            let _ = ghost;

            while poller.inner.active.load(Ordering::Relaxed) {
                poller.report_move();

                #[cfg(target_os = "windows")]
                if let Some(overlay) = overlay.as_mut() {
                    poller.follow_with(overlay);
                }

                std::thread::sleep(POLL_INTERVAL);
            }
        });

        Ok(tracker)
    }

    /// Stops polling and tells the shelf where the drag ended. Safe to call more than once.
    pub fn finish(&self) {
        if !self.inner.active.swap(false, Ordering::Relaxed) {
            return;
        }

        self.add_if_dropped_on_paste_stack();

        let Some(point) = self.current_point() else {
            return;
        };
        let payload = DragEndedPayload {
            item_id: self.inner.item_id.clone(),
            point,
        };
        if let Err(err) =
            self.inner
                .app
                .emit_to(self.inner.label.as_str(), DRAG_ENDED_EVENT, payload)
        {
            log::warn!("emit {DRAG_ENDED_EVENT} failed: {err}");
        }
    }

    /// A card dropped on the Paste Stack panel joins the stack; the panel page only shows the
    /// copy cursor and ignores the dropped data. A drag cancelled with Esc over the panel also
    /// adds the card: the tracker only knows where the pointer ended.
    fn add_if_dropped_on_paste_stack(&self) {
        let Some(frame) = self.inner.paste_stack_frame else {
            return;
        };
        let Some(cursor) = cursor_position() else {
            return;
        };
        if !to_client_point(cursor, frame).inside {
            return;
        }

        let app = self.inner.app.clone();
        let ids = vec![self.inner.item_id.clone()];
        // Off the drag callback: adding may show the panel, which runs on the main thread.
        tauri::async_runtime::spawn(async move {
            if let Err(err) = crate::paste_stack::add(&app, &ids).await {
                log::warn!("add dropped card to paste stack failed: {err}");
            }
        });
    }

    fn report_move(&self) {
        let Some(point) = self.current_point() else {
            return;
        };

        let mut last = self
            .inner
            .last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *last == Some(point) {
            return;
        }
        *last = Some(point);
        drop(last);

        // `finish` may have run while this iteration was reading the pointer: no `moved` after `ended`.
        if !self.inner.active.load(Ordering::Relaxed) {
            return;
        }

        if let Err(err) = self
            .inner
            .app
            .emit_to(self.inner.label.as_str(), DRAG_MOVED_EVENT, point)
        {
            log::debug!("emit {DRAG_MOVED_EVENT} failed: {err}");
        }
    }

    /// Windows: keeps the ghost window next to the pointer while it is over the shelf.
    #[cfg(target_os = "windows")]
    fn follow_with(&self, overlay: &mut super::windows_overlay::GhostOverlay) {
        let Some(Cursor::Physical(x, y)) = cursor_position() else {
            return;
        };
        let inside = to_client_point(Cursor::Physical(x, y), self.inner.frame).inside;

        overlay.update((x as i32, y as i32), inside);
        overlay.pump();
    }

    fn current_point(&self) -> Option<DragPoint> {
        cursor_position().map(|cursor| to_client_point(cursor, self.inner.frame))
    }
}

/// Client-area frame of a window, read once.
fn frame_of(window: &WebviewWindow) -> Result<Frame> {
    let origin = window.inner_position().map_err(|e| anyhow::anyhow!(e))?;
    let size = window.inner_size().map_err(|e| anyhow::anyhow!(e))?;
    let scale = window.scale_factor().map_err(|e| anyhow::anyhow!(e))?;

    Ok(Frame {
        origin_x: f64::from(origin.x),
        origin_y: f64::from(origin.y),
        scale,
        width: f64::from(size.width) / scale,
        height: f64::from(size.height) / scale,
    })
}

/// Cursor position in the platform's own screen space; [`to_client_point`] converts it.
enum Cursor {
    /// macOS: global display points, top-left origin (CoreGraphics).
    #[cfg_attr(
        not(any(target_os = "macos", test)),
        allow(dead_code, reason = "used only on macOS and in tests")
    )]
    Logical(f64, f64),
    /// Windows: virtual-screen physical px.
    #[cfg_attr(
        not(any(target_os = "windows", test)),
        allow(dead_code, reason = "used only on Windows and in tests")
    )]
    Physical(f64, f64),
}

/// Converts the cursor into the window's client area, logical px, rounded to whole px so tiny
/// jitter does not flood the frontend with events.
fn to_client_point(cursor: Cursor, frame: Frame) -> DragPoint {
    let (x, y) = match cursor {
        Cursor::Logical(x, y) => (
            x - frame.origin_x / frame.scale,
            y - frame.origin_y / frame.scale,
        ),
        Cursor::Physical(x, y) => (
            (x - frame.origin_x) / frame.scale,
            (y - frame.origin_y) / frame.scale,
        ),
    };
    let (x, y) = (x.round(), y.round());

    DragPoint {
        x,
        y,
        inside: x >= 0.0 && y >= 0.0 && x < frame.width && y < frame.height,
    }
}

#[cfg(target_os = "macos")]
fn cursor_position() -> Option<Cursor> {
    use core_graphics::event::CGEvent;
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let point = CGEvent::new(source).ok()?.location();
    Some(Cursor::Logical(point.x, point.y))
}

#[cfg(target_os = "windows")]
fn cursor_position() -> Option<Cursor> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut point = POINT::default();
    // SAFETY: GetCursorPos only writes the POINT it is given.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some(Cursor::Physical(f64::from(point.x), f64::from(point.y)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Frame = Frame {
        origin_x: 200.0,
        origin_y: 1600.0,
        scale: 2.0,
        width: 1600.0,
        height: 340.0,
    };

    #[test]
    fn logical_cursor_is_offset_by_the_scaled_origin() {
        let point = to_client_point(Cursor::Logical(150.0, 810.0), FRAME);

        assert_eq!(
            point,
            DragPoint {
                x: 50.0,
                y: 10.0,
                inside: true
            }
        );
    }

    #[test]
    fn physical_cursor_is_offset_then_scaled() {
        let point = to_client_point(Cursor::Physical(300.0, 1620.0), FRAME);

        assert_eq!(
            point,
            DragPoint {
                x: 50.0,
                y: 10.0,
                inside: true
            }
        );
    }

    #[test]
    fn points_outside_the_client_area_are_flagged() {
        let above = to_client_point(Cursor::Logical(150.0, 790.0), FRAME);
        let right = to_client_point(Cursor::Logical(1800.0, 810.0), FRAME);

        assert!(!above.inside);
        assert!(!right.inside);
    }
}
