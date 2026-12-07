use std::cell::RefCell;
use std::collections::HashSet;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::json;
use tauri::{AppHandle, Emitter};
use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM};
use winapi::shared::windef::HWND;
use winapi::um::processthreadsapi::GetCurrentThreadId;
use winapi::um::winnt::{LANG_CHINESE, LANG_JAPANESE, LANG_KOREAN};
use winapi::um::winuser::{
    CallNextHookEx, GetAsyncKeyState, GetForegroundWindow, GetKeyState, GetKeyboardLayout,
    GetMessageW, GetWindowThreadProcessId, PostThreadMessageW, SendMessageTimeoutW,
    SetWindowsHookExW, ToUnicodeEx, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, SMTO_ABORTIFHUNG,
    SMTO_BLOCK, VK_APPS, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE,
    VK_F10, VK_HOME, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
    WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::{dead_keys, MENU_NAV_EVENT, NAV_EVENT};
use crate::menu::context_window::CONTEXT_MENU_WINDOW_LABEL;

static NAV_ENABLED: AtomicBool = AtomicBool::new(false);
/// Set by the frontend while the search query is non-empty: Space then types a space
/// instead of opening the preview (Paste-style type-to-search).
static SEARCH_TYPING: AtomicBool = AtomicBool::new(false);

pub fn set_search_typing(active: bool) {
    SEARCH_TYPING.store(active, Ordering::Relaxed);
}

/// Set while the item context menu window is open: its keys go to the menu, not the shelf.
static CONTEXT_MENU_KEYS: AtomicBool = AtomicBool::new(false);
thread_local! {
    /// Keys the menu consumed that are still down. The hook thread owns their lifetimes.
    static MENU_HELD_KEYS: RefCell<HashSet<u32>> = RefCell::default();
}
/// The Enter of an Alt+Enter still held down (0: none): its auto-repeat must neither open the
/// "paste as" menu again nor pick the highlighted format in it.
static MENU_OPENER_VK: AtomicU32 = AtomicU32::new(0);

/// Routes the menu keys ([`menu_key`]) to the context menu window while it is open.
pub fn set_context_menu_keys(active: bool) {
    CONTEXT_MENU_KEYS.store(active, Ordering::Relaxed);
}

fn key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16) & 0x8000 != 0 }
}

/// The spacing accent of a dead key typed in the search (`char` as `u32`, 0 = none), waiting for
/// the next key to compose with (see [`dead_keys::compose`]). Cleared by Backspace, by navigation
/// keys and on hide. Atomic: the hook must never block or panic.
static PENDING_DEAD: AtomicU32 = AtomicU32::new(0);

/// Set once a key went to the foreground app's input method: until Enter or Esc commits or
/// cancels the composition, the keys that drive it (Space, Backspace, arrows, Tab) go to the
/// app too instead of the shelf.
static IME_PASSTHROUGH: AtomicBool = AtomicBool::new(false);

fn take_pending_dead() -> Option<char> {
    char::from_u32(PENDING_DEAD.swap(0, Ordering::Relaxed)).filter(|c| *c != '\0')
}

fn has_pending_dead() -> bool {
    PENDING_DEAD.load(Ordering::Relaxed) != 0
}

/// What a key press types in the foreground app's layout.
enum Typed {
    Text(String),
    /// A dead key: its spacing accent, to be composed with the next key.
    Dead(char),
}

/// Translates a key press into what it would type in the foreground app, using that app's
/// keyboard layout. Returns `None` for non-printable keys.
///
/// The window is `focusable=false`, so the WebView never sees these keys; forwarding them
/// lets the user type to search without the shelf ever taking focus from the paste target.
unsafe fn typed_text(vk: u32, scan_code: u32) -> Option<Typed> {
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
    // n < 0: a dead key; with flag 0x4 Windows keeps no dead-key state, so the hook composes it.
    if n < 0 {
        let accent = char::from_u32(u32::from(buf[0])).filter(|c| !c.is_control())?;
        return Some(Typed::Dead(accent));
    }
    if n == 0 {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..n as usize]);
    if text.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(Typed::Text(text))
}

