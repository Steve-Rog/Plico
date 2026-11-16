pub mod lifecycle;
pub mod paste_stack;
pub(super) mod position;
pub mod preview;
mod slide;
mod state;
pub mod text_editor;

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
mod macos_slide;
#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
mod windows_slide;

#[cfg(target_os = "macos")]
pub use macos::handle_reopen;
pub use state::WindowStateStore;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window};

use crate::core::Result;
use crate::settings::{SettingsStore, WindowPosition};

pub const CLIPBOARD_WINDOW_LABEL: &str = "clipboard";
pub const PREFERENCE_WINDOW_LABEL: &str = "preference";
pub const CLIPBOARD_PREVIEW_WINDOW_LABEL: &str = "clipboard-preview";
pub const ONBOARDING_WINDOW_LABEL: &str = "onboarding";
pub const UPDATE_WINDOW_LABEL: &str = "update";

/// Preferences highlight event. The frontend switches to the setting's section and scrolls to it.
const PREFERENCE_HIGHLIGHT_EVENT: &str = "preference://highlight-setting";

/// Highlight target kept while Preferences is being rebuilt.
///
/// Since Preferences can be released when idle, one-shot deliveries like "open Preferences on a
/// setting" race:
/// rebuilding a destroyed window is async, and a direct `emit` goes to a frontend not mounted yet
/// (same as the backup case).
/// So when the window does not exist the target goes into this slot and the rebuilt frontend
/// pulls it with `take_pending_preference_highlight`.
static PENDING_PREFERENCE_HIGHLIGHT: LazyLock<Mutex<Option<String>>> =
    LazyLock::new(|| Mutex::new(None));

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PreferenceHighlightPayload {
    setting_id: String,
}

/// The shelf's "pinned" state: when true it does not hide on blur (clicking outside or switching
/// apps does not hide it),
/// toggled by the frontend's pin button / shortcut; macOS resign_key and the Windows
/// outside-click hook both respect it.
static CLIPBOARD_WINDOW_PINNED: AtomicBool = AtomicBool::new(false);
/// Temporary pause of the shelf's auto-hide, for native dialogs (file pickers) that take focus
/// for a moment.
static CLIPBOARD_WINDOW_AUTO_HIDE_SUSPENDED: AtomicBool = AtomicBool::new(false);

/// Whether the user pinned the shelf; paths such as hide-after-copy still read this user switch.
pub fn is_clipboard_window_pinned() -> bool {
    CLIPBOARD_WINDOW_PINNED.load(Ordering::Relaxed)
}

/// Whether the shelf may hide on its own now, on blur or an outside click.
pub fn should_auto_hide_clipboard_window() -> bool {
    !CLIPBOARD_WINDOW_PINNED.load(Ordering::Relaxed)
        && !CLIPBOARD_WINDOW_AUTO_HIDE_SUSPENDED.load(Ordering::Relaxed)
        && !text_editor::is_open()
}

/// Sets the user-controlled pinned state of the shelf.
pub fn set_clipboard_window_pinned(pinned: bool) {
    CLIPBOARD_WINDOW_PINNED.store(pinned, Ordering::Relaxed);
}

/// Pauses the shelf's auto-hide for a while, without touching the user-controlled pinned state.
pub fn set_clipboard_window_auto_hide_suspended(suspended: bool) {
    CLIPBOARD_WINDOW_AUTO_HIDE_SUSPENDED.store(suspended, Ordering::Relaxed);
}

pub fn set_clipboard_window_editing(app_handle: &AppHandle, editing: bool) -> Result<()> {
    #[cfg(target_os = "windows")]
    return windows::set_clipboard_window_editing(app_handle, editing);

    #[cfg(target_os = "macos")]
    {
        let _ = app_handle;
        let _ = editing;

        Ok(())
    }
}

/// Shelf visibility change event. The frontend uses it for UI side effects (default focus,
/// clearing the search, ...).
/// Emitted in one place by [`show_window`] / [`hide_window`], the same on both platforms,
/// without `tauri://focus` / `tauri://blur` (unreliable for the `focusable: false` shelf on
/// Windows).
const WINDOW_VISIBILITY_EVENT: &str = "window://visibility";

