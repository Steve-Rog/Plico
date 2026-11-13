use std::collections::HashSet;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::json;
use tauri::{AppHandle, Emitter};
use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM};
use winapi::um::processthreadsapi::GetCurrentThreadId;
use winapi::um::winuser::{
    CallNextHookEx, GetAsyncKeyState, GetForegroundWindow, GetKeyState, GetKeyboardLayout,
    GetMessageW, GetWindowThreadProcessId, PostThreadMessageW, SetWindowsHookExW, ToUnicodeEx,
    UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_ESCAPE, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RETURN, VK_RIGHT,
    VK_RMENU, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::NAV_EVENT;

static NAV_ENABLED: AtomicBool = AtomicBool::new(false);
/// Set by the frontend while the search query is non-empty: Space then types a space
/// instead of opening the preview (Paste-style type-to-search).
static SEARCH_TYPING: AtomicBool = AtomicBool::new(false);

pub fn set_search_typing(active: bool) {
    SEARCH_TYPING.store(active, Ordering::Relaxed);
}

fn key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16) & 0x8000 != 0 }
}

/// Translates a key press into the text it would type in the foreground app, using that
/// app's keyboard layout. Returns `None` for non-printable keys and dead keys.
///
/// The window is `focusable=false`, so the WebView never sees these keys; forwarding them
/// lets the user type to search without the shelf ever taking focus from the paste target.
unsafe fn typed_text(vk: u32, scan_code: u32) -> Option<String> {
    let fg = GetForegroundWindow();
    let thread = GetWindowThreadProcessId(fg, null_mut());
    let layout = GetKeyboardLayout(thread);

    let mut state = [0u8; 256];
    if key_down(VK_SHIFT) {
        state[VK_SHIFT as usize] = 0x80;
    }
    if (GetKeyState(VK_CAPITAL) & 1) != 0 {
        state[VK_CAPITAL as usize] = 0x01;
    }
    // AltGr arrives as RAlt (+ a synthetic LCtrl); ToUnicodeEx expects Ctrl+Alt set.
    if key_down(VK_RMENU) {
        state[VK_CONTROL as usize] = 0x80;
        state[VK_MENU as usize] = 0x80;
    }

    let mut buf = [0u16; 8];
    // Flag 0x4: do not change the kernel keyboard state (Windows 10 1607+), so dead-key
    // sequences typed afterwards in the foreground app are not corrupted.
    let n = ToUnicodeEx(
        vk,
        scan_code,
        state.as_ptr(),
        buf.as_mut_ptr(),
        buf.len() as i32,
        0x4,
        layout,
    );
    // TODO(windows): a dead key (n < 0) and IME text never reach type-to-search, so "´ then e"
    // searches "e" and Pinyin is typed as Latin letters. macOS fixed this by keeping the search
    // box focused so the OS composes the text; here either keep the dead key and combine it with
    // the next key, or let the shelf take focus for search (see docs/ROADMAP.md).
    if n <= 0 {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..n as usize]);
    if text.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(text)
}
static HOOK_THREAD_ID: Mutex<Option<u32>> = Mutex::new(None);
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

fn consumed_keys() -> &'static Mutex<HashSet<u32>> {
    static SET: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Only the Ctrl shortcuts the frontend uses pass: C, Z (undo delete), D, E (edit text), F, K, M,
/// N, O, P, Q, T, Enter, Backspace, Delete, comma and digits 0-9.
fn ctrl_shortcut_key(vk: u32) -> Option<String> {
    match vk as i32 {
        0x43 => Some("c".to_string()),
        0x5A => Some("z".to_string()),
        0x44 => Some("d".to_string()),
        0x45 => Some("e".to_string()),
        0x46 => Some("f".to_string()),
        0x4B => Some("k".to_string()),
        0x4D => Some("m".to_string()),
        0x4E => Some("n".to_string()),
        0x4F => Some("o".to_string()),
        0x50 => Some("p".to_string()),
        0x51 => Some("q".to_string()),
        0x54 => Some("t".to_string()),
        0xBC => Some(",".to_string()),
        0x30..=0x39 => Some(((vk as u8) as char).to_string()),
        VK_RETURN => Some("Enter".to_string()),
        VK_BACK => Some("Backspace".to_string()),
        VK_DELETE => Some("Delete".to_string()),
        _ => None,
    }
}

