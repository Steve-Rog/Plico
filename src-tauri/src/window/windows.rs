//! Windows windows: the shelf is not focusable by default, and becomes focusable for a while
//! when an input is being edited.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use tauri::{AppHandle, WebviewWindow};
use windows::Win32::Foundation::LRESULT;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
    SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WM_NCACTIVATE,
};

use super::{get_window, windows_slide, CLIPBOARD_WINDOW_LABEL};
use crate::core::sync::LockExt;
use crate::core::Result;
use crate::{keyboard, mouse};

static PRE_EDIT_FOREGROUND_HWND: Mutex<Option<isize>> = Mutex::new(None);

/// Whether [`apply_shelf_backdrop`] has requested the acrylic (Tauri applies it later on the main
/// thread and drops the result); never reset, as the acrylic is never removed.
static SHELF_BACKDROP_APPLIED: AtomicBool = AtomicBool::new(false);

/// Shows a window. The bottom shelf slides up from below the monitor (see [`windows_slide`]);
/// `turning_back` is a shelf reopened while it was sliding away, which goes back up from where it
/// is.
pub fn show_window(app_handle: &AppHandle, label: &str, turning_back: bool) -> Result<()> {
    let window = get_window(app_handle, label)?;
    let mut slide = None;
    if label == CLIPBOARD_WINDOW_LABEL {
        window
            .set_focusable(false)
            .map_err(|e| anyhow::anyhow!(e))?;
        clear_pre_edit_foreground();
        slide = windows_slide::prepare_open(app_handle, &window, turning_back);
    }

    window.show().map_err(|e| anyhow::anyhow!(e))?;
    window.unminimize().map_err(|e| anyhow::anyhow!(e))?;

    if label == CLIPBOARD_WINDOW_LABEL {
        keep_shelf_backdrop_active(&window);
        if let Some((track, generation)) = slide {
            super::shelf_open::prepare(app_handle, move |app| {
                if windows_slide::is_current(generation) {
                    keyboard::enable_navigation_keys(app);
                    mouse::enable_outside_click_hide(app);
                    windows_slide::play_open(track, generation);
                }
            });
        } else {
            keyboard::enable_navigation_keys(app_handle);
            mouse::enable_outside_click_hide(app_handle);
            super::shelf_shown(app_handle, None);
        }
    } else {
        window.set_focus().map_err(|e| anyhow::anyhow!(e))?;
    }

    Ok(())
}

pub fn set_clipboard_window_editing(app_handle: &AppHandle, editing: bool) -> Result<()> {
    let window = get_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;
    let raw_hwnd = window.hwnd().map_err(|e| anyhow::anyhow!(e))?;
    let hwnd = HWND(raw_hwnd.0 as isize);

    if editing {
        remember_pre_edit_foreground();
        keyboard::disable_navigation_keys();
        window.set_focusable(true).map_err(|e| anyhow::anyhow!(e))?;
        window.set_focus().map_err(|e| anyhow::anyhow!(e))?;

        return Ok(());
    }

    let should_restore_foreground = unsafe { GetForegroundWindow() == hwnd };
    window
        .set_focusable(false)
        .map_err(|e| anyhow::anyhow!(e))?;

    // The shelf input lost focus to the text editor: the hook must stay off and the remembered
    // app stays for `release_text_editor_focus`.
    if super::text_editor::is_open() {
        return Ok(());
    }

    if window.is_visible().unwrap_or(false) {
        keyboard::enable_navigation_keys(app_handle);
        mouse::enable_outside_click_hide(app_handle);
    }

    if should_restore_foreground {
        restore_pre_edit_foreground(hwnd);
    } else {
        clear_pre_edit_foreground();
    }

    Ok(())
}