#[derive(Clone, serde::Serialize)]
struct WindowVisibilityPayload<'a> {
    label: &'a str,
    visible: bool,
}

pub(super) fn emit_visibility(app_handle: &AppHandle, label: &str, visible: bool) {
    if let Err(err) = app_handle.emit(
        WINDOW_VISIBILITY_EVENT,
        WindowVisibilityPayload { label, visible },
    ) {
        log::error!("emit window visibility failed: {err:?}");
    }
}

pub(super) fn get_window(app_handle: &AppHandle, label: &str) -> Result<WebviewWindow> {
    app_handle
        .get_webview_window(label)
        .ok_or_else(|| anyhow::anyhow!("window not found: {label}").into())
}

pub fn show_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    // Rebuild after destroy: a `DestroyWhenIdle` window lost its WebView after the idle timeout
    // and is rebuilt with the descriptor's
    // build fn. It starts with `visible: false`; the restore + show flow below is the usual one.
    if app_handle.get_webview_window(label).is_none() {
        if let Some(build) = lifecycle::rebuild_fn(label) {
            build(app_handle)?;
        }
    }

    // A shelf sliding away turns around from where it is, on the same monitor.
    let turning_back = label == CLIPBOARD_WINDOW_LABEL && is_clipboard_window_hiding();

    if label == CLIPBOARD_WINDOW_LABEL {
        if turning_back {
            // Keep the layout: the panel goes back to its resting frame.
        } else if let Err(err) = apply_clipboard_window_layout(app_handle) {
            log::warn!("apply clipboard window layout failed: {err}");
        }
    } else if label == ONBOARDING_WINDOW_LABEL {
        if let Err(err) = position_window(app_handle, label, WindowPosition::Center) {
            log::warn!("center onboarding window failed: {err}");
        }
    } else {
        let visible = get_window(app_handle, label)?.is_visible().unwrap_or(false);

        if !visible {
            // Secondary windows (Preferences, ...): position + size are restored only when
            // opening from hidden.
            // A visible window may have just been moved without being saved; restoring again
            // would pull it back.
            if let Err(err) = state::restore_window_state(app_handle, label) {
                log::warn!("restore window state failed for {label}: {err}");
            }
        }
    }

    #[cfg(target_os = "macos")]
    let result = macos::show_window(app_handle, label);
    #[cfg(target_os = "windows")]
    let result = windows::show_window(app_handle, label, turning_back);
    if result.is_ok() && !delays_clipboard_visibility_event(label) {
        if label == CLIPBOARD_WINDOW_LABEL {
            preview::resume_after_clipboard_show();
        }
        emit_visibility(app_handle, label, true);
        lifecycle::on_shown(app_handle, label);
    }
    result
}

/// The macOS shelf shows with a delay; visibility is emitted once the NSPanel is really shown.
fn delays_clipboard_visibility_event(label: &str) -> bool {
    cfg!(target_os = "macos") && label == CLIPBOARD_WINDOW_LABEL
}

/// Whether the shelf is sliding away: the OS still shows it, for the user it is closing.
fn is_clipboard_window_hiding() -> bool {
    #[cfg(target_os = "macos")]
    return macos::is_clipboard_panel_hiding();
    #[cfg(target_os = "windows")]
    return windows_slide::is_hiding();
}

pub fn hide_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    // The shelf is already sliding away: a resign-key, an outside click or a second Esc land here
    // again.
    if label == CLIPBOARD_WINDOW_LABEL && is_clipboard_window_hiding() {
        return Ok(());
    }

    // Save any window's live geometry before hiding: moves and resizes are saved here and
    // restored on the next show / launch.
    if let Err(err) = state::save_window_state(app_handle, label) {
        log::warn!("save window state on hide failed for {label}: {err}");
    }

    if label == CLIPBOARD_WINDOW_LABEL {
        preview::suppress_for_clipboard_hide(app_handle);
        text_editor::close_for_clipboard_hide(app_handle);
    }

    #[cfg(target_os = "macos")]
    let result = macos::hide_window(app_handle, label);
    #[cfg(target_os = "windows")]
    let result = windows::hide_window(app_handle, label);
    if result.is_ok() {
        emit_visibility(app_handle, label, false);
        lifecycle::on_hidden(app_handle, label, "hide");
    }
    result
}

