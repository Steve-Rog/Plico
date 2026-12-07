//! macOS windows: the shelf becomes an NSPanel (show_and_make_key takes keyboard focus without
//! activating the app),
//! other windows use the usual show/hide.

#![allow(
    clippy::unused_unit,
    reason = "`tauri_panel!` expands to code that returns `()` explicitly"
)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use objc2::sel;
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{AppHandle, Manager};
use tauri_nspanel::{
    tauri_panel, CollectionBehavior, ManagerExt, PanelLevel, StyleMask, WebviewWindowExt,
};

use super::macos_slide;
use super::slide::SlideState;
use super::{get_window, CLIPBOARD_WINDOW_LABEL, ONBOARDING_WINDOW_LABEL, PREFERENCE_WINDOW_LABEL};
use crate::core::Result;
use crate::settings::{SettingsStore, WindowPosition};

const CLIPBOARD_PANEL_SHOW_DELAY: Duration = Duration::from_millis(16);

/// Corner radius of the shelf window and of its native material; matches `rounded-4` on
/// `.shelf-panel`.
const CLIPBOARD_PANEL_CORNER_RADIUS: f64 = 16.0;

/// How long the bottom shelf stays on screen after a hide request while it slides down
/// ([`macos_slide::CLOSE_DURATION`] plus a frame).
const CLIPBOARD_PANEL_HIDE_DELAY: Duration =
    Duration::from_millis(macos_slide::CLOSE_DURATION.as_millis() as u64 + 20);

/// Show / hide generations of the shelf: a delayed show or order-out only runs if nothing came
/// after the call that scheduled it.
static CLIPBOARD_PANEL_SLIDE: SlideState = SlideState::new();

/// Whether the shelf is sliding away: still on screen, but already hidden for everything else
/// (a toggle reopens it, a second hide is ignored).
pub fn is_clipboard_panel_hiding() -> bool {
    CLIPBOARD_PANEL_SLIDE.is_hiding()
}

tauri_panel! {
    panel!(MainPanel {
        config: {
            is_floating_panel: true,
            can_become_key_window: true,
            can_become_main_window: false
        }
    })

    panel_event!(MainPanelEventHandler {
        window_did_resign_key(notification: &NSNotification) -> (),
    })
}

/// Called first in setup: the plugin must be registered before to_panel.
pub fn register_plugin(app_handle: &AppHandle) {
    let _ = app_handle.plugin(tauri_nspanel::init());
}

/// Called at the end of setup: turn into an NSPanel + wire the event emits.
pub fn setup_clipboard_panel(app_handle: &AppHandle) -> Result<()> {
    show_taskbar_icon(app_handle, false)?;

    let clipboard_window = get_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;

    let panel = clipboard_window
        .to_panel::<MainPanel>()
        .map_err(|e| anyhow::anyhow!("to_panel failed: {e:?}"))?;

    panel.set_corner_radius(CLIPBOARD_PANEL_CORNER_RADIUS);
    panel.set_level(PanelLevel::Dock.value());
    panel.set_style_mask(StyleMask::empty().resizable().nonactivating_panel().into());
    prevent_activation(panel.as_panel());
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .stationary()
            .move_to_active_space()
            .full_screen_auxiliary()
            .into(),
    );

    let handler = MainPanelEventHandler::new();

    let resign_handle = app_handle.clone();
    handler.window_did_resign_key(move |_| {
        if !super::should_auto_hide_clipboard_window() {
            return;
        }

        // Hide on blur: Tauri never hides the NSPanel itself, so always go through
        // window::hide_window
        // to trigger `window://visibility` and the other side effects.
        if let Err(err) = super::hide_window(&resign_handle, CLIPBOARD_WINDOW_LABEL) {
            log::warn!("auto-hide clipboard window on resign-key failed: {err}");
        }
    });

    panel.set_event_handler(Some(handler.as_ref()));

    apply_clipboard_panel_material(&clipboard_window);

    Ok(())
}

/// Native glass behind the shelf (docs/SHELF-GLASS.md): an `NSVisualEffectView` that blurs what
/// lies behind the window, below the transparent WebView. CSS `backdrop-filter` only blurs the
/// page itself, never the desktop behind the window.
///
/// The state is forced to active: the shelf belongs to an app that is never active and gives up
/// key status around pastes, and the default (follow the window's active state) would turn the
/// material flat and grey then. The material follows the window's light / dark appearance, which
/// the frontend sets with `setTheme`. Applied once: Tauri cannot remove it on macOS
/// (`set_effects(None)` is a no-op there) and a second call would stack another view; the other
/// positions draw an opaque page over it.
fn apply_clipboard_panel_material(window: &tauri::WebviewWindow) {
    let effects = EffectsBuilder::new()
        .effect(Effect::HudWindow)
        .state(EffectState::Active)
        .radius(CLIPBOARD_PANEL_CORNER_RADIUS)
        .build();

    if let Err(err) = window.set_effects(effects) {
        log::warn!("apply shelf material failed: {err}");
    }
}