/// Shows the text editor window in front with keyboard focus. The shelf's navigation keys are
/// paused (the hook would eat arrows / Enter / Esc) and the app the user was in is remembered,
/// for [`release_text_editor_focus`].
pub fn focus_text_editor(editor: &WebviewWindow) -> Result<()> {
    let editor_hwnd = HWND(editor.hwnd().map_err(|e| anyhow::anyhow!(e))?.0 as isize);

    remember_pre_edit_foreground();
    keyboard::disable_navigation_keys();

    // Through tao first, so it knows the window is visible (its `set_focus` and later `hide`
    // only act on a window it thinks is shown); then on top of the topmost shelf.
    editor.show().map_err(|e| anyhow::anyhow!(e))?;
    unsafe {
        SetWindowPos(
            editor_hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
        .map_err(|e| anyhow::anyhow!(e))?;
    }
    editor.set_focus().map_err(|e| anyhow::anyhow!(e))?;

    Ok(())
}

/// After the text editor closed: the shelf's navigation keys come back if it is still visible and
/// the app the user was in becomes the foreground window again (so a paste reaches it).
pub fn release_text_editor_focus(app_handle: &AppHandle, shelf_visible: bool) -> Result<()> {
    let shelf = get_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;
    let shelf_hwnd = HWND(shelf.hwnd().map_err(|e| anyhow::anyhow!(e))?.0 as isize);

    if shelf_visible {
        keyboard::enable_navigation_keys(app_handle);
        mouse::enable_outside_click_hide(app_handle);
        restore_pre_edit_foreground(shelf_hwnd);
    } else {
        clear_pre_edit_foreground();
    }

    Ok(())
}

/// Hides a window. The bottom shelf lets go of the keyboard and mouse at once (a paste right
/// after reaches the app behind) and then slides away (see [`windows_slide::hide`]).
pub fn hide_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    let window = get_window(app_handle, label)?;
    if label != CLIPBOARD_WINDOW_LABEL {
        window.hide().map_err(|e| anyhow::anyhow!(e))?;
        return Ok(());
    }

    keyboard::disable_navigation_keys();
    mouse::disable_outside_click_hide();
    crate::menu::context_window::hide(app_handle);
    // Before the focusable reset: the slide is skipped while the shelf holds the keyboard.
    windows_slide::hide(app_handle, &window)?;
    if let Err(err) = window.set_focusable(false) {
        log::warn!("reset clipboard window focusable on hide failed: {err:?}");
    }
    clear_pre_edit_foreground();

    Ok(())
}

/// Remembers the app the user was in, never one of Plico's own windows (shelf, editor).
fn remember_pre_edit_foreground() {
    let mut guard = lock_pre_edit_foreground();
    if guard.is_some() {
        return;
    }

    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0 == 0 || is_own_window(foreground) {
        return;
    }

    *guard = Some(foreground.0);
}

fn is_own_window(hwnd: HWND) -> bool {
    let mut process_id = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id as *mut u32)) };

    process_id == unsafe { GetCurrentProcessId() }
}

fn lock_pre_edit_foreground() -> MutexGuard<'static, Option<isize>> {
    PRE_EDIT_FOREGROUND_HWND.lock_or_recover()
}

fn restore_pre_edit_foreground(clipboard_hwnd: HWND) {
    let previous = lock_pre_edit_foreground().take();
    let Some(previous) = previous else {
        return;
    };

    let previous_hwnd = HWND(previous);
    if previous_hwnd == clipboard_hwnd || !unsafe { IsWindow(previous_hwnd).as_bool() } {
        return;
    }

    if !unsafe { SetForegroundWindow(previous_hwnd).as_bool() } {
        log::debug!("restore pre-edit foreground window was rejected by Windows");
    }
}

fn clear_pre_edit_foreground() {
    lock_pre_edit_foreground().take();
}

pub fn show_taskbar_icon(app_handle: &AppHandle, visible: bool) -> Result<()> {
    let window = get_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;
    window
        .set_skip_taskbar(!visible)
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// Paste-style shelf backdrop: native acrylic blur behind the (transparent) WebView plus
/// Windows 11 rounded corners, which borderless popup windows do not get by default.
///
/// DWM's own show / hide animations are turned off: the shelf slides itself
/// (`window/windows_slide.rs`), and after the close slide the hidden window goes back to its
/// resting top, where DWM's fade-out would otherwise play again.
pub fn apply_shelf_backdrop(app_handle: &AppHandle) -> Result<()> {
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};

    let window = get_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;
    if apply_rounded_acrylic(&window)? {
        SHELF_BACKDROP_APPLIED.store(true, Ordering::Relaxed);
        install_backdrop_subclass(&window);
    }

    let raw = window.hwnd().map_err(|e| anyhow::anyhow!(e))?;
    let hwnd = HWND(raw.0 as isize);
    let disabled = BOOL(1);
    // SAFETY: valid window handle and a BOOL, as DWMWA_TRANSITIONS_FORCEDISABLED expects.
    let transitions = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &disabled as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&disabled) as u32,
        )
    };
    if let Err(err) = transitions {
        log::warn!("turn off the shelf's DWM transitions failed: {err}");
    }

    Ok(())
}