/// A hide a page asked for (the shelf's Esc, ...). While the text editor is open the shelf stays
/// and the editor comes back to the front, so the shelf's keys cannot drop unsaved text.
pub fn hide_window_on_request(app_handle: &AppHandle, label: &str) -> Result<()> {
    if label == CLIPBOARD_WINDOW_LABEL && text_editor::is_open() {
        return text_editor::focus(app_handle);
    }

    hide_window(app_handle, label)
}

/// Hides the shelf before a paste keystroke and makes sure it is not key window.
///
/// macOS: a shelf already sliding away ignores the hide, but a click during the slide may have
/// made the panel key again, and the ⌘V would land in it. Resigning here, not in [`hide_window`],
/// keeps the resign-key handler from calling itself.
pub fn hide_window_for_paste(app_handle: &AppHandle) -> Result<()> {
    #[cfg(target_os = "macos")]
    let was_hiding = macos::is_clipboard_panel_hiding();

    hide_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;

    #[cfg(target_os = "macos")]
    if was_hiding {
        macos::resign_clipboard_panel_key(app_handle)?;
    }

    Ok(())
}

pub fn toggle_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    // A destroyed on-demand window (Preferences after the idle timeout) has no instance: counts
    // as not visible → show rebuilds it.
    let visible = app_handle
        .get_webview_window(label)
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    // A shelf sliding away is still visible to the OS, but for the user it is closing: the
    // shortcut opens it again.
    let visible = visible && !(label == CLIPBOARD_WINDOW_LABEL && is_clipboard_window_hiding());
    if visible {
        // The shortcut while editing goes back to the editor instead of closing both.
        hide_window_on_request(app_handle, label)
    } else {
        show_window(app_handle, label)
    }
}

pub fn show_taskbar_icon(app_handle: &AppHandle, visible: bool) -> Result<()> {
    #[cfg(target_os = "macos")]
    return macos::show_taskbar_icon(app_handle, visible);
    #[cfg(target_os = "windows")]
    return windows::show_taskbar_icon(app_handle, visible);
}

pub fn position_window(app_handle: &AppHandle, label: &str, pos: WindowPosition) -> Result<()> {
    let window = get_window(app_handle, label)?;
    position::position_window(&window, pos)
}

/// Applies the configured positioning before the shelf shows.
/// `restore_window_state` always runs first to restore size and a valid position (with the
/// off-screen fallback);
/// for policies other than Remember, `position_window` then sets the position.
/// The platform `show_window` runs in a main-thread closure, so set_position and show cannot
/// interleave and flicker.
fn apply_clipboard_window_layout(app_handle: &AppHandle) -> Result<()> {
    let Some(store) = app_handle.try_state::<SettingsStore>() else {
        return Ok(());
    };
    let snap = store.snapshot();
    let position = snap.clipboard.window.position;

    let _ = state::restore_window_state(app_handle, CLIPBOARD_WINDOW_LABEL)?;

    if matches!(position, WindowPosition::Remember) {
        return Ok(());
    }

    let window = get_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;
    position::position_window(&window, position)?;

    #[cfg(target_os = "windows")]
    if matches!(position, WindowPosition::Bottom) {
        if let Err(err) = windows::apply_shelf_backdrop(app_handle) {
            log::warn!("apply shelf backdrop failed: {err}");
        }
    }

    Ok(())
}

/// Saves the geometry of every window. Called when the app exits (`RunEvent::ExitRequested`),
/// covering "resized, then quit without closing", which neither hide nor close catches.
pub fn save_all_window_states(app_handle: &AppHandle) {
    for label in app_handle.webview_windows().into_keys() {
        if let Err(err) = state::save_window_state(app_handle, &label) {
            log::warn!("save window state on exit failed for {label}: {err}");
        }
    }
}

