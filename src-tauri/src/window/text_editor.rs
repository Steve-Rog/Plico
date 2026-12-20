//! Text editor window: a focusable window above the shelf where a text item is edited.
//!
//! Rust creates it on demand (`DestroyWhenIdle`), places it in the free space above the shelf,
//! gives it keyboard focus without activating the app (macOS NSPanel, like the shelf) and keeps the
//! shelf from hiding while it is open. The page pulls the current session on its first render and
//! follows `text-editor://session` afterwards; it loads and saves the text through the usual item
//! commands.

#![allow(
    clippy::unused_unit,
    reason = "`tauri_panel!` expands to code that returns `()` explicitly"
)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use super::{get_window, lifecycle, preview, CLIPBOARD_WINDOW_LABEL};
use crate::core::sync::LockExt;
use crate::core::Result;

#[cfg(target_os = "macos")]
use tauri_nspanel::{
    tauri_panel, CollectionBehavior, ManagerExt, PanelLevel, StyleMask, WebviewWindowExt,
};

pub const TEXT_EDITOR_WINDOW_LABEL: &str = "text-editor";

/// Session change event, sent to the editor window only. `null` closes the editor page.
const TEXT_EDITOR_SESSION_EVENT: &str = "text-editor://session";

/// Largest editor size, in logical pixels: wide enough for long lines, not a full-screen sheet.
const EDITOR_MAX_WIDTH: f64 = 960.0;
const EDITOR_MAX_HEIGHT: f64 = 900.0;
/// Size used when there is no room above the shelf (shelf centered, small screen).
const EDITOR_CENTERED_HEIGHT: f64 = 720.0;
const EDITOR_MIN_HEIGHT: f64 = 280.0;
/// Distance from the work-area edges and from the shelf's top edge.
const EDITOR_MARGIN: f64 = 24.0;
const EDITOR_GAP: f64 = 12.0;
/// Matches `rounded-3.5` on the page.
#[cfg(target_os = "macos")]
const EDITOR_CORNER_RADIUS: f64 = 14.0;

static SESSION_ID: AtomicU64 = AtomicU64::new(0);
/// The open edit; `Some` means the editor is open and the shelf must not hide on blur. Locked only
/// briefly, never across a main-thread call (the shelf's resign-key handler reads it there).
static SESSION: Mutex<Option<TextEditorSession>> = Mutex::new(None);
/// Serializes window creation (two quick ⌘E presses must not build the window twice).
static BUILD_LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
tauri_panel! {
    panel!(TextEditorPanel {
        config: {
            is_floating_panel: true,
            can_become_key_window: true,
            can_become_main_window: false
        }
    })
}

/// What the editor window edits.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEditorSession {
    /// New for every open, so the page can drop a stale text load.
    pub session_id: u64,
    pub item_id: String,
    /// HTML / RTF item: saved as plain text, the page warns about it.
    pub rich_text: bool,
}

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// Whether the editor is open (the shelf's auto-hide checks it).
pub fn is_open() -> bool {
    lock_session().is_some()
}

/// The current session, for the editor page's first render.
pub fn current_session() -> Option<TextEditorSession> {
    lock_session().clone()
}

/// Opens the editor for a text item, above the shelf, with keyboard focus. While an edit is open
/// the editor only comes back to the front: a second item must not replace unsaved text.
pub fn open(app: &AppHandle, item_id: String, rich_text: bool) -> Result<()> {
    if let Err(err) = preview::close_clipboard_preview_now(app) {
        log::warn!("close preview before the text editor failed: {err}");
    }

    let session = {
        let mut current = lock_session();
        if current.is_some() {
            drop(current);
            return focus(app);
        }

        // Set before the editor takes focus: the shelf's resign-key / outside-click must not
        // hide it.
        let session = TextEditorSession {
            session_id: SESSION_ID.fetch_add(1, Ordering::SeqCst) + 1,
            item_id,
            rich_text,
        };
        *current = Some(session.clone());
        session
    };

    let window = match ensure_window(app) {
        Ok(window) => window,
        Err(err) => {
            *lock_session() = None;
            return Err(err);
        }
    };
    // Visible for the lifecycle at once, so an idle destroy pending from the last close cannot
    // take the window while it opens.
    lifecycle::on_shown(app, TEXT_EDITOR_WINDOW_LABEL);

    if let Err(err) = place_window(app, &window) {
        log::warn!("place text editor window failed: {err}");
    }

    // The page also pulls the session when it mounts, so a lost event is not fatal.
    if let Err(err) = app.emit_to(
        TEXT_EDITOR_WINDOW_LABEL,
        TEXT_EDITOR_SESSION_EVENT,
        Some(&session),
    ) {
        log::warn!("emit text editor session failed: {err}");
    }

    if let Err(err) = show_and_focus(app, &window) {
        if let Err(close_err) = close(app) {
            log::warn!("roll back a failed text editor open failed: {close_err}");
        }
        return Err(err);
    }

    Ok(())
}