/// Native acrylic behind a transparent WebView, plus the Windows 11 rounded corners and shadow
/// that borderless windows do not get by default. Says whether the acrylic was requested.
///
/// DWM blurs the acrylic only while the window is active: a window that never takes focus also
/// needs [`install_backdrop_subclass`].
pub fn apply_rounded_acrylic(window: &WebviewWindow) -> Result<bool> {
    use tauri::utils::config::WindowEffectsConfig;
    use tauri::window::{Effect, EffectsBuilder};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    let effects: WindowEffectsConfig = EffectsBuilder::new().effect(Effect::Acrylic).build();
    let requested = match window.set_effects(effects) {
        Ok(()) => true,
        Err(err) => {
            log::warn!("apply acrylic to {} failed: {err:?}", window.label());
            false
        }
    };

    let raw = window.hwnd().map_err(|e| anyhow::anyhow!(e))?;
    let preference = DWMWCP_ROUND;
    // SAFETY: valid window handle and a corner preference, as DWMWA_WINDOW_CORNER_PREFERENCE
    // expects.
    let corners = unsafe {
        DwmSetWindowAttribute(
            HWND(raw.0 as isize),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&preference) as u32,
        )
    };
    if let Err(err) = corners {
        log::warn!("round the corners of {} failed: {err}", window.label());
    }

    Ok(requested)
}

/// Id of the shelf's backdrop subclass ([`backdrop_subclass_proc`]).
const BACKDROP_SUBCLASS_ID: usize = 1;

/// Keeps the shelf's acrylic blurred (docs/SHELF-GLASS.md). DWM draws a system backdrop as a flat
/// color while it treats the window as inactive, and the shelf (`WS_EX_NOACTIVATE`) never becomes
/// active. `WM_NCACTIVATE(TRUE)` marks only the frame and backdrop as active: no focus, no
/// foreground change. Called after each show; later deactivations (after editing in the shelf,
/// when the text editor takes focus) are answered by [`backdrop_subclass_proc`]. It goes straight
/// to `DefWindowProcW` on the window's thread because tao, receiving it as a message, would report
/// the shelf as focused.
fn keep_shelf_backdrop_active(window: &WebviewWindow) {
    if !SHELF_BACKDROP_APPLIED.load(Ordering::Relaxed) {
        return;
    }

    let raw = match window.hwnd() {
        Ok(raw) => raw,
        Err(err) => {
            log::warn!("keep shelf acrylic active: no window handle: {err}");
            return;
        }
    };
    let hwnd = raw.0 as isize;

    let result = window.run_on_main_thread(move || {
        // SAFETY: plain Win32 call on the thread that owns the window; a stale handle only makes
        // DefWindowProcW fail.
        unsafe {
            let _ = DefWindowProcW(HWND(hwnd), WM_NCACTIVATE, WPARAM(1), LPARAM(0));
        }
    });
    if let Err(err) = result {
        log::warn!("keep shelf acrylic active failed: {err}");
    }
}

/// Installs [`backdrop_subclass_proc`] on the shelf. A subclass must be set from the thread that
/// owns the window, hence the main thread; setting it again with the same id only updates it.
fn install_backdrop_subclass(window: &WebviewWindow) {
    let raw = match window.hwnd() {
        Ok(raw) => raw,
        Err(err) => {
            log::warn!("shelf acrylic subclass: no window handle: {err}");
            return;
        }
    };
    let hwnd = raw.0 as isize;

    let result = window.run_on_main_thread(move || {
        // SAFETY: called on the thread that owns the window; the procedure is a plain function
        // that lives as long as the process.
        let installed = unsafe {
            SetWindowSubclass(
                HWND(hwnd),
                Some(backdrop_subclass_proc),
                BACKDROP_SUBCLASS_ID,
                0,
            )
        };
        if !installed.as_bool() {
            log::warn!("shelf acrylic subclass not installed");
        }
    });
    if let Err(err) = result {
        log::warn!("shelf acrylic subclass failed: {err}");
    }
}

/// Lets a real deactivation of the shelf through (tao still sees it and reports the focus loss),
/// then marks the frame and backdrop active again so the acrylic stays blurred.
unsafe extern "system" fn backdrop_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // Called by the system on the window's own thread with the message it received.
    let result = DefSubclassProc(hwnd, msg, wparam, lparam);

    if msg == WM_NCACTIVATE && wparam.0 == 0 {
        let _ = DefWindowProcW(hwnd, WM_NCACTIVATE, WPARAM(1), LPARAM(0));
    }

    result
}