/// Stops a click on the shelf from activating the app.
///
/// AppKit tells the window server that a panel must not activate its app only when the panel is
/// created with `NonactivatingPanel`. `to_panel` turns an existing window into a panel and sets the
/// mask afterwards, so that flag is never set: a click made the app active and the paste keystroke
/// then went to the app instead of the one the user was typing in. `_setPreventsActivation:` sets
/// the flag directly.
pub(super) fn prevent_activation(panel: &NSPanel) {
    let selector = sel!(_setPreventsActivation:);
    if !panel.respondsToSelector(selector) {
        log::warn!(
            "NSPanel does not respond to _setPreventsActivation:, clicks will activate the app"
        );
        return;
    }

    // SAFETY: the selector exists (checked above), takes one BOOL and returns void; called on
    // the main thread during setup.
    unsafe {
        let _: () = msg_send![panel, _setPreventsActivation: Bool::YES];
    }
}

pub fn show_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    if label == CLIPBOARD_WINDOW_LABEL {
        show_clipboard_panel(app_handle)
    } else {
        let window = get_window(app_handle, label)?;
        window.show().map_err(|e| anyhow::anyhow!(e))?;
        window.unminimize().map_err(|e| anyhow::anyhow!(e))?;
        window.set_focus().map_err(|e| anyhow::anyhow!(e))?;
        Ok(())
    }
}

pub fn hide_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    if label == CLIPBOARD_WINDOW_LABEL {
        hide_clipboard_panel(app_handle)
    } else {
        get_window(app_handle, label)?
            .hide()
            .map_err(|e| anyhow::anyhow!(e))?;
        Ok(())
    }
}

pub fn show_taskbar_icon(app_handle: &AppHandle, visible: bool) -> Result<()> {
    app_handle
        .set_dock_visibility(visible)
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// On a Dock icon reopen with no visible window, open Preferences.
pub fn handle_reopen(app_handle: &AppHandle, has_visible_windows: bool) {
    if has_visible_windows {
        return;
    }

    if let Some(settings_store) = app_handle.try_state::<SettingsStore>() {
        if !settings_store.snapshot().onboarding.completed {
            if let Err(err) = super::show_window(app_handle, ONBOARDING_WINDOW_LABEL) {
                log::error!("show onboarding window on reopen failed: {err:?}");
            }
            return;
        }
    }

    // The shared `show_window` rebuilds the preference window when it was destroyed while idle.
    if let Err(err) = super::show_window(app_handle, PREFERENCE_WINDOW_LABEL) {
        log::error!("show preference window on reopen failed: {err:?}");
    }
}

/// Whether the shelf slides in and out: only the bottom shelf does, the other positions just
/// show and hide.
fn clipboard_panel_slides(app_handle: &AppHandle) -> bool {
    app_handle
        .try_state::<SettingsStore>()
        .is_some_and(|store| {
            matches!(
                store.snapshot().clipboard.window.position,
                WindowPosition::Bottom
            )
        })
}

/// The page of the shelf has never been drawn before its first show: WebKit fills it in over the
/// first frames. That first time the panel waits below the screen until it is drawn.
static CLIPBOARD_PANEL_FIRST_OPEN: AtomicBool = AtomicBool::new(true);
const CLIPBOARD_PANEL_FIRST_DRAW_WAIT: Duration = Duration::from_millis(150);

/// Starts the open slide of the just ordered-in panel (main thread).
fn play_clipboard_panel_open(app_handle: &AppHandle, window: &NSWindow, generation: u64) {
    if !CLIPBOARD_PANEL_FIRST_OPEN.swap(false, Ordering::SeqCst) {
        macos_slide::play_open(window);
        return;
    }

    let handle = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(CLIPBOARD_PANEL_FIRST_DRAW_WAIT).await;

        let panel_handle = handle.clone();
        let played = handle.run_on_main_thread(move || {
            if !CLIPBOARD_PANEL_SLIDE.is_current(generation) {
                return;
            }

            if let Ok(panel) = panel_handle.get_webview_panel(CLIPBOARD_WINDOW_LABEL) {
                macos_slide::play_open(panel.as_panel());
            }
        });
        if let Err(err) = played {
            log::warn!("start the first clipboard panel slide failed: {err}");
        }
    });
}

