//! Tray panel: the small window under the tray icon with a timed pause, quick switches
//! and the update card.
//!
//! macOS: a non-activating NSPanel that can become key, so Esc and Tab work while the app in use
//! stays active; it hides when it stops being key. Windows: an ordinary topmost window that takes
//! focus, like the system's own flyouts, and hides on blur (`lib.rs`); the window itself draws the
//! acrylic, the rounded corners and the shadow.
//!
//! The page measures itself: a window just built stays hidden until its first
//! [`set_content_height`], then every change of height places it again next to the icon.

#![allow(
    clippy::unused_unit,
    reason = "`tauri_panel!` expands to code that returns `()` explicitly"
)]

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
#[cfg(target_os = "macos")]
use tauri::{LogicalPosition, LogicalSize};
#[cfg(target_os = "windows")]
use tauri::{PhysicalPosition, PhysicalSize};

use super::{emit_visibility, get_window, lifecycle};
use crate::core::sync::LockExt;
use crate::core::Result;

#[cfg(target_os = "macos")]
use tauri_nspanel::{
    tauri_panel, CollectionBehavior, ManagerExt, PanelLevel, StyleMask, WebviewWindowExt,
};

pub const TRAY_PANEL_WINDOW_LABEL: &str = "tray-panel";

/// Logical px. The width matches nothing on the page, which fills the window.
const PANEL_WIDTH: f64 = 340.0;
/// Before the page has measured itself.
const INITIAL_HEIGHT: f64 = 480.0;
const MIN_HEIGHT: f64 = 120.0;
/// Distance from the icon and from the edges of the work area.
const PANEL_GAP: f64 = 6.0;
/// Matches `rounded-3.5` on the page.
#[cfg(target_os = "macos")]
const PANEL_CORNER_RADIUS: f64 = 14.0;
/// Pressing the icon takes focus from the panel, which hides before the click is reported: a
/// panel hidden this recently counts as open, so the click closes it instead of reopening it.
const JUST_HIDDEN: Duration = Duration::from_millis(300);

static BUILD_LOCK: Mutex<()> = Mutex::new(());
static STATE: Mutex<PanelState> = Mutex::new(PanelState {
    icon: None,
    height: None,
    open: false,
    hidden_at: None,
    open_at_press: false,
});

struct PanelState {
    /// The tray icon at the last click, physical px.
    icon: Option<Rect>,
    /// Content height reported by the page of the current window, logical px.
    height: Option<f64>,
    /// Asked to be on screen; it may still wait for its first height.
    open: bool,
    hidden_at: Option<Instant>,
    open_at_press: bool,
}

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[cfg(target_os = "macos")]
tauri_panel! {
    panel!(TrayPanel {
        config: {
            is_floating_panel: true,
            can_become_key_window: true,
            can_become_main_window: false
        }
    })

    panel_event!(TrayPanelEventHandler {
        window_did_resign_key(notification: &NSNotification) -> (),
    })
}

/// Builds the panel window, hidden (not declared in `tauri.conf.json`).
pub fn build_tray_panel_window(app: &AppHandle) -> Result<()> {
    let _guard = BUILD_LOCK.lock_or_recover();

    if app.get_webview_window(TRAY_PANEL_WINDOW_LABEL).is_some() {
        return Ok(());
    }
    // A new page has measured nothing yet.
    STATE.lock_or_recover().height = None;

    let window = WebviewWindowBuilder::new(
        app,
        TRAY_PANEL_WINDOW_LABEL,
        WebviewUrl::App("index.html/#/tray-panel".into()),
    )
    .title("Plico")
    .inner_size(PANEL_WIDTH, INITIAL_HEIGHT)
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
    .visible(false)
    .build()
    .map_err(|err| anyhow::anyhow!("build tray panel window: {err}"))?;

    #[cfg(target_os = "macos")]
    super::macos::apply_hud_material(&window, PANEL_CORNER_RADIUS);
    #[cfg(target_os = "windows")]
    if let Err(err) = super::windows::apply_rounded_acrylic(&window) {
        log::warn!("tray panel backdrop failed: {err}");
    }

    Ok(())
}

/// The mouse went down on the tray icon: remembers whether that press closes the panel.
pub fn note_icon_press() {
    let mut state = STATE.lock_or_recover();
    state.open_at_press = state.open
        || state
            .hidden_at
            .is_some_and(|hidden_at| hidden_at.elapsed() < JUST_HIDDEN);
}

