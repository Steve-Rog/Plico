//! Windows windows: the shelf is not focusable by default, and becomes focusable for a while
//! when an input is being edited.

use std::sync::{Mutex, MutexGuard};

use tauri::{AppHandle, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow, SetWindowPos,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
};

use super::{get_window, CLIPBOARD_WINDOW_LABEL};
use crate::core::Result;
use crate::{keyboard, mouse};

static PRE_EDIT_FOREGROUND_HWND: Mutex<Option<isize>> = Mutex::new(None);

// TODO(windows): slide the shelf window itself on open and close. The acrylic belongs to the
// window (DWM), so the page cannot slide: start at the monitor's bottom edge and step the window
// up with SetWindowPos(SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE), one step per DwmFlush,
// ~260 ms with an iOS curve; close ~180 ms ease-in before the hide, cancelled by a new show; no
// slide when another monitor lies below. Not written yet because this code cannot be compiled
// from the Mac; see docs/ROADMAP.md.
pub fn show_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    let window = get_window(app_handle, label)?;
    if label == CLIPBOARD_WINDOW_LABEL {
        window
            .set_focusable(false)
            .map_err(|e| anyhow::anyhow!(e))?;
        clear_pre_edit_foreground();
    }

    window.show().map_err(|e| anyhow::anyhow!(e))?;
    window.unminimize().map_err(|e| anyhow::anyhow!(e))?;

    if label == CLIPBOARD_WINDOW_LABEL {
        keyboard::enable_navigation_keys(app_handle);
        mouse::enable_outside_click_hide(app_handle);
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

pub fn hide_window(app_handle: &AppHandle, label: &str) -> Result<()> {
    let window = get_window(app_handle, label)?;
    window.hide().map_err(|e| anyhow::anyhow!(e))?;
    if label == CLIPBOARD_WINDOW_LABEL {
        if let Err(err) = window.set_focusable(false) {
            log::warn!("reset clipboard window focusable on hide failed: {err:?}");
        }
        clear_pre_edit_foreground();
        keyboard::disable_navigation_keys();
        mouse::disable_outside_click_hide();
        crate::menu::context_window::hide(app_handle);
    }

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
    PRE_EDIT_FOREGROUND_HWND.lock().unwrap_or_else(|poisoned| {
        log::error!("pre-edit foreground mutex poisoned, recovering");
        poisoned.into_inner()
    })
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
pub fn apply_shelf_backdrop(app_handle: &AppHandle) -> Result<()> {
    use tauri::utils::config::WindowEffectsConfig;
    use tauri::window::{Effect, EffectsBuilder};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    let window = get_window(app_handle, CLIPBOARD_WINDOW_LABEL)?;
    let effects: WindowEffectsConfig = EffectsBuilder::new().effect(Effect::Acrylic).build();
    if let Err(err) = window.set_effects(effects) {
        log::warn!("apply shelf acrylic failed: {err:?}");
    }

    let raw = window.hwnd().map_err(|e| anyhow::anyhow!(e))?;
    let hwnd = HWND(raw.0 as isize);
    let preference = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &preference as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&preference) as u32,
        );
    }

    Ok(())
}