fn nav_key(vk: u32) -> Option<&'static str> {
    match vk as i32 {
        VK_LEFT => Some("ArrowLeft"),
        VK_RIGHT => Some("ArrowRight"),
        VK_UP => Some("ArrowUp"),
        VK_DOWN => Some("ArrowDown"),
        VK_RETURN => Some("Enter"),
        VK_ESCAPE => Some("Escape"),
        VK_TAB => Some("Tab"),
        _ => None,
    }
}

/// Preview keys send keydown / keyup in pairs: the frontend shows while held and closes on release.
fn preview_key(vk: u32) -> Option<&'static str> {
    match vk as i32 {
        VK_SPACE => Some(" "),
        _ => None,
    }
}

pub fn enable_navigation_keys(app: &AppHandle) {
    let _ = APP_HANDLE.set(app.clone());
    NAV_ENABLED.store(true, Ordering::Relaxed);

    // A hook thread already exists: no new thread, restoring NAV_ENABLED is enough.
    if HOOK_THREAD_ID
        .lock()
        .expect("hook thread id poisoned")
        .is_some()
    {
        return;
    }

    std::thread::spawn(|| unsafe {
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), null_mut(), 0);
        if hook.is_null() {
            log::error!("SetWindowsHookExW failed");
            return;
        }

        *HOOK_THREAD_ID.lock().expect("hook thread id poisoned") = Some(GetCurrentThreadId());

        let mut msg: MSG = std::mem::zeroed();
        // GetMessageW returns 0 on WM_QUIT → the message pump ends.
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}

        UnhookWindowsHookEx(hook);
        *HOOK_THREAD_ID.lock().expect("hook thread id poisoned") = None;
        consumed_keys()
            .lock()
            .expect("consumed keys poisoned")
            .clear();
    });
}

pub fn disable_navigation_keys() {
    NAV_ENABLED.store(false, Ordering::Relaxed);

    // When hiding, tell the frontend Ctrl is released: the hook thread exits right after,
    // so the real Ctrl keyup is never caught and the frontend would keep "Ctrl down".
    if let Some(app) = APP_HANDLE.get() {
        if let Err(err) = app.emit(
            NAV_EVENT,
            json!({ "type": "keyup", "key": "Control", "ctrlKey": false }),
        ) {
            log::warn!("emit nav event failed: {err:?}");
        }
    }

    let tid = HOOK_THREAD_ID
        .lock()
        .expect("hook thread id poisoned")
        .take();
    if let Some(tid) = tid {
        unsafe {
            PostThreadMessageW(tid, WM_QUIT, 0, 0);
        }
    }
}

