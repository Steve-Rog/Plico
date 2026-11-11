//! OS-level drag-out (dragging an item from the list into other apps).
//!
//! Kinds:
//! - Files / Image: local file paths.
//! - Text: plain text (`public.utf8-plain-text` / `CF_UNICODETEXT`).
//!
//! Platforms:
//! - macOS: our own [`macos`], vendored from `drag` v2.1.1 but with preview pixels independent
//!   of the display size:
//!   the `drag` crate uses `NSImage::size()` as the display size, so a high-resolution PNG flies
//!   that big;
//!   we always set `NSImage::setSize(POINT_SIZE)`.
//! - Windows: files reuse the `drag` crate (`IDataObject(CF_HDROP)` + `DoDragDrop`);
//!   text is our own [`windows`] (`drag`'s `DragItem::Data` is a dummy on Windows,
//!   it always drags a "./" folder instead of the data).
//!
//! Threads:
//! - macOS: `beginDraggingSession` must run on the main thread; the commands use
//!   `app.run_on_main_thread`.
//! - Windows: `DoDragDrop` must run on the thread that owns the window (= Tauri main thread) and
//!   blocks until the drop;
//!   the commands use `run_on_main_thread` + `mpsc` to wait.

use std::path::PathBuf;

use tauri::WebviewWindow;

use crate::core::{AppError, Result};

pub mod tracker;

/// Windows: remembers the card of the drag about to start, for its drag image.
pub fn set_current_ghost(source: tracker::GhostSource) {
    #[cfg(target_os = "windows")]
    windows_dragimage::remember(source);
    #[cfg(not(target_os = "windows"))]
    let _ = source;
}

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "windows")]
mod windows_dragimage;

#[cfg(target_os = "windows")]
mod windows_overlay;

/// Starts a file drag-out.
///
/// `preview_png` is the preview that follows the cursor (PNG bytes); with `None`
/// the first path is used (on macOS NSImage handles images / PDFs, other file types may be blank).
/// Callers should pass the file-type icon from [`crate::clipboard::icon::icon_png`] so the
/// fallback is not needed.
pub fn start_drag_files(
    window: &WebviewWindow,
    paths: Vec<PathBuf>,
    preview_png: Option<Vec<u8>>,
    on_end: impl Fn() + Send + 'static,
) -> Result<()> {
    if paths.is_empty() {
        return Err(AppError::Clipboard("drag-out: empty path list".to_string()));
    }

    #[cfg(target_os = "macos")]
    {
        macos::start_drag_files(window, paths, preview_png, move |result| {
            log::debug!("drag-out finished: {result:?}");
            on_end();
        })
    }

    // `DoDragDrop` blocks until the drop, so the drag is over when this returns.
    #[cfg(target_os = "windows")]
    {
        let result = windows::start_drag_files(window, paths, preview_png);
        on_end();
        result
    }
}

/// Starts a text drag-out.
///
/// `plain` is required (`public.utf8-plain-text` / `CF_UNICODETEXT`); `html` / `rtf` are
/// optional;
/// when `Some` their pasteboard types are declared too, and the receiver picks its preferred
/// format
/// (Word / Pages take RTF; browsers / rich editors HTML; plain-text apps plain).
///
/// `preview_png` is the preview next to the cursor; on macOS a missing one gives an empty
/// NSImage, Windows draws its own card.
pub fn start_drag_text(
    window: &WebviewWindow,
    plain: String,
    html: Option<String>,
    rtf: Option<String>,
    preview_png: Option<Vec<u8>>,
    on_end: impl Fn() + Send + 'static,
) -> Result<()> {
    if plain.is_empty() {
        return Err(AppError::Clipboard("drag-out: empty text".to_string()));
    }

    #[cfg(target_os = "macos")]
    {
        macos::start_drag_text(window, plain, html, rtf, preview_png, move |result| {
            log::debug!("drag-out finished: {result:?}");
            on_end();
        })
    }

    #[cfg(target_os = "windows")]
    {
        let result =
            windows::start_drag_text(window, &plain, html.as_deref(), rtf.as_deref(), preview_png);
        on_end();
        result
    }
}
