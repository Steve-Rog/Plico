use anyhow::anyhow;
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, CGKeyCode};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

use crate::core::error::Result;

/// kVK_ANSI_V, the hardware-independent key code from HIToolbox/Events.h.
const KEY_V: CGKeyCode = 0x09;

/// Posts one ⌘V to the system event queue, to paste.
///
/// The user must grant this app the permission in System Settings → Privacy & Security →
/// Accessibility;
/// without it CGEvent is dropped silently: macOS security, cannot be worked around.
pub fn simulate_paste() -> Result<()> {
    log_paste_context();

    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
        .map_err(|_| anyhow!("create CGEventSource failed"))?;

    let key_down = CGEvent::new_keyboard_event(source.clone(), KEY_V, true)
        .map_err(|_| anyhow!("create key-down event failed"))?;
    key_down.set_flags(CGEventFlags::CGEventFlagCommand);
    key_down.post(CGEventTapLocation::HID);

    let key_up = CGEvent::new_keyboard_event(source, KEY_V, false)
        .map_err(|_| anyhow!("create key-up event failed"))?;
    key_up.set_flags(CGEventFlags::CGEventFlagCommand);
    key_up.post(CGEventTapLocation::HID);

    Ok(())
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGEventSourceFlagsState(state_id: i32) -> u64;
}

/// `kCGEventSourceStateCombinedSessionState`: the keys held on every keyboard of the session.
const COMBINED_SESSION_STATE: i32 = 0;

/// Whether ⌘, ⌥, ⇧ or ⌃ is held right now.
pub(super) fn modifiers_held() -> bool {
    let mask = CGEventFlags::CGEventFlagCommand
        | CGEventFlags::CGEventFlagAlternate
        | CGEventFlags::CGEventFlagShift
        | CGEventFlags::CGEventFlagControl;
    // SAFETY: takes a plain state id and only reads the current modifier state.
    let flags = unsafe { CGEventSourceFlagsState(COMBINED_SESSION_STATE) };

    flags & mask.bits() != 0
}

/// Logs whether macOS lets this process post key events and which app will receive them.
/// Without the permission the ⌘V is dropped silently, so this is the only trace of the cause.
fn log_paste_context() {
    // SAFETY: both functions take no arguments and only read the TCC state.
    let (trusted, can_post) = unsafe { (AXIsProcessTrusted(), CGPreflightPostEventAccess()) };
    let frontmost = objc2::rc::autoreleasepool(|_| {
        objc2_app_kit::NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|app| app.bundleIdentifier())
            .map(|id| id.to_string())
    });

    if !trusted || !can_post {
        log::warn!(
            "paste keystroke will be dropped: accessibility trusted={trusted}, post-event access={can_post}"
        );
    }
    log::info!("simulate paste: frontmost app {frontmost:?}");
}
