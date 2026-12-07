//! Paste Stack panel: a small floating window at the right edge of the screen that lists the
//! stacked items while the user pastes them into another app.
//!
//! It must never take focus from that app, or the paste keys would land in Plico: on macOS it is
//! a non-activating NSPanel that cannot become key, on Windows a non-focusable topmost window
//! (`WS_EX_NOACTIVATE`). Clicks still reach its buttons (`accept_first_mouse`). Built on demand,
//! destroyed when idle; shown and hidden by `paste_stack` only.

#![allow(
    clippy::unused_unit,
    reason = "`tauri_panel!` expands to code that returns `()` explicitly"
)]

use std::sync::Mutex;

use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use super::position::{SHELF_HEIGHT_LOGICAL, SHELF_MARGIN_LOGICAL};
use super::{get_window, lifecycle};
use crate::core::Result;

#[cfg(target_os = "macos")]
use tauri_nspanel::{
    tauri_panel, CollectionBehavior, ManagerExt, PanelLevel, StyleMask, WebviewWindowExt,
};
#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
};

pub const PASTE_STACK_WINDOW_LABEL: &str = "paste-stack";

/// Panel size and distance from the work-area edge, logical px.
const PANEL_WIDTH: f64 = 300.0;
const PANEL_HEIGHT: f64 = 420.0;
const PANEL_MARGIN: f64 = 16.0;
/// Matches `rounded-3.5` on the page.
#[cfg(target_os = "macos")]
const PANEL_CORNER_RADIUS: f64 = 14.0;

/// Serializes window creation (a shortcut and a click at the same moment).
static BUILD_LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
tauri_panel! {
    panel!(PasteStackPanel {
        config: {
            is_floating_panel: true,
            can_become_key_window: false,
            can_become_main_window: false
        }
    })
}

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// Builds the panel window, hidden (not declared in `tauri.conf.json`).
pub fn build_paste_stack_window(app: &AppHandle) -> Result<()> {
    let _guard = BUILD_LOCK.lock().unwrap_or_else(|poisoned| {
        log::error!("paste stack build mutex poisoned, recovering");
        poisoned.into_inner()
    });

    if app.get_webview_window(PASTE_STACK_WINDOW_LABEL).is_some() {
        return Ok(());
    }

    let window = WebviewWindowBuilder::new(
        app,
        PASTE_STACK_WINDOW_LABEL,
        WebviewUrl::App("index.html/#/paste-stack".into()),
    )
    .title("Plico Paste Stack")
    .inner_size(PANEL_WIDTH, PANEL_HEIGHT)
    .resizable(false)
    .maximizable(false)
    .minimizable(false)
    .always_on_top(true)
    .decorations(false)
    .shadow(false)
    .transparent(true)
    .skip_taskbar(true)
    .focused(false)
    .focusable(false)
    .accept_first_mouse(true)
    .disable_drag_drop_handler()
    .visible(false)
    .build()
    .map_err(|err| anyhow::anyhow!("build paste stack window: {err}"))?;

    #[cfg(target_os = "macos")]
    apply_macos_material(&window);
    #[cfg(not(target_os = "macos"))]
    let _ = window;

    Ok(())
}

/// Shows the panel at the right edge of the monitor under the cursor, without taking focus.
pub fn show(app: &AppHandle) -> Result<()> {
    let window = ensure_window(app)?;

    if let Err(err) = place_window(app, &window) {
        log::warn!("place paste stack panel failed: {err}");
    }

    #[cfg(target_os = "macos")]
    run_on_main_thread_blocking(app, {
        let handle = app.clone();
        move || {
            let panel = handle
                .get_webview_panel(PASTE_STACK_WINDOW_LABEL)
                .map_err(|e| anyhow::anyhow!("paste stack panel not found: {e:?}"))?;
            panel.show();
            Ok(())
        }
    })?;

    #[cfg(target_os = "windows")]
    {
        window.show().map_err(|e| anyhow::anyhow!(e))?;
        raise_windows_panel(&window)?;
    }

    lifecycle::on_shown(app, PASTE_STACK_WINDOW_LABEL);

    Ok(())
}

/// Hides the panel; the lifecycle starts its idle timer.
pub fn hide(app: &AppHandle) -> Result<()> {
    let Some(window) = app.get_webview_window(PASTE_STACK_WINDOW_LABEL) else {
        return Ok(());
    };

    #[cfg(target_os = "macos")]
    {
        let _ = window;
        let handle = app.clone();
        app.run_on_main_thread(move || {
            if let Ok(panel) = handle.get_webview_panel(PASTE_STACK_WINDOW_LABEL) {
                panel.hide();
            }
        })
        .map_err(|e| anyhow::anyhow!(e))?;
    }

    #[cfg(target_os = "windows")]
    window.hide().map_err(|e| anyhow::anyhow!(e))?;

    lifecycle::on_hidden(app, PASTE_STACK_WINDOW_LABEL, "paste-stack-close");

    Ok(())
}

/// The panel window while it is on screen, for drops onto it.
pub fn visible_window(app: &AppHandle) -> Option<WebviewWindow> {
    let window = app.get_webview_window(PASTE_STACK_WINDOW_LABEL)?;

    window.is_visible().unwrap_or(false).then_some(window)
}