/// Brings the open editor back to the front with keyboard focus. The shelf calls this instead of
/// pasting or hiding while an edit is open, so its keys and clicks cannot drop unsaved text.
pub fn focus(app: &AppHandle) -> Result<()> {
    if !is_open() {
        return Ok(());
    }

    let window = get_window(app, TEXT_EDITOR_WINDOW_LABEL)?;
    show_and_focus(app, &window)?;

    // Closed while it was coming to the front (Save in the same instant): put it away again.
    if !is_open() {
        hide_window_only(app, &window)?;
    }

    Ok(())
}

/// Closes the editor (save done or cancelled) and gives the keyboard back to the shelf.
pub fn close(app: &AppHandle) -> Result<()> {
    if !hide(app)? {
        return Ok(());
    }

    let shelf_visible = get_window(app, CLIPBOARD_WINDOW_LABEL)
        .ok()
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);

    #[cfg(target_os = "macos")]
    if shelf_visible {
        super::macos::make_clipboard_panel_key(app)?;
    }

    #[cfg(target_os = "windows")]
    super::windows::release_text_editor_focus(app, shelf_visible)?;

    Ok(())
}

/// The shelf is hiding (paste, shortcut, Esc): the editor goes with it, its unsaved text is
/// dropped.
pub fn close_for_clipboard_hide(app: &AppHandle) {
    match hide(app) {
        #[cfg(target_os = "windows")]
        Ok(true) => {
            if let Err(err) = super::windows::release_text_editor_focus(app, false) {
                log::warn!("release text editor focus on shelf hide failed: {err}");
            }
        }
        Ok(_) => {}
        Err(err) => log::warn!("close text editor on shelf hide failed: {err}"),
    }
}

/// Builds the editor window on demand (destroyed when idle, not declared in `tauri.conf.json`).
/// It starts hidden; [`open`] places and shows it.
pub fn build_text_editor_window(app: &AppHandle) -> Result<()> {
    let _guard = BUILD_LOCK.lock_or_recover();

    if app.get_webview_window(TEXT_EDITOR_WINDOW_LABEL).is_some() {
        return Ok(());
    }

    let window = WebviewWindowBuilder::new(
        app,
        TEXT_EDITOR_WINDOW_LABEL,
        WebviewUrl::App("index.html/#/text-editor".into()),
    )
    .title("Plico")
    .inner_size(EDITOR_MAX_WIDTH, EDITOR_CENTERED_HEIGHT)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .always_on_top(true)
    .decorations(false)
    .shadow(false)
    .transparent(true)
    .skip_taskbar(true)
    .focused(false)
    .accept_first_mouse(true)
    .disable_drag_drop_handler()
    .visible(false)
    .build()
    .map_err(|err| anyhow::anyhow!("build text editor window: {err}"))?;

    #[cfg(target_os = "macos")]
    super::macos::apply_hud_material(&window, EDITOR_CORNER_RADIUS);
    #[cfg(not(target_os = "macos"))]
    let _ = window;

    Ok(())
}

