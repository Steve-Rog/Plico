//! Native slide of the macOS shelf: AppKit moves the NSPanel itself from below the bottom edge of
//! the screen, so the window server animates it and the page inside stays still.
//!
//! WebKit prepares the opening view with the panel transparent at its resting frame. Once it
//! has painted, AppKit starts the slide from below the screen.
//!
//! Every function here must run on the main thread.

use std::sync::Mutex;
use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, MessageReceiver};
use objc2::{msg_send, sel};
use objc2_app_kit::NSWindow;
use objc2_foundation::{NSPoint, NSRect};

/// Rise on open: soft deceleration, no overshoot.
const OPEN_DURATION: Duration = Duration::from_millis(320);
const OPEN_CURVE: [f32; 4] = [0.2, 0.8, 0.2, 1.0];

/// Descent on close: ease-in, faster than the rise. The panel orders out right after
/// (`CLIPBOARD_PANEL_HIDE_DELAY` in macos.rs).
pub const CLOSE_DURATION: Duration = Duration::from_millis(180);
const CLOSE_CURVE: [f32; 4] = [0.4, 0.0, 1.0, 1.0];

/// Below the screen the panel also needs room for its drop shadow.
const SHADOW_ROOM: f64 = 32.0;

/// Where the shelf rests when open, in AppKit screen coordinates. Kept from the last open, so a
/// close and a reopen during a slide know where to go back.
static RESTING_FRAME: Mutex<Option<[f64; 4]>> = Mutex::new(None);

/// How the shelf comes and goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Motion {
    /// Slides in from below the screen.
    Slide,
    /// Fades: the user asked for less motion, or another screen lies below.
    Fade,
}

fn store_resting_frame(frame: NSRect) {
    if let Ok(mut slot) = RESTING_FRAME.lock() {
        *slot = Some([
            frame.origin.x,
            frame.origin.y,
            frame.size.width,
            frame.size.height,
        ]);
    }
}

fn resting_frame() -> Option<NSRect> {
    let slot = RESTING_FRAME.lock().ok()?;
    let [x, y, width, height] = (*slot)?;

    Some(NSRect::new(
        NSPoint::new(x, y),
        objc2_foundation::NSSize::new(width, height),
    ))
}

/// The frame just below the bottom edge of the window's screen.
fn below_screen(window: &NSWindow, frame: NSRect) -> Option<NSRect> {
    // SAFETY: main thread; `screen` returns the window's NSScreen or nil, `frame` an NSRect.
    let screen_frame: NSRect = unsafe {
        let screen: Option<Retained<AnyObject>> = msg_send![window, screen];
        let screen = screen?;
        msg_send![&*screen, frame]
    };
    let y = screen_frame.origin.y - frame.size.height - SHADOW_ROOM;

    Some(NSRect::new(NSPoint::new(frame.origin.x, y), frame.size))
}

fn intersects(a: NSRect, b: NSRect) -> bool {
    a.origin.x < b.origin.x + b.size.width
        && b.origin.x < a.origin.x + a.size.width
        && a.origin.y < b.origin.y + b.size.height
        && b.origin.y < a.origin.y + a.size.height
}

/// Whether any screen covers `rect` (a monitor below the shelf's one).
fn any_screen_covers(rect: NSRect) -> bool {
    let Some(class) = AnyClass::get(c"NSScreen") else {
        return false;
    };

    // SAFETY: main thread; `+[NSScreen screens]` returns an NSArray of NSScreen.
    unsafe {
        let screens: Option<Retained<AnyObject>> = msg_send![class, screens];
        let Some(screens) = screens else {
            return false;
        };
        let count: usize = msg_send![&*screens, count];

        (0..count).any(|index| {
            let screen: Option<Retained<AnyObject>> = msg_send![&*screens, objectAtIndex: index];
            screen.is_some_and(|screen| {
                let frame: NSRect = msg_send![&*screen, frame];
                intersects(frame, rect)
            })
        })
    }
}

/// System setting: Accessibility > Display > Reduce motion.
fn reduce_motion() -> bool {
    let Some(class) = AnyClass::get(c"NSWorkspace") else {
        return false;
    };

    // SAFETY: main thread; both are plain getters of NSWorkspace.
    unsafe {
        let workspace: Option<Retained<AnyObject>> = msg_send![class, sharedWorkspace];
        workspace.is_some_and(|workspace| {
            let reduce: Bool = msg_send![&*workspace, accessibilityDisplayShouldReduceMotion];
            reduce.as_bool()
        })
    }
}

fn motion_for(below: Option<NSRect>) -> Motion {
    match below {
        Some(below) if !reduce_motion() && !any_screen_covers(below) => Motion::Slide,
        _ => Motion::Fade,
    }
}