#[link(name = "imm32")]
extern "system" {
    /// The default IME window of `hwnd`'s thread (not exposed by the `winapi` crate).
    fn ImmGetDefaultIMEWnd(hwnd: HWND) -> HWND;
}

const WM_IME_CONTROL: UINT = 0x0283;
const IMC_GETCONVERSIONMODE: WPARAM = 0x0001;
const IMC_GETOPENSTATUS: WPARAM = 0x0005;
const IME_CMODE_NATIVE: usize = 0x0001;
/// Upper bound for asking the foreground app's IME window, well below the hook timeout.
const IME_QUERY_TIMEOUT_MS: UINT = 50;

/// True when the foreground app has a CJK input method open in native mode (Pinyin, kana,
/// Hangul). Its keys are then left to the app: an IME composes text only in the focused
/// window, which the non-activating shelf never is, so type-to-search would only get the Latin
/// letters. Other layouts return early without asking the app.
unsafe fn foreground_ime_composing() -> bool {
    let fg = GetForegroundWindow();
    let thread = GetWindowThreadProcessId(fg, null_mut());
    let language = ((GetKeyboardLayout(thread) as usize) & 0x3FF) as u16;
    if !matches!(language, LANG_CHINESE | LANG_JAPANESE | LANG_KOREAN) {
        return false;
    }

    let ime = ImmGetDefaultIMEWnd(fg);
    if ime.is_null() {
        return false;
    }

    let query = |command: WPARAM| -> Option<usize> {
        let mut result = 0usize;
        let sent = SendMessageTimeoutW(
            ime,
            WM_IME_CONTROL,
            command,
            0,
            // SMTO_BLOCK: no sent messages are handled while waiting, so the hook is not
            // re-entered in the middle of a key.
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            IME_QUERY_TIMEOUT_MS,
            &mut result,
        );
        (sent != 0).then_some(result)
    };

    let open = query(IMC_GETOPENSTATUS).unwrap_or(0) != 0;
    open && query(IMC_GETCONVERSIONMODE).unwrap_or(0) & IME_CMODE_NATIVE != 0
}

static HOOK_THREAD_ID: Mutex<Option<u32>> = Mutex::new(None);
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

fn consumed_keys() -> &'static Mutex<HashSet<u32>> {
    static SET: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

/// The letters of the editable shelf actions (`ShelfShortcuts::letter_mask`, bit n = 'A' + n), set
/// at startup and on every settings change. Atomic: read in the hook without locks.
static SHELF_LETTERS: AtomicU32 = AtomicU32::new(0);

/// Sets which Ctrl+letters the hook forwards to the shelf (`ShelfShortcuts::letter_mask`); called
/// with every settings broadcast, so a change applies even while the shelf stays visible.
pub fn set_shelf_letters(mask: u32) {
    SHELF_LETTERS.store(mask, Ordering::Relaxed);
}

/// Only the Ctrl shortcuts the frontend uses pass: the fixed A (select all), C (copy), Z (undo
/// delete), F (search), K (cheat sheet), Enter, Backspace, Delete, comma and digits 0-9, plus the
/// letters the user gave the editable actions (open, edit text, note, favorite, pin, range, new
/// pinboard, pin window).
/// Any other Ctrl+key reaches the app behind.
fn ctrl_shortcut_key(vk: u32) -> Option<String> {
    if (0x41..=0x5A).contains(&vk)
        && SHELF_LETTERS.load(Ordering::Relaxed) & (1 << (vk - 0x41)) != 0
    {
        return Some(((vk as u8) as char).to_ascii_lowercase().to_string());
    }

    match vk as i32 {
        0x41 => Some("a".to_string()),
        0x43 => Some("c".to_string()),
        0x5A => Some("z".to_string()),
        0x46 => Some("f".to_string()),
        0x4B => Some("k".to_string()),
        0xBC => Some(",".to_string()),
        0x30..=0x39 => Some(((vk as u8) as char).to_string()),
        VK_RETURN => Some("Enter".to_string()),
        VK_BACK => Some("Backspace".to_string()),
        VK_DELETE => Some("Delete".to_string()),
        _ => None,
    }
}