/// Hides the editor window and clears the session; `false` when it was not open.
fn hide(app: &AppHandle) -> Result<bool> {
    if lock_session().take().is_none() {
        return Ok(false);
    }

    let Some(window) = app.get_webview_window(TEXT_EDITOR_WINDOW_LABEL) else {
        return Ok(true);
    };

    if let Err(err) = window.emit_to(
        TEXT_EDITOR_WINDOW_LABEL,
        TEXT_EDITOR_SESSION_EVENT,
        Option::<TextEditorSession>::None,
    ) {
        log::warn!("emit text editor close failed: {err}");
    }

    hide_window_only(app, &window)?;

    Ok(true)
}

/// Platform hide of the editor window; the lifecycle starts its idle timer.
fn hide_window_only(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        let handle = app.clone();
        app.run_on_main_thread(move || {
            if let Ok(panel) = handle.get_webview_panel(TEXT_EDITOR_WINDOW_LABEL) {
                panel.hide();
            }
        })
        .map_err(|e| anyhow::anyhow!(e))?;
    }

    #[cfg(target_os = "windows")]
    window.hide().map_err(|e| anyhow::anyhow!(e))?;

    lifecycle::on_hidden(app, TEXT_EDITOR_WINDOW_LABEL, "text-editor-close");

    Ok(())
}

fn lock_session() -> std::sync::MutexGuard<'static, Option<TextEditorSession>> {
    SESSION.lock_or_recover()
}

/// Gets the editor window, building it after an idle destroy; on macOS makes sure it is a panel.
fn ensure_window(app: &AppHandle) -> Result<WebviewWindow> {
    if app.get_webview_window(TEXT_EDITOR_WINDOW_LABEL).is_none() {
        build_text_editor_window(app)?;
    }

    let window = get_window(app, TEXT_EDITOR_WINDOW_LABEL)?;

    #[cfg(target_os = "macos")]
    run_on_main_thread_blocking(app, {
        let handle = app.clone();
        let window = window.clone();
        move || setup_macos_panel(&handle, &window)
    })?;

    Ok(window)
}

/// Sizes and moves the window into the free space above the shelf.
fn place_window(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let shelf = get_window(app, CLIPBOARD_WINDOW_LABEL)?;
    let monitor = match shelf.current_monitor().map_err(|e| anyhow::anyhow!(e))? {
        Some(monitor) => monitor,
        None => shelf
            .primary_monitor()
            .map_err(|e| anyhow::anyhow!(e))?
            .ok_or_else(|| anyhow::anyhow!("primary monitor not found"))?,
    };

    let work = monitor.work_area();
    let work = Rect {
        x: work.position.x,
        y: work.position.y,
        width: work.size.width as i32,
        height: work.size.height as i32,
    };
    let shelf_rect = match (shelf.outer_position(), shelf.outer_size()) {
        (Ok(position), Ok(size)) if shelf.is_visible().unwrap_or(false) => Some(Rect {
            x: position.x,
            y: position.y,
            width: size.width as i32,
            height: size.height as i32,
        }),
        _ => None,
    };

    let rect = editor_rect(work, shelf_rect, monitor.scale_factor());

    window
        .set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| anyhow::anyhow!(e))?;
    window
        .set_size(PhysicalSize::new(rect.width as u32, rect.height as u32))
        .map_err(|e| anyhow::anyhow!(e))?;

    Ok(())
}

/// Editor rectangle: above a shelf that sits in the lower half of the work area, centered
/// otherwise (or when the room above the shelf is too small).
fn editor_rect(work: Rect, shelf: Option<Rect>, scale: f64) -> Rect {
    let px = |logical: f64| (logical * scale).round() as i32;
    let margin = px(EDITOR_MARGIN);
    let width = px(EDITOR_MAX_WIDTH).min(work.width - margin * 2).max(1);
    let x = work.x + (work.width - width) / 2;

    if let Some(shelf) = shelf {
        let shelf_in_lower_half = shelf.y > work.y + work.height / 2;
        let bottom = shelf.y - px(EDITOR_GAP);
        let room = bottom - (work.y + margin);

        if shelf_in_lower_half && room >= px(EDITOR_MIN_HEIGHT) {
            let height = room.min(px(EDITOR_MAX_HEIGHT));

            return Rect {
                x,
                y: bottom - height,
                width,
                height,
            };
        }
    }

    let height = px(EDITOR_CENTERED_HEIGHT)
        .min(work.height - margin * 2)
        .max(1);

    Rect {
        x,
        y: work.y + (work.height - height) / 2,
        width,
        height,
    }
}