fn emit_nav(payload: serde_json::Value) {
    if let Some(app) = APP_HANDLE.get() {
        if let Err(err) = app.emit(NAV_EVENT, payload) {
            log::warn!("emit nav event failed: {err:?}");
        }
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || !NAV_ENABLED.load(Ordering::Relaxed) {
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    let kbd = &*(lparam as *const KBDLLHOOKSTRUCT);
    let vk = kbd.vkCode;
    let msg = wparam as UINT;
    let ctrl_down = (GetAsyncKeyState(VK_CONTROL) as u16) & 0x8000 != 0;

    let is_ctrl = matches!(vk as i32, VK_CONTROL | VK_LCONTROL | VK_RCONTROL);

    if is_ctrl {
        if let Some(app) = APP_HANDLE.get() {
            let event_type = if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                Some("keydown")
            } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                Some("keyup")
            } else {
                None
            };

            if let Some(event_type) = event_type {
                if let Err(err) = app.emit(
                    NAV_EVENT,
                    json!({ "type": event_type, "key": "Control", "ctrlKey": event_type == "keydown" }),
                ) {
                    log::warn!("emit nav event failed: {err:?}");
                }
            }
        }

        // Ctrl state is only for frontend display and key combos; not swallowed here, so system
        // behavior is unchanged.
        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    // Shift is forwarded like Ctrl so the (non-focusable) shelf can tell Shift+click from a plain
    // click; the key itself is never consumed, typed capitals still reach the search.
    if matches!(vk, 0x10 | 0xA0 | 0xA1) {
        let event_type = if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            Some("keydown")
        } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
            Some("keyup")
        } else {
            None
        };
        if let Some(event_type) = event_type {
            emit_nav(
                json!({ "type": event_type, "key": "Shift", "shiftKey": event_type == "keydown" }),
            );
        }

        return CallNextHookEx(null_mut(), code, wparam, lparam);
    }

    let nav_key = nav_key(vk);
    let preview_key = preview_key(vk);
    let shortcut_key = if ctrl_down {
        ctrl_shortcut_key(vk)
    } else {
        None
    };

    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        // ── Type-to-search ────────────────────────────────────────────────
        // Plain Backspace edits the search query instead of reaching the app behind.
        if vk as i32 == VK_BACK && !ctrl_down {
            emit_nav(json!({ "type": "keydown", "key": "Backspace" }));
            consumed_keys()
                .lock()
                .expect("consumed keys poisoned")
                .insert(vk);
            return 1;
        }

        let alt_gr = key_down(VK_RMENU);
        let plain_alt = key_down(VK_LMENU);
        let win = key_down(VK_LWIN) || key_down(VK_RWIN);
        let typing_space = vk as i32 == VK_SPACE && SEARCH_TYPING.load(Ordering::Relaxed);
        let printable_candidate = (!ctrl_down || alt_gr)
            && !plain_alt
            && !win
            && nav_key.is_none()
            && (preview_key.is_none() || typing_space);
        if printable_candidate {
            if let Some(text) = typed_text(vk, kbd.scanCode) {
                // `key` stays neutral so existing handlers (Space = preview, digits, …) ignore
                // it; the search box reads `text`.
                emit_nav(json!({ "type": "keydown", "key": "Unidentified", "text": text }));
                consumed_keys()
                    .lock()
                    .expect("consumed keys poisoned")
                    .insert(vk);
                return 1;
            }
        }

        if let Some(shortcut_key) = shortcut_key {
            if let Some(app) = APP_HANDLE.get() {
                if let Err(err) = app.emit(
                    NAV_EVENT,
                    json!({ "type": "keydown", "key": shortcut_key, "ctrlKey": true }),
                ) {
                    log::warn!("emit nav event failed: {err:?}");
                }
            }

            consumed_keys()
                .lock()
                .expect("consumed keys poisoned")
                .insert(vk);
            return 1;
        }

        if let Some(preview_key) = preview_key {
            let mut consumed = consumed_keys().lock().expect("consumed keys poisoned");
            if consumed.contains(&vk) {
                return 1;
            }

            consumed.insert(vk);
            drop(consumed);

            if let Some(app) = APP_HANDLE.get() {
                if let Err(err) = app.emit(
                    NAV_EVENT,
                    json!({ "type": "keydown", "key": preview_key, "code": "Space" }),
                ) {
                    log::warn!("emit nav event failed: {err:?}");
                }
            }

            return 1;
        }

        if let Some(nav_key) = nav_key {
            if let Some(app) = APP_HANDLE.get() {
                let shift_down = matches!(
                    nav_key,
                    "Tab" | "Enter" | "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown"
                ) && (GetAsyncKeyState(VK_SHIFT) as u16) & 0x8000 != 0;

                if let Err(err) = app.emit(
                    NAV_EVENT,
                    json!({ "type": "keydown", "key": nav_key, "shiftKey": shift_down }),
                ) {
                    log::warn!("emit nav event failed: {err:?}");
                }
            }
            // Remember the KEYDOWN's VK: the paired KEYUP is swallowed too,
            // or the focused app behind would get a lone KEYUP and act oddly.
            consumed_keys()
                .lock()
                .expect("consumed keys poisoned")
                .insert(vk);
            return 1;
        }
    } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
        if let Some(preview_key) = preview_key {
            if consumed_keys()
                .lock()
                .expect("consumed keys poisoned")
                .remove(&vk)
            {
                if let Some(app) = APP_HANDLE.get() {
                    if let Err(err) = app.emit(
                        NAV_EVENT,
                        json!({ "type": "keyup", "key": preview_key, "code": "Space" }),
                    ) {
                        log::warn!("emit nav event failed: {err:?}");
                    }
                }

                return 1;
            }
        }

        if consumed_keys()
            .lock()
            .expect("consumed keys poisoned")
            .remove(&vk)
        {
            return 1;
        }
    }

    CallNextHookEx(null_mut(), code, wparam, lparam)
}