/// The shelf's keys without Ctrl, by the frontend's `KeyboardEvent.key` name: moving (arrows,
/// Home / End, PgUp / PgDn), Enter, Esc, Tab, Delete (removes the card) and the Menu key or
/// Shift+F10 (opens the card's menu). Plain F10 is left to the app behind (its menu bar).
fn nav_key(vk: u32, shift_down: bool) -> Option<&'static str> {
    match vk as i32 {
        VK_LEFT => Some("ArrowLeft"),
        VK_RIGHT => Some("ArrowRight"),
        VK_UP => Some("ArrowUp"),
        VK_DOWN => Some("ArrowDown"),
        VK_HOME => Some("Home"),
        VK_END => Some("End"),
        VK_PRIOR => Some("PageUp"),
        VK_NEXT => Some("PageDown"),
        VK_RETURN => Some("Enter"),
        VK_ESCAPE => Some("Escape"),
        VK_TAB => Some("Tab"),
        VK_DELETE => Some("Delete"),
        VK_APPS => Some("ContextMenu"),
        VK_F10 if shift_down => Some("F10"),
        _ => None,
    }
}

/// The key the open context menu handles, by the frontend's `KeyboardEvent.key` name: arrows move,
/// Enter / Space pick, → / ← open and close the submenu, Esc closes.
fn menu_key(vk: u32) -> Option<&'static str> {
    match vk as i32 {
        VK_HOME => Some("Home"),
        VK_END => Some("End"),
        VK_LEFT => Some("ArrowLeft"),
        VK_RIGHT => Some("ArrowRight"),
        VK_UP => Some("ArrowUp"),
        VK_DOWN => Some("ArrowDown"),
        VK_RETURN => Some("Enter"),
        VK_SPACE => Some(" "),
        VK_ESCAPE => Some("Escape"),
        VK_TAB => Some("Tab"),
        _ => None,
    }
}

