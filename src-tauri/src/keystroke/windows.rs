use anyhow::anyhow;
use std::mem::{size_of, zeroed};
use winapi::um::winuser::{
    SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
};

use crate::core::error::Result;

/// Virtual key code of V (not exported by winapi).
const VK_V: u16 = 0x56;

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