/// Every panel method must run on the main thread.
fn show_clipboard_panel(app_handle: &AppHandle) -> Result<()> {
    // A reopen while the shelf slides away turns it around from where it is.
    let turning_back = CLIPBOARD_PANEL_SLIDE.is_hiding();
    // Cancels an order-out still pending from a hide.
    let generation = CLIPBOARD_PANEL_SLIDE.begin_show();
    let slides = clipboard_panel_slides(app_handle);

    let handle = app_handle.clone();

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(CLIPBOARD_PANEL_SHOW_DELAY).await;

        let panel_handle = handle.clone();
        if let Err(err) = handle.run_on_main_thread(move || {
            // A hide within the show delay wins: showing now would leave the panel on screen
            // after `window://visibility` said it was hidden.
            if !CLIPBOARD_PANEL_SLIDE.is_current(generation) {
                return;
            }

            if let Ok(panel) = panel_handle.get_webview_panel(CLIPBOARD_WINDOW_LABEL) {
                let window: &NSWindow = panel.as_panel();
                if slides {
                    macos_slide::prepare_open(window, turning_back);
                }

                panel.show_and_make_key();
                // On show switch to can_join_all_spaces: appear on the user's current space.
                panel.set_collection_behavior(
                    CollectionBehavior::new()
                        .stationary()
                        .can_join_all_spaces()
                        .full_screen_auxiliary()
                        .into(),
                );
                if slides {
                    play_clipboard_panel_open(&panel_handle, window, generation);
                }

                super::preview::resume_after_clipboard_show();
                super::emit_visibility(&panel_handle, CLIPBOARD_WINDOW_LABEL, true);
                super::lifecycle::on_shown(&panel_handle, CLIPBOARD_WINDOW_LABEL);
            }
        }) {
            log::warn!("show clipboard panel on main thread failed: {err}");
        }
    });

    Ok(())
}

/// Hides the shelf. The bottom shelf first slides below the screen, so the order-out waits
/// [`CLIPBOARD_PANEL_HIDE_DELAY`]; a show in the meantime cancels it.
///
/// Key status is given up at once, not after the slide: a paste sends ⌘V about 50 ms after this
/// call, and it must reach the frontmost app instead of the panel still on screen.
fn hide_clipboard_panel(app_handle: &AppHandle) -> Result<()> {
    if !clipboard_panel_slides(app_handle) {
        return order_out_clipboard_panel(app_handle, CLIPBOARD_PANEL_SLIDE.hide_now(), false);
    }

    let generation = CLIPBOARD_PANEL_SLIDE.begin_hide();
    let handle = app_handle.clone();
    let started = app_handle.run_on_main_thread(move || {
        if let Ok(panel) = handle.get_webview_panel(CLIPBOARD_WINDOW_LABEL) {
            panel.resign_key_window();
            macos_slide::play_close(panel.as_panel());
        }
    });
    if let Err(err) = started {
        CLIPBOARD_PANEL_SLIDE.finish_hide(generation);
        return Err(anyhow::anyhow!(err).into());
    }

    let handle = app_handle.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(CLIPBOARD_PANEL_HIDE_DELAY).await;

        if let Err(err) = order_out_clipboard_panel(&handle, generation, true) {
            log::warn!("order out clipboard panel after the slide failed: {err}");
            CLIPBOARD_PANEL_SLIDE.finish_hide(generation);
        }
    });

    Ok(())
}

/// Orders the panel out, unless a show or another hide came after the hide `generation`.
/// `slid` puts a panel that slid away back in its resting place, hidden.
fn order_out_clipboard_panel(app_handle: &AppHandle, generation: u64, slid: bool) -> Result<()> {
    let handle = app_handle.clone();
    app_handle
        .run_on_main_thread(move || {
            if !CLIPBOARD_PANEL_SLIDE.is_current(generation) {
                return;
            }

            if let Ok(panel) = handle.get_webview_panel(CLIPBOARD_WINDOW_LABEL) {
                panel.hide();
                if slid {
                    macos_slide::reset_after_close(panel.as_panel());
                }
                // After hide switch back to move_to_active_space: the next show lands on the
                // current space.
                panel.set_collection_behavior(
                    CollectionBehavior::new()
                        .stationary()
                        .move_to_active_space()
                        .full_screen_auxiliary()
                        .into(),
                );
            }
            // Only now: `orderOut` can post resign-key, whose handler must still see the hide
            // pending and leave it alone.
            CLIPBOARD_PANEL_SLIDE.finish_hide(generation);
        })
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// Makes the main panel give up key status while staying visible, for pasting with a pinned
/// window:
/// as long as the panel is key window a CGEvent ⌘V is swallowed by the panel; after resigning,
/// key focus goes back to the frontmost app's window.
pub fn resign_clipboard_panel_key(app_handle: &AppHandle) -> Result<()> {
    let handle = app_handle.clone();
    app_handle
        .run_on_main_thread(move || {
            if let Ok(panel) = handle.get_webview_panel(CLIPBOARD_WINDOW_LABEL) {
                panel.resign_key_window();
            }
        })
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// Takes key status back after the paste: with a pinned window the user keeps using the keyboard
/// / list.
pub fn make_clipboard_panel_key(app_handle: &AppHandle) -> Result<()> {
    let handle = app_handle.clone();
    app_handle
        .run_on_main_thread(move || {
            // The user hid the shelf during the paste: it is sliding away, keep it out of focus.
            if CLIPBOARD_PANEL_SLIDE.is_hiding() {
                return;
            }

            if let Ok(panel) = handle.get_webview_panel(CLIPBOARD_WINDOW_LABEL) {
                panel.make_key_window();
            }
        })
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}