/// Menu arrows can repeat while the menu is open. A held key must never become a shelf action
/// after the menu closes or after Ctrl changes which window would handle it.
fn suppress_menu_repeat(vk: u32, route_to_menu: bool) -> bool {
    MENU_HELD_KEYS.with_borrow(|keys| keys.contains(&vk))
        && (!route_to_menu || matches!(vk as i32, VK_RETURN | VK_SPACE | VK_ESCAPE))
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
    CONTEXT_MENU_KEYS.store(false, Ordering::Relaxed);
    MENU_OPENER_VK.store(0, Ordering::Relaxed);
    take_pending_dead();
    IME_PASSTHROUGH.store(false, Ordering::Relaxed);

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

fn emit_menu_nav(payload: serde_json::Value) {
    if let Some(app) = APP_HANDLE.get() {
        if let Err(err) = app.emit_to(CONTEXT_MENU_WINDOW_LABEL, MENU_NAV_EVENT, payload) {
            log::warn!("emit menu nav event failed: {err:?}");
        }
    }
}

/// A key that goes on to the shelf while the menu is open (a Ctrl shortcut, Ctrl+arrow, typed
/// text) closes the menu first, as a click elsewhere does.
fn dismiss_context_menu() {
    if CONTEXT_MENU_KEYS.load(Ordering::Relaxed) {
        emit_menu_nav(json!({ "type": "keydown", "key": "Dismiss" }));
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

    let nav_key = nav_key(vk, (GetAsyncKeyState(VK_SHIFT) as u16) & 0x8000 != 0);
    let preview_key = preview_key(vk);
    let shortcut_key = if ctrl_down {
        ctrl_shortcut_key(vk)
    } else {
        None
    };

    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        // ── Item context menu ─────────────────────────────────────────────
        // While it is open its keys go to it alone: an arrow must not move the card under the
        // menu, Enter must not paste. A Ctrl shortcut closes it and still acts on the card, like
        // the accelerator the menu shows next to the item.
        let menu_open = CONTEXT_MENU_KEYS.load(Ordering::Relaxed);
        let menu_nav = if menu_open && !ctrl_down {
            menu_key(vk)
        } else {
            None
        };
        if suppress_menu_repeat(vk, menu_nav.is_some()) {
            return 1;
        }
        if MENU_OPENER_VK.load(Ordering::Relaxed) == vk {
            return 1;
        }

        if menu_open {
            if let Some(key) = menu_nav {
                take_pending_dead();
                let shift_down = (GetAsyncKeyState(VK_SHIFT) as u16) & 0x8000 != 0;
                emit_menu_nav(json!({ "type": "keydown", "key": key, "shiftKey": shift_down }));
                MENU_HELD_KEYS.with_borrow_mut(|keys| keys.insert(vk));
                consumed_keys()
                    .lock()
                    .expect("consumed keys poisoned")
                    .insert(vk);
                return 1;
            }

            // Another shelf key (Delete, PgUp / PgDn, the Menu key) only closes the menu: it must
            // not also delete or move the card under it.
            if nav_key.is_some() && !ctrl_down {
                take_pending_dead();
                dismiss_context_menu();
                MENU_HELD_KEYS.with_borrow_mut(|keys| keys.insert(vk));
                consumed_keys()
                    .lock()
                    .expect("consumed keys poisoned")
                    .insert(vk);
                return 1;
            }

            if shortcut_key.is_some() || menu_key(vk).is_some() || nav_key.is_some() {
                dismiss_context_menu();
            }
        }

        // ── Input method composition in the app behind ────────────────────
        if IME_PASSTHROUGH.load(Ordering::Relaxed) && !ctrl_down {
            if matches!(vk as i32, VK_RETURN | VK_ESCAPE) {
                IME_PASSTHROUGH.store(false, Ordering::Relaxed);
            }
            if vk as i32 == VK_BACK || vk as i32 == VK_SPACE || nav_key.is_some() {
                return CallNextHookEx(null_mut(), code, wparam, lparam);
            }
        }

        // ── Type-to-search ────────────────────────────────────────────────
        // Plain Backspace edits the search query instead of reaching the app behind; after a
        // dead key it only cancels the accent, as in a text field.
        if vk as i32 == VK_BACK && !ctrl_down {
            dismiss_context_menu();
            if take_pending_dead().is_none() {
                emit_nav(json!({ "type": "keydown", "key": "Backspace" }));
            }
            consumed_keys()
                .lock()
                .expect("consumed keys poisoned")
                .insert(vk);
            return 1;
        }

        let alt_gr = key_down(VK_RMENU);
        let plain_alt = key_down(VK_LMENU);
        let win = key_down(VK_LWIN) || key_down(VK_RWIN);
        // Space after a dead key types the accent, even with an empty search.
        let typing_space =
            vk as i32 == VK_SPACE && (SEARCH_TYPING.load(Ordering::Relaxed) || has_pending_dead());
        let printable_candidate = (!ctrl_down || alt_gr)
            && !plain_alt
            && !win
            && nav_key.is_none()
            && (preview_key.is_none() || typing_space);
        if printable_candidate {
            if foreground_ime_composing() {
                take_pending_dead();
                IME_PASSTHROUGH.store(true, Ordering::Relaxed);
                return CallNextHookEx(null_mut(), code, wparam, lparam);
            }
            IME_PASSTHROUGH.store(false, Ordering::Relaxed);
        }
        if printable_candidate {
            if let Some(typed) = typed_text(vk, kbd.scanCode) {
                let text = match (typed, take_pending_dead()) {
                    (Typed::Text(text), Some(dead)) => Some(dead_keys::compose(dead, &text)),
                    (Typed::Text(text), None) => Some(text),
                    // Two dead keys in a row type both accents, as Windows does.
                    (Typed::Dead(accent), Some(dead)) => Some(format!("{dead}{accent}")),
                    (Typed::Dead(accent), None) => {
                        PENDING_DEAD.store(u32::from(accent), Ordering::Relaxed);
                        None
                    }
                };
                if let Some(text) = text {
                    dismiss_context_menu();
                    // `key` stays neutral so existing handlers (Space = preview, digits, …)
                    // ignore it; the search box reads `text`.
                    emit_nav(json!({ "type": "keydown", "key": "Unidentified", "text": text }));
                }
                consumed_keys()
                    .lock()
                    .expect("consumed keys poisoned")
                    .insert(vk);
                return 1;
            }
        }

        if nav_key.is_some() || shortcut_key.is_some() || preview_key.is_some() {
            take_pending_dead();
        }

        if let Some(shortcut_key) = shortcut_key {
            let repeat = !consumed_keys()
                .lock()
                .expect("consumed keys poisoned")
                .insert(vk);
            if let Some(app) = APP_HANDLE.get() {
                if let Err(err) = app.emit(
                    NAV_EVENT,
                    json!({ "type": "keydown", "key": shortcut_key, "ctrlKey": true, "repeat": repeat }),
                ) {
                    log::warn!("emit nav event failed: {err:?}");
                }
            }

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
                    "Tab" | "Enter" | "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" | "F10"
                ) && (GetAsyncKeyState(VK_SHIFT) as u16) & 0x8000 != 0;
                // Alt+Enter opens the "paste as" menu. The app behind saw Alt go down and will
                // see it go up with no key between (this hook ate Enter): that release would open
                // its menu bar, so a neutral key is tapped while Alt is still held. Left Alt
                // only: Right Alt is AltGr on most European layouts.
                let alt_enter = nav_key == "Enter" && plain_alt;
                if alt_enter {
                    crate::keystroke::mask_alt_menu();
                    MENU_OPENER_VK.store(vk, Ordering::Relaxed);
                }

                if let Err(err) = app.emit(
                    NAV_EVENT,
                    json!({
                        "type": "keydown",
                        "key": nav_key,
                        "shiftKey": shift_down,
                        "altKey": alt_enter,
                    }),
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
        MENU_HELD_KEYS.with_borrow_mut(|keys| keys.remove(&vk));
        if MENU_OPENER_VK.load(Ordering::Relaxed) == vk {
            MENU_OPENER_VK.store(0, Ordering::Relaxed);
        }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_menu_presses_stay_consumed_until_their_own_keyup() {
        let enter = VK_RETURN as u32;
        let right = VK_RIGHT as u32;
        MENU_HELD_KEYS.with_borrow_mut(|keys| {
            keys.insert(enter);
            keys.insert(right);
        });

        assert!(suppress_menu_repeat(enter, true));
        assert!(!suppress_menu_repeat(right, true));
        assert!(suppress_menu_repeat(enter, false));
        assert!(suppress_menu_repeat(right, false));

        MENU_HELD_KEYS.with_borrow_mut(|keys| keys.remove(&right));
        assert!(suppress_menu_repeat(enter, false));
        assert!(!suppress_menu_repeat(right, false));
        MENU_HELD_KEYS.with_borrow_mut(|keys| keys.remove(&enter));
        assert!(!suppress_menu_repeat(enter, false));
    }

    #[test]
    fn shelf_gets_jump_delete_and_menu_keys_but_not_plain_f10() {
        assert_eq!(nav_key(VK_HOME as u32, false), Some("Home"));
        assert_eq!(nav_key(VK_NEXT as u32, false), Some("PageDown"));
        assert_eq!(nav_key(VK_DELETE as u32, false), Some("Delete"));
        assert_eq!(nav_key(VK_APPS as u32, false), Some("ContextMenu"));
        assert_eq!(nav_key(VK_F10 as u32, true), Some("F10"));
        assert_eq!(nav_key(VK_F10 as u32, false), None);
        assert_eq!(ctrl_shortcut_key(0x41).as_deref(), Some("a"));
    }

    #[test]
    fn context_menu_gets_navigation_pick_and_close_keys() {
        assert_eq!(menu_key(VK_DOWN as u32), Some("ArrowDown"));
        assert_eq!(menu_key(VK_RIGHT as u32), Some("ArrowRight"));
        assert_eq!(menu_key(VK_RETURN as u32), Some("Enter"));
        assert_eq!(menu_key(VK_SPACE as u32), Some(" "));
        assert_eq!(menu_key(VK_ESCAPE as u32), Some("Escape"));
        assert_eq!(menu_key(VK_END as u32), Some("End"));
        assert_eq!(menu_key(VK_BACK as u32), None);
        assert_eq!(menu_key(0x41), None);
    }
}
