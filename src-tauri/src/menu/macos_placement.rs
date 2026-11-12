//! Where the item context menu opens on macOS.
//!
//! muda pops the menu up with `popUpMenuPositioningItem:nil atLocation:`, which pins the menu's
//! top-left corner to the cursor. The shelf sits at the bottom of the screen, so a menu that does
//! not fit below the cursor was cut by the screen edge and scrolled. Like system context menus,
//! the menu now opens upwards when it does not fit: its bottom-left corner on the cursor.
//!
//! The menu's height comes from AppKit itself: a throwaway NSMenu with the same number of items
//! and separators reports its `size`. Every function here must run on the main thread.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, MainThreadMarker};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use tauri::menu::{Menu, MenuItemKind};
use tauri::{LogicalPosition, WebviewWindow, Wry};

/// Space kept between the menu and the bottom of the visible screen area.
const SCREEN_MARGIN: f64 = 6.0;

/// Height AppKit gives a menu with these entries (`true` = separator).
fn measure_menu_height(entries: &[bool]) -> Option<f64> {
    let menu_class = AnyClass::get(c"NSMenu")?;
    let item_class = AnyClass::get(c"NSMenuItem")?;

    // SAFETY: main thread; plain NSMenu / NSMenuItem construction and the `size` getter.
    unsafe {
        let menu: Option<Retained<AnyObject>> = msg_send![menu_class, new];
        let menu = menu?;
        let title = NSString::from_str("Menu item");

        for &is_separator in entries {
            let item: Option<Retained<AnyObject>> = if is_separator {
                msg_send![item_class, separatorItem]
            } else {
                let item: Option<Retained<AnyObject>> = msg_send![item_class, new];
                if let Some(item) = item.as_deref() {
                    let _: () = msg_send![item, setTitle: &*title];
                }
                item
            };
            let _: () = msg_send![&*menu, addItem: &*item?];
        }

        let size: NSSize = msg_send![&*menu, size];
        Some(size.height)
    }
}

/// The visible frame (without menu bar and Dock) of the screen under `point`.
fn visible_frame_at(point: NSPoint) -> Option<NSRect> {
    let class = AnyClass::get(c"NSScreen")?;

    // SAFETY: main thread; `+[NSScreen screens]`, `frame` and `visibleFrame` are plain getters.
    unsafe {
        let screens: Option<Retained<AnyObject>> = msg_send![class, screens];
        let screens = screens?;
        let count: usize = msg_send![&*screens, count];

        (0..count).find_map(|index| {
            let screen: Option<Retained<AnyObject>> = msg_send![&*screens, objectAtIndex: index];
            let screen = screen?;
            let frame: NSRect = msg_send![&*screen, frame];
            let contains = point.x >= frame.origin.x
                && point.x < frame.origin.x + frame.size.width
                && point.y >= frame.origin.y
                && point.y < frame.origin.y + frame.size.height;
            if !contains {
                return None;
            }

            let visible: NSRect = msg_send![&*screen, visibleFrame];
            Some(visible)
        })
    }
}

/// Top edge of the menu in screen coordinates (AppKit, y up) when it must open upwards, or
/// `None` when it fits below the cursor (the default placement).
fn upward_menu_top(cursor_y: f64, height: f64, visible: NSRect) -> Option<f64> {
    let floor = visible.origin.y + SCREEN_MARGIN;
    if cursor_y - height >= floor {
        return None;
    }

    let ceiling = visible.origin.y + visible.size.height;
    Some((cursor_y + height).min(ceiling))
}

/// Where to pop `menu` up in `window` (top-left of the menu, window coordinates), or `None` when
/// the default placement at the cursor already fits.
pub fn popup_position(window: &WebviewWindow, menu: &Menu<Wry>) -> Option<LogicalPosition<f64>> {
    // Off the main thread the AppKit calls below are not allowed: keep the default placement.
    MainThreadMarker::new()?;

    // The item menu's only predefined items are separators, which have no text.
    let entries: Vec<bool> = menu
        .items()
        .ok()?
        .iter()
        .map(|kind| match kind {
            MenuItemKind::Predefined(item) => item.text().map_or(true, |text| text.is_empty()),
            _ => false,
        })
        .collect();
    let height = measure_menu_height(&entries)?;

    let event_class = AnyClass::get(c"NSEvent")?;
    // SAFETY: main thread; `+[NSEvent mouseLocation]` returns the cursor in screen coordinates.
    let cursor: NSPoint = unsafe { msg_send![event_class, mouseLocation] };
    let visible = visible_frame_at(cursor)?;
    let top = upward_menu_top(cursor.y, height, visible)?;

    let ns_window = window.ns_window().ok()? as *mut AnyObject;
    if ns_window.is_null() {
        return None;
    }
    // SAFETY: main thread; Tauri's NSWindow pointer is valid while the window exists.
    let frame: NSRect = unsafe { msg_send![&*ns_window, frame] };

    Some(LogicalPosition::new(
        cursor.x - frame.origin.x,
        frame.origin.y + frame.size.height - top,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible() -> NSRect {
        NSRect::new(NSPoint::new(0.0, 80.0), NSSize::new(1728.0, 1000.0))
    }

    #[test]
    fn menu_that_fits_below_opens_at_the_cursor() {
        assert_eq!(upward_menu_top(600.0, 250.0, visible()), None);
    }

    #[test]
    fn menu_that_exactly_fits_below_opens_at_the_cursor() {
        assert_eq!(
            upward_menu_top(80.0 + SCREEN_MARGIN + 250.0, 250.0, visible()),
            None
        );
    }

    #[test]
    fn menu_near_the_bottom_opens_upwards() {
        assert_eq!(upward_menu_top(150.0, 250.0, visible()), Some(400.0));
    }

    #[test]
    fn upward_menu_never_goes_above_the_screen() {
        assert_eq!(upward_menu_top(1000.0, 1500.0, visible()), Some(1080.0));
    }
}