/// Handles a window close request so the app keeps running in the background (tray).
/// `true` means the close was intercepted and the caller must call `api.prevent_close()`.
///
/// The onboarding window is mandatory: its close request is only intercepted, not hidden; other
/// windows' close buttons all hide, never destroy.
/// `DestroyWhenIdle` windows start their idle timer in the `on_hidden` the hide triggers, and only
/// after the timeout does the lifecycle
/// manager `destroy` them, so the close path needs no destroy branch.
pub fn intercept_close_request(window: &Window) -> bool {
    if window.label() == ONBOARDING_WINDOW_LABEL {
        return true;
    }

    // The close button does not use `hide_window`, so the geometry is saved here, or
    // Preferences' moves / resizes would be lost.
    if let Err(err) = state::save_window_state(window.app_handle(), window.label()) {
        log::warn!(
            "save window state on close failed for {}: {err}",
            window.label()
        );
    }

    if let Err(err) = window.hide() {
        log::error!("hide window on close failed: {err:?}");
    } else {
        emit_visibility(window.app_handle(), window.label(), false);
        lifecycle::on_hidden(window.app_handle(), window.label(), "close");
    }
    true
}

/// Builds the Preferences window on demand (`DestroyWhenIdle`, not declared in
/// `tauri.conf.json`), so every window option lives in this builder.
///
/// It is created `visible: false`: [`show_window`] does the geometry restore + platform show,
/// like for every other window.
pub fn build_preference_window(app_handle: &AppHandle) -> Result<()> {
    if app_handle
        .get_webview_window(PREFERENCE_WINDOW_LABEL)
        .is_some()
    {
        return Ok(());
    }

    let builder = WebviewWindowBuilder::new(
        app_handle,
        PREFERENCE_WINDOW_LABEL,
        WebviewUrl::App("index.html/#/preference".into()),
    )
    .title("Plico Preference")
    .inner_size(960.0, 600.0)
    .min_inner_size(960.0, 600.0)
    .center()
    .maximizable(false)
    .skip_taskbar(true)
    .accept_first_mouse(true)
    .disable_drag_drop_handler()
    .visible(false);

    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);

    builder
        .build()
        .map_err(|err| anyhow::anyhow!("build preference window: {err}"))?;

    Ok(())
}

/// Creates the software update window on demand. The update flow is driven by the Rust updater
/// commands; the window only renders the state.
pub fn build_update_window(app_handle: &AppHandle) -> Result<()> {
    if app_handle.get_webview_window(UPDATE_WINDOW_LABEL).is_some() {
        return Ok(());
    }

    let builder = WebviewWindowBuilder::new(
        app_handle,
        UPDATE_WINDOW_LABEL,
        WebviewUrl::App("index.html/#/update".into()),
    )
    .title("Plico Update")
    .inner_size(520.0, 230.0)
    .min_inner_size(520.0, 230.0)
    .center()
    .maximizable(false)
    .resizable(false)
    .skip_taskbar(true)
    .accept_first_mouse(true)
    .disable_drag_drop_handler()
    .decorations(true)
    .transparent(false)
    .visible(false);

    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true);

    builder
        .build()
        .map_err(|err| anyhow::anyhow!("build update window: {err}"))?;

    Ok(())
}

/// Creates the first-launch onboarding window on demand. Always frameless, follows the app theme,
/// centered when opened.
pub fn build_onboarding_window(app_handle: &AppHandle) -> Result<()> {
    if app_handle
        .get_webview_window(ONBOARDING_WINDOW_LABEL)
        .is_some()
    {
        return Ok(());
    }

    WebviewWindowBuilder::new(
        app_handle,
        ONBOARDING_WINDOW_LABEL,
        WebviewUrl::App("index.html/#/onboarding".into()),
    )
    .title("Plico Onboarding")
    .inner_size(900.0, 600.0)
    .center()
    .resizable(false)
    .maximizable(false)
    .decorations(false)
    .transparent(true)
    .accept_first_mouse(true)
    .disable_drag_drop_handler()
    .visible(false)
    .build()
    .map_err(|err| anyhow::anyhow!("build onboarding window: {err}"))?;

    Ok(())
}