/// Runs `change` on the window's animator inside an animation group with `duration` and the
/// cubic-bezier `curve`.
fn animate(
    window: &NSWindow,
    duration: Duration,
    curve: [f32; 4],
    change: impl FnOnce(&AnyObject),
) {
    let (Some(context_class), Some(timing_class)) = (
        AnyClass::get(c"NSAnimationContext"),
        AnyClass::get(c"CAMediaTimingFunction"),
    ) else {
        return;
    };

    // SAFETY: main thread. NSAnimationContext grouping and the window's `animator` proxy are the
    // documented way to animate a window frame / alpha; `functionWithControlPoints::::` takes four
    // floats and returns an autoreleased CAMediaTimingFunction.
    unsafe {
        let _: () = msg_send![context_class, beginGrouping];
        let context: Option<Retained<AnyObject>> = msg_send![context_class, currentContext];
        if let Some(context) = context.as_deref() {
            let _: () = msg_send![context, setDuration: duration.as_secs_f64()];
            let timing: *mut AnyObject = timing_class.send_message(
                sel!(functionWithControlPoints::::),
                (curve[0], curve[1], curve[2], curve[3]),
            );
            if !timing.is_null() {
                let _: () = msg_send![context, setTimingFunction: timing];
            }
        }

        let animator: Option<Retained<AnyObject>> = msg_send![window, animator];
        if let Some(animator) = animator.as_deref() {
            change(animator);
        }

        let _: () = msg_send![context_class, endGrouping];
    }
}

fn animate_to_frame(window: &NSWindow, frame: NSRect, duration: Duration, curve: [f32; 4]) {
    animate(window, duration, curve, |animator| {
        // SAFETY: main thread; `setFrame:display:` on the window animator.
        unsafe {
            let _: () = msg_send![animator, setFrame: frame, display: Bool::YES];
        }
    });
}

fn animate_to_alpha(window: &NSWindow, alpha: f64, duration: Duration, curve: [f32; 4]) {
    animate(window, duration, curve, |animator| {
        // SAFETY: main thread; `setAlphaValue:` on the window animator.
        unsafe {
            let _: () = msg_send![animator, setAlphaValue: alpha];
        }
    });
}

/// Keeps the shelf transparent at its resting size so WebKit can paint before the window moves.
/// A visible close can turn around from its current frame. If an earlier opening was cancelled
/// before it appeared, stage it at rest again to keep WebKit painting.
pub fn prepare_open(window: &NSWindow, turning_back: bool) -> bool {
    if turning_back && window.alphaValue() > 0.0 {
        return true;
    }

    window.setAlphaValue(0.0);
    if turning_back {
        if let Some(resting) = resting_frame() {
            window.setFrame_display(resting, false);
        }
    } else {
        store_resting_frame(window.frame());
    }

    false
}

/// Moves the shelf to the animation's start, gives it keys, and slides to its resting frame.
pub fn play_open(window: &NSWindow, turning_back: bool, make_key: impl FnOnce()) {
    let Some(resting) = resting_frame() else {
        window.setAlphaValue(1.0);
        make_key();
        return;
    };

    let below = below_screen(window, resting);
    match (motion_for(below), below) {
        (Motion::Slide, Some(below)) => {
            if !turning_back {
                window.setFrame_display(below, false);
            }
            window.setAlphaValue(1.0);
            make_key();
            animate_to_frame(window, resting, OPEN_DURATION, OPEN_CURVE);
        }
        _ => {
            window.setFrame_display(resting, true);
            make_key();
            animate_to_alpha(window, 1.0, OPEN_DURATION, OPEN_CURVE);
        }
    }
}

/// Slides (or fades) the shelf away; the caller orders it out after [`CLOSE_DURATION`].
pub fn play_close(window: &NSWindow) {
    let resting = resting_frame().unwrap_or_else(|| window.frame());
    let below = below_screen(window, resting);

    match (motion_for(below), below) {
        (Motion::Slide, Some(below)) => {
            animate_to_frame(window, below, CLOSE_DURATION, CLOSE_CURVE);
        }
        _ => animate_to_alpha(window, 0.0, CLOSE_DURATION, CLOSE_CURVE),
    }
}

/// After the order-out: back to the resting frame and fully opaque, so code that reads the
/// hidden window's geometry (window state, previews) sees its real place.
pub fn reset_after_close(window: &NSWindow) {
    if let Some(resting) = resting_frame() {
        window.setFrame_display(resting, false);
    }
    window.setAlphaValue(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSSize;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    #[test]
    fn rects_side_by_side_do_not_intersect() {
        let screen = rect(0.0, 0.0, 1728.0, 1117.0);
        let below = rect(8.0, -372.0, 1712.0, 340.0);

        assert!(!intersects(screen, below));
    }

    #[test]
    fn a_screen_below_intersects_the_parked_shelf() {
        let lower_screen = rect(0.0, -1080.0, 1920.0, 1080.0);
        let below = rect(8.0, -372.0, 1712.0, 340.0);

        assert!(intersects(lower_screen, below));
    }
}
