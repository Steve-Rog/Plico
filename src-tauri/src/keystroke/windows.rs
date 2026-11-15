use anyhow::anyhow;
use std::mem::{size_of, zeroed};
use winapi::um::winuser::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

use crate::core::error::Result;

/// Virtual key code of V (not exported by winapi).
const VK_V: u16 = 0x56;

/// An unassigned virtual key: apps ignore it, but it counts as "another key" for the Alt menu.
const VK_MENU_MASK: u16 = 0xE8;

/// Whether the key is down right now (high bit of `GetAsyncKeyState`).
fn key_down(vk: i32) -> bool {
    // SAFETY: plain query of the asynchronous key state, no pointers.
    (unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000) != 0
}

/// Whether Ctrl, Alt, Shift or a Windows key is held right now.
pub(super) fn modifiers_held() -> bool {
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(key_down)
}

/// While Alt is held after an Alt shortcut, taps an unassigned key so the target app does not
/// read the coming Alt release as "open the menu bar": `RegisterHotKey` swallowed the shortcut's
/// letter, so the app only saw Alt go down. Same trick as AutoHotkey's menu mask key.
pub fn mask_alt_menu() {
    if !key_down(VK_MENU) {
        return;
    }

    // SAFETY: `INPUT` is plain old data; all-zero is a valid value, filled in below.
    let mut inputs: [INPUT; 2] = unsafe { zeroed() };
    for (input, flags) in inputs.iter_mut().zip([0, KEYEVENTF_KEYUP]) {
        input.type_ = INPUT_KEYBOARD;
        // SAFETY: `INPUT` is zeroed and typed as a keyboard input, so `ki` is the active union
        // field.
        unsafe {
            *input.u.ki_mut() = KEYBDINPUT {
                wVk: VK_MENU_MASK,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            };
        }
    }

    // SAFETY: the array holds `inputs.len()` initialized keyboard inputs of `size_of::<INPUT>()`.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_mut_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != inputs.len() {
        log::warn!("menu mask key: SendInput injected {sent}/{}", inputs.len());
    }
}

/// Posts one Ctrl+V to the system event queue, to paste.
///
/// Why Ctrl+V and not Shift+Insert:
/// - Monaco editor (VS Code chat input, every web-embedded code editor) reads Insert as
///   "toggle insert/overwrite" and swallows the Shift: no paste, and a block cursor.
/// - Ctrl+V is the common convention of Windows / Chromium / Electron / modern IDE inputs,
///   whatever the clipboard content, so it works in the most places.
pub fn simulate_paste() -> Result<()> {
    let mut inputs: [INPUT; 4] = unsafe { zeroed() };

    // Ctrl down
    inputs[0].type_ = INPUT_KEYBOARD;
    unsafe {
        *inputs[0].u.ki_mut() = KEYBDINPUT {
            wVk: VK_CONTROL as u16,
            wScan: 0,
            dwFlags: 0,
            time: 0,
            dwExtraInfo: 0,
        };
    }
    // V down
    inputs[1].type_ = INPUT_KEYBOARD;
    unsafe {
        *inputs[1].u.ki_mut() = KEYBDINPUT {
            wVk: VK_V,
            wScan: 0,
            dwFlags: 0,
            time: 0,
            dwExtraInfo: 0,
        };
    }
    // V up
    inputs[2].type_ = INPUT_KEYBOARD;
    unsafe {
        *inputs[2].u.ki_mut() = KEYBDINPUT {
            wVk: VK_V,
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
    }
    // Ctrl up
    inputs[3].type_ = INPUT_KEYBOARD;
    unsafe {
        *inputs[3].u.ki_mut() = KEYBDINPUT {
            wVk: VK_CONTROL as u16,
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
    }

    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_mut_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != inputs.len() {
        return Err(anyhow!("SendInput injected {sent}/{} events", inputs.len()).into());
    }
    Ok(())
}