/// The click on the tray icon is complete: opens the panel next to it, or closes the open one.
/// Not on the main thread: building a window there can deadlock on Windows.
pub fn toggle(app: &AppHandle, icon: Rect) -> Result<()> {
    let close = {
        let mut state = STATE.lock_or_recover();
        state.icon = Some(icon);
        std::mem::take(&mut state.open_at_press)
    };
    if close {
        return hide(app);
    }

    build_tray_panel_window(app)?;
    let measured = {
        let mut state = STATE.lock_or_recover();
        state.open = true;
        state.height.is_some()
    };
    if measured {
        present(app)?;
    }
    Ok(())
}

/// The page's content is `height` logical px tall: places the panel again, and shows it when it
/// was waiting for this.
pub fn set_content_height(app: &AppHandle, height: f64) -> Result<()> {
    if !height.is_finite() {
        return Ok(());
    }

    let (open, first) = {
        let mut state = STATE.lock_or_recover();
        let first = state.height.replace(height).is_none();
        (state.open, first)
    };
    match (open, first) {
        (true, true) => present(app),
        (true, false) => place(app, &get_window(app, TRAY_PANEL_WINDOW_LABEL)?),
        (false, _) => Ok(()),
    }
}

pub fn hide(app: &AppHandle) -> Result<()> {
    {
        let mut state = STATE.lock_or_recover();
        if !std::mem::replace(&mut state.open, false) {
            return Ok(());
        }
        state.hidden_at = Some(Instant::now());
    }
    let Some(window) = app.get_webview_window(TRAY_PANEL_WINDOW_LABEL) else {
        return Ok(());
    };

    #[cfg(target_os = "macos")]
    {
        let _ = window;
        let handle = app.clone();
        app.run_on_main_thread(move || {
            if let Ok(panel) = handle.get_webview_panel(TRAY_PANEL_WINDOW_LABEL) {
                panel.hide();
            }
        })
        .map_err(|e| anyhow::anyhow!(e))?;
    }
    #[cfg(target_os = "windows")]
    window.hide().map_err(|e| anyhow::anyhow!(e))?;

    emit_visibility(app, TRAY_PANEL_WINDOW_LABEL, false);
    lifecycle::on_hidden(app, TRAY_PANEL_WINDOW_LABEL, "tray-panel-close");
    Ok(())
}

/// Places the panel and brings it on screen with the keyboard focus.
fn present(app: &AppHandle) -> Result<()> {
    let window = get_window(app, TRAY_PANEL_WINDOW_LABEL)?;
    emit_visibility(app, TRAY_PANEL_WINDOW_LABEL, true);

    #[cfg(target_os = "macos")]
    {
        let handle = app.clone();
        app.run_on_main_thread(move || {
            // Closed again meanwhile.
            if !STATE.lock_or_recover().open {
                return;
            }
            if let Err(err) = show_macos_panel(&handle, &window) {
                log::error!("show tray panel failed: {err:?}");
            }
        })
        .map_err(|e| anyhow::anyhow!(e))?;
    }
    #[cfg(target_os = "windows")]
    {
        place(app, &window)?;
        window.show().map_err(|e| anyhow::anyhow!(e))?;
        window.set_focus().map_err(|e| anyhow::anyhow!(e))?;
    }

    lifecycle::on_shown(app, TRAY_PANEL_WINDOW_LABEL);
    Ok(())
}

#[cfg(target_os = "macos")]
fn show_macos_panel(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let panel = match app.get_webview_panel(TRAY_PANEL_WINDOW_LABEL) {
        Ok(panel) => panel,
        Err(_) => {
            let panel = window
                .to_panel::<TrayPanel>()
                .map_err(|e| anyhow::anyhow!("to_panel failed: {e:?}"))?;
            panel.set_style_mask(StyleMask::empty().nonactivating_panel().into());
            super::macos::prevent_activation(panel.as_panel());
            panel.set_corner_radius(PANEL_CORNER_RADIUS);
            panel.set_has_shadow(true);
            panel.set_level(PanelLevel::PopUpMenu.value());
            panel.set_collection_behavior(
                CollectionBehavior::new()
                    .stationary()
                    .can_join_all_spaces()
                    .full_screen_auxiliary()
                    .into(),
            );

            let handler = TrayPanelEventHandler::new();
            let handle = app.clone();
            handler.window_did_resign_key(move |_| {
                if let Err(err) = hide(&handle) {
                    log::warn!("hide tray panel on resign-key failed: {err}");
                }
            });
            panel.set_event_handler(Some(handler.as_ref()));
            panel
        }
    };

    place(app, window)?;
    panel.show_and_make_key();
    Ok(())
}