#[cfg(target_os = "macos")]
fn setup_macos_panel(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let panel = match app.get_webview_panel(TEXT_EDITOR_WINDOW_LABEL) {
        Ok(panel) => panel,
        Err(_) => {
            let panel = window
                .to_panel::<TextEditorPanel>()
                .map_err(|e| anyhow::anyhow!("to_panel failed: {e:?}"))?;
            panel.set_style_mask(StyleMask::empty().nonactivating_panel().into());
            super::macos::prevent_activation(panel.as_panel());
            panel.set_corner_radius(EDITOR_CORNER_RADIUS);
            panel.set_has_shadow(true);
            // Like the shown shelf: on the user's current Space, also over a full-screen app.
            panel.set_collection_behavior(
                CollectionBehavior::new()
                    .stationary()
                    .can_join_all_spaces()
                    .full_screen_auxiliary()
                    .into(),
            );
            panel
        }
    };

    // Above the shelf (Dock level); the preview overlay is closed while the editor is open.
    panel.set_level(PanelLevel::Status.value());

    Ok(())
}

/// Shows the window with keyboard focus. macOS: key panel without activating the app (the paste
/// target stays frontmost). Windows: a foreground window, the target app is restored on close.
fn show_and_focus(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        let handle = app.clone();
        run_on_main_thread_blocking(app, move || {
            let panel = handle
                .get_webview_panel(TEXT_EDITOR_WINDOW_LABEL)
                .map_err(|e| anyhow::anyhow!("text editor panel not found: {e:?}"))?;
            panel.show_and_make_key();
            Ok(())
        })
    }

    #[cfg(target_os = "windows")]
    {
        let _ = app;
        super::windows::focus_text_editor(window)
    }
}

#[cfg(target_os = "macos")]
fn run_on_main_thread_blocking(
    app: &AppHandle,
    task: impl FnOnce() -> Result<()> + Send + 'static,
) -> Result<()> {
    let (tx, rx) = std::sync::mpsc::channel();

    app.run_on_main_thread(move || {
        let _ = tx.send(task());
    })
    .map_err(|e| anyhow::anyhow!(e))?;

    rx.recv()
        .map_err(|e| anyhow::anyhow!("text editor main-thread channel closed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        x: 0,
        y: 25,
        width: 1440,
        height: 875,
    };

    #[test]
    fn sits_above_a_bottom_shelf() {
        let shelf = Rect {
            x: 8,
            y: 552,
            width: 1424,
            height: 340,
        };

        let rect = editor_rect(WORK, Some(shelf), 1.0);

        assert_eq!(rect.width, 960);
        assert_eq!(rect.x, 240);
        assert_eq!(rect.y + rect.height, 552 - 12);
        assert_eq!(rect.y, 25 + 24);
    }

    #[test]
    fn caps_the_height_on_tall_screens() {
        let work = Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 3000,
        };
        let shelf = Rect {
            x: 16,
            y: 2600,
            width: 2528,
            height: 680,
        };

        let rect = editor_rect(work, Some(shelf), 2.0);

        assert_eq!(rect.height, 1800);
        assert_eq!(rect.y + rect.height, 2600 - 24);
    }

    #[test]
    fn centers_without_a_bottom_shelf() {
        let centered_shelf = Rect {
            x: 400,
            y: 300,
            width: 360,
            height: 600,
        };

        let rect = editor_rect(WORK, Some(centered_shelf), 1.0);

        assert_eq!(rect.height, 720);
        assert_eq!(rect.y, 25 + (875 - 720) / 2);
        assert_eq!(editor_rect(WORK, None, 1.0), rect);
    }

    #[test]
    fn fits_a_small_screen() {
        let work = Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 500,
        };

        let rect = editor_rect(work, None, 1.0);

        assert_eq!(rect.width, 800 - 48);
        assert_eq!(rect.height, 500 - 48);
    }
}