/// Creates and shows the first-launch onboarding window.
pub fn open_onboarding(app_handle: &AppHandle) -> Result<()> {
    if app_handle
        .get_webview_window(ONBOARDING_WINDOW_LABEL)
        .is_none()
    {
        build_onboarding_window(app_handle)?;
    }

    show_window(app_handle, ONBOARDING_WINDOW_LABEL)
}

/// Opens Preferences on a given setting.
///
/// When Preferences is alive the highlight event is emitted directly; after an idle release the
/// target goes into the pending slot first, then show
/// triggers the rebuild, and the rebuilt frontend pulls it with
/// [`take_pending_preference_highlight`], avoiding
/// the "async rebuild, lost push" race. Every "open Preferences on a setting" entry point must go
/// through here,
/// never the frontend's `show_window` followed by `emitTo`.
pub fn open_preference_with_highlight(app_handle: &AppHandle, setting_id: String) -> Result<()> {
    let exists = app_handle
        .get_webview_window(PREFERENCE_WINDOW_LABEL)
        .is_some();

    if !exists {
        set_pending_preference_highlight(setting_id.clone());
    }

    show_window(app_handle, PREFERENCE_WINDOW_LABEL)?;

    if exists {
        app_handle
            .emit_to(
                PREFERENCE_WINDOW_LABEL,
                PREFERENCE_HIGHLIGHT_EVENT,
                PreferenceHighlightPayload { setting_id },
            )
            .map_err(|err| anyhow::anyhow!("emit preference highlight: {err}"))?;
    }

    Ok(())
}

/// Stores the highlight target to scroll to, replacing the old one (only the latest is kept).
fn set_pending_preference_highlight(setting_id: String) {
    let mut guard = PENDING_PREFERENCE_HIGHLIGHT
        .lock()
        .unwrap_or_else(|poisoned| {
            log::error!("pending preference highlight mutex poisoned on set, recovering");
            poisoned.into_inner()
        });
    *guard = Some(setting_id);
}

/// Takes and clears the highlight target, for the rebuilt Preferences' first render.
pub fn take_pending_preference_highlight() -> Option<String> {
    let mut guard = PENDING_PREFERENCE_HIGHLIGHT
        .lock()
        .unwrap_or_else(|poisoned| {
            log::error!("pending preference highlight mutex poisoned on take, recovering");
            poisoned.into_inner()
        });
    guard.take()
}

/// Marker file under the state dir: "open Preferences on the next launch", left by a restart
/// asked from Preferences.
const REOPEN_PREFERENCES_MARKER: &str = "reopen-preferences";

/// Asks the next launch to open Preferences again.
pub fn mark_preferences_for_reopen(app_handle: &AppHandle) {
    let marker = match crate::core::paths::state_dir(app_handle) {
        Ok(dir) => dir.join(REOPEN_PREFERENCES_MARKER),
        Err(err) => {
            log::warn!("locate state dir for the Preferences reopen marker failed: {err}");
            return;
        }
    };

    if let Err(err) = std::fs::write(&marker, b"") {
        log::warn!("write the Preferences reopen marker failed: {err}");
    }
}

/// Opens Preferences when the previous instance asked for it (see
/// [`mark_preferences_for_reopen`]); the marker is used once.
pub fn reopen_preferences_if_marked(app_handle: &AppHandle) {
    let Ok(dir) = crate::core::paths::state_dir(app_handle) else {
        return;
    };
    let marker = dir.join(REOPEN_PREFERENCES_MARKER);
    if std::fs::remove_file(&marker).is_err() {
        return;
    }

    if let Err(err) = show_window(app_handle, PREFERENCE_WINDOW_LABEL) {
        log::warn!("reopen Preferences after restart failed: {err}");
    }
}