/// Moves and sizes the window next to the icon, on the icon's monitor.
fn place(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    let (icon, height) = {
        let state = STATE.lock_or_recover();
        (state.icon, state.height.unwrap_or(INITIAL_HEIGHT))
    };
    let Some(icon) = icon else {
        return Ok(());
    };

    let center = (icon.x + icon.width / 2.0, icon.y + icon.height / 2.0);
    let monitors = app.available_monitors().map_err(|e| anyhow::anyhow!(e))?;
    let monitor = match monitors.into_iter().find(|monitor| {
        let (position, size) = (monitor.position(), monitor.size());
        let x = f64::from(position.x)..f64::from(position.x) + f64::from(size.width);
        let y = f64::from(position.y)..f64::from(position.y) + f64::from(size.height);
        x.contains(&center.0) && y.contains(&center.1)
    }) {
        Some(monitor) => monitor,
        None => app
            .primary_monitor()
            .map_err(|e| anyhow::anyhow!(e))?
            .ok_or_else(|| anyhow::anyhow!("primary monitor not found"))?,
    };

    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let rect = panel_rect(
        icon,
        Rect {
            x: f64::from(area.position.x),
            y: f64::from(area.position.y),
            width: f64::from(area.size.width),
            height: f64::from(area.size.height),
        },
        scale,
        height,
    );

    // macOS places windows in logical px; a physical position would be converted with the scale
    // of the monitor the window is still on.
    #[cfg(target_os = "macos")]
    let (position, size) = (
        LogicalPosition::new(rect.x / scale, rect.y / scale),
        LogicalSize::new(rect.width / scale, rect.height / scale),
    );
    #[cfg(target_os = "windows")]
    let (position, size) = (
        PhysicalPosition::new(rect.x as i32, rect.y as i32),
        PhysicalSize::new(rect.width as u32, rect.height as u32),
    );
    // Position first: on Windows entering a monitor with another scale resizes the window.
    window
        .set_position(position)
        .map_err(|e| anyhow::anyhow!(e))?;
    window.set_size(size).map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// Centered on the icon and kept inside the work area: below an icon in the upper half (the
/// macOS menu bar, a taskbar at the top), above one in the lower half.
fn panel_rect(icon: Rect, work: Rect, scale: f64, height: f64) -> Rect {
    let gap = PANEL_GAP * scale;
    let width = (PANEL_WIDTH * scale).min(work.width - gap * 2.0).round();
    // Rounded up: a fraction of a pixel less than the content would make the page scroll.
    let height = (height.max(MIN_HEIGHT) * scale)
        .ceil()
        .min((work.height - gap * 2.0).floor());

    let below = icon.y + icon.height / 2.0 < work.y + work.height / 2.0;
    let y = if below {
        icon.y + icon.height + gap
    } else {
        icon.y - gap - height
    };
    // `min` before `max`: on a work area too small for the panel its top left stays reachable.
    let inside = |value: f64, start: f64, room: f64, length: f64| {
        value
            .min(start + room - gap - length)
            .max(start + gap)
            .round()
    };

    Rect {
        x: inside(
            icon.x + (icon.width - width) / 2.0,
            work.x,
            work.width,
            width,
        ),
        y: inside(y, work.y, work.height, height),
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn opens_below_a_menu_bar_icon() {
        let panel = panel_rect(
            rect(2000.0, 0.0, 60.0, 74.0),
            rect(0.0, 74.0, 3024.0, 1890.0),
            2.0,
            500.0,
        );

        assert_eq!(panel, rect(1690.0, 86.0, 680.0, 1000.0));
    }

    #[test]
    fn opens_above_a_taskbar_icon_and_stays_on_screen() {
        let panel = panel_rect(
            rect(1880.0, 1045.0, 24.0, 24.0),
            rect(0.0, 0.0, 1920.0, 1032.0),
            1.0,
            500.0,
        );

        assert_eq!(panel, rect(1574.0, 526.0, 340.0, 500.0));
    }

    #[test]
    fn never_shorter_than_the_content() {
        let panel = panel_rect(
            rect(1880.0, 1045.0, 24.0, 24.0),
            rect(0.0, 0.0, 1920.0, 1032.0),
            1.25,
            473.0,
        );

        assert_eq!(panel.height, 592.0);
    }

    #[test]
    fn shrinks_on_a_short_work_area() {
        let panel = panel_rect(
            rect(-1000.0, 0.0, 24.0, 24.0),
            rect(-1920.0, 24.0, 1920.0, 300.0),
            1.0,
            500.0,
        );

        assert_eq!(panel.height, 288.0);
        assert_eq!(panel.y, 30.0);
    }
}