/// Gets the panel window, building it after an idle destroy; on macOS makes sure it is a panel.
fn ensure_window(app: &AppHandle) -> Result<WebviewWindow> {
    if app.get_webview_window(PASTE_STACK_WINDOW_LABEL).is_none() {
        build_paste_stack_window(app)?;
    }

    let window = get_window(app, PASTE_STACK_WINDOW_LABEL)?;

    #[cfg(target_os = "macos")]
    run_on_main_thread_blocking(app, {
        let handle = app.clone();
        let window = window.clone();
        move || setup_macos_panel(&handle, &window)
    })?;

    Ok(window)
}

/// Moves and sizes the window onto the monitor under the cursor.
fn place_window(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let cursor = app.cursor_position().map_err(|e| anyhow::anyhow!(e))?;
    let monitor = match app
        .monitor_from_point(cursor.x, cursor.y)
        .map_err(|e| anyhow::anyhow!(e))?
    {
        Some(monitor) => monitor,
        None => app
            .primary_monitor()
            .map_err(|e| anyhow::anyhow!(e))?
            .ok_or_else(|| anyhow::anyhow!("primary monitor not found"))?,
    };

    let work = monitor.work_area();
    let rect = panel_rect(
        Rect {
            x: work.position.x,
            y: work.position.y,
            width: work.size.width as i32,
            height: work.size.height as i32,
        },
        monitor.scale_factor(),
    );

    window
        .set_position(PhysicalPosition::new(rect.x, rect.y))
        .map_err(|e| anyhow::anyhow!(e))?;
    window
        .set_size(PhysicalSize::new(rect.width as u32, rect.height as u32))
        .map_err(|e| anyhow::anyhow!(e))?;

    Ok(())
}

/// Panel rectangle: right edge of the work area, its bottom just above where the bottom shelf
/// opens (so the shelf never covers it and a card can be dragged onto it), shrunk to fit small
/// screens.
fn panel_rect(work: Rect, scale: f64) -> Rect {
    let px = |logical: f64| (logical * scale).round() as i32;
    let margin = px(PANEL_MARGIN);
    let shelf_room = px(SHELF_HEIGHT_LOGICAL + SHELF_MARGIN_LOGICAL * 2.0);
    let bottom = work.y + work.height - shelf_room - margin;
    let width = px(PANEL_WIDTH).min(work.width - margin * 2).max(1);
    let height = px(PANEL_HEIGHT)
        .min(bottom - work.y - margin)
        .max(px(160.0));

    Rect {
        x: work.x + work.width - margin - width,
        y: (bottom - height).max(work.y),
        width,
        height,
    }
}

/// Native glass behind the page, like the shelf's (see `apply_clipboard_panel_material`).
#[cfg(target_os = "macos")]
fn apply_macos_material(window: &WebviewWindow) {
    use tauri::window::{Effect, EffectState, EffectsBuilder};

    let effects = EffectsBuilder::new()
        .effect(Effect::HudWindow)
        .state(EffectState::Active)
        .radius(PANEL_CORNER_RADIUS)
        .build();

    if let Err(err) = window.set_effects(effects) {
        log::warn!("apply paste stack material failed: {err}");
    }
}

#[cfg(target_os = "macos")]
fn setup_macos_panel(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let panel = match app.get_webview_panel(PASTE_STACK_WINDOW_LABEL) {
        Ok(panel) => panel,
        Err(_) => {
            let panel = window
                .to_panel::<PasteStackPanel>()
                .map_err(|e| anyhow::anyhow!("to_panel failed: {e:?}"))?;
            panel.set_style_mask(StyleMask::empty().nonactivating_panel().into());
            super::macos::prevent_activation(panel.as_panel());
            panel.set_corner_radius(PANEL_CORNER_RADIUS);
            panel.set_has_shadow(true);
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

    // Above normal windows, below the shelf (Dock level) and the preview / editor (Status); it is
    // placed above the shelf's area, so the shelf never covers it.
    panel.set_level(PanelLevel::Floating.value());

    Ok(())
}

/// Puts the panel on top of the topmost windows without activating it.
#[cfg(target_os = "windows")]
fn raise_windows_panel(window: &WebviewWindow) -> Result<()> {
    let raw_hwnd = window.hwnd().map_err(|e| anyhow::anyhow!(e))?;
    let hwnd = HWND(raw_hwnd.0 as isize);

    // SAFETY: `hwnd` is the live window of this webview; the flags keep size, position and
    // activation unchanged.
    unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        )
        .map_err(|e| anyhow::anyhow!(e))?;
    }

    Ok(())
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
        .map_err(|e| anyhow::anyhow!("paste stack main-thread channel closed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_sits_at_the_right_edge_above_the_shelf() {
        let work = Rect {
            x: 0,
            y: 25,
            width: 2880,
            height: 1800,
        };

        let rect = panel_rect(work, 2.0);
        let shelf_top = 25 + 1800 - ((340.0 + 16.0) * 2.0) as i32;

        assert_eq!(rect.width, 600);
        assert_eq!(rect.x, 2880 - 32 - 600);
        assert_eq!(rect.height, 840);
        assert_eq!(rect.y + rect.height, shelf_top - 32);
        assert!(rect.y >= 25 + 32);
    }

    #[test]
    fn panel_shrinks_on_a_small_work_area() {
        let work = Rect {
            x: 100,
            y: 0,
            width: 280,
            height: 700,
        };

        let rect = panel_rect(work, 1.0);

        assert_eq!(rect.width, 248);
        assert_eq!(rect.x, 100 + 280 - 16 - 248);
        assert_eq!(rect.y, 16);
        assert_eq!(rect.y + rect.height, 700 - 356 - 16);
    }
}
