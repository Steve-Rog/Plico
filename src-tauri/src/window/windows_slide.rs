//! Slide of the Windows bottom shelf: the window itself moves up from below the monitor's bottom
//! edge on open and back down on close, like the macOS slide. The page cannot slide on its own:
//! the acrylic belongs to the window (DWM) and would stay still.
//!
//! One `SetWindowPos` per composition frame (`DwmFlush`), with the position computed from the
//! elapsed time so a late frame does not slow the slide down. No slide when Windows animation
//! effects are off (Settings → Accessibility → Visual effects), when another monitor lies below
//! the shelf, for other shelf positions, or while the shelf has keyboard focus (a paste must not
//! reach a still visible shelf).

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{BOOL, HWND, RECT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, SetWindowPos, SystemParametersInfoW,
    SPI_GETCLIENTAREAANIMATION, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use super::slide::{CubicBezier, SlideState, CLOSE_CURVE, OPEN_CURVE};
use crate::core::Result;
use crate::settings::{SettingsStore, WindowPosition};

const OPEN_DURATION: Duration = Duration::from_millis(260);
const CLOSE_DURATION: Duration = Duration::from_millis(180);
/// `DwmFlush` returns at once when the monitor sleeps or composition is off; wait this long
/// instead so the slide never spins.
const FALLBACK_FRAME: Duration = Duration::from_millis(8);

static SHELF_SLIDE: SlideState = SlideState::new();
/// The shelf's outer top-left at rest, recorded by each show from hidden: a close puts the hidden
/// window back there, a reopen during the close slides back to it.
static RESTING: Mutex<Option<(i32, i32)>> = Mutex::new(None);

/// Whether the shelf is sliding away: for the user it is closing, though Windows still shows it.
pub fn is_hiding() -> bool {
    SHELF_SLIDE.is_hiding()
}

/// A vertical slide of the shelf window between its resting top and the monitor's bottom edge.
#[derive(Clone, Copy)]
pub struct Track {
    hwnd: isize,
    left: i32,
    rest_top: i32,
    below_top: i32,
}

fn hwnd_of(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|raw| HWND(raw.0 as isize))
}

fn outer_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: valid out pointer; a stale handle only makes the call fail.
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok()?;
    Some(rect)
}

fn lock_resting() -> std::sync::MutexGuard<'static, Option<(i32, i32)>> {
    RESTING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Windows "Animation effects" (`SPI_GETCLIENTAREAANIMATION`); on when it cannot be read.
fn animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    // SAFETY: the out parameter is a BOOL, as SPI_GETCLIENTAREAANIMATION expects.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut BOOL as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || enabled.as_bool()
}

fn shelf_is_bottom(app: &AppHandle) -> bool {
    app.try_state::<SettingsStore>()
        .map(|store| store.snapshot().clipboard.window.position)
        .is_some_and(|position| matches!(position, WindowPosition::Bottom))
}

/// Whether one of `others` (monitor rects) starts below `monitor` within one shelf height and
/// overlaps the shelf horizontally: the shelf parked below its monitor would show there.
fn monitor_below(others: &[RECT], monitor: &RECT, shelf: &RECT) -> bool {
    let height = shelf.bottom - shelf.top;
    others.iter().any(|other| {
        other.top >= monitor.bottom
            && other.top < monitor.bottom + height
            && other.left < shelf.right
            && other.right > shelf.left
    })
}

fn monitor_rects(app: &AppHandle) -> Vec<RECT> {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| RECT {
            left: monitor.position().x,
            top: monitor.position().y,
            right: monitor.position().x + monitor.size().width as i32,
            bottom: monitor.position().y + monitor.size().height as i32,
        })
        .collect()
}

/// The slide for the shelf now, or `None` when it should just appear / disappear.
/// `rest_top` is the window's current top unless a resting position is given.
///
/// Off the main thread (the show command runs on tokio) the layout's last `set_position` is only
/// queued; `window.hwnd()` is a getter that runs on the main thread after it, so the
/// `GetWindowRect` below sees the laid-out position.
fn track(app: &AppHandle, window: &WebviewWindow, rest: Option<(i32, i32)>) -> Option<Track> {
    if !shelf_is_bottom(app) || !animations_enabled() {
        return None;
    }

    let hwnd = hwnd_of(window)?;
    let rect = outer_rect(hwnd)?;

    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: valid window handle and a MONITORINFO with its size set.
    let found = unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info)
    };
    if !found.as_bool() || monitor_below(&monitor_rects(app), &info.rcMonitor, &rect) {
        return None;
    }

    let (left, rest_top) = rest.unwrap_or((rect.left, rect.top));
    Some(Track {
        hwnd: hwnd.0,
        left,
        rest_top,
        below_top: info.rcMonitor.bottom,
    })
}

/// Moves the window's outer top-left to (`left`, `top`) without resizing, reordering or
/// activating it. From the slide thread (`from_slide_thread`) the move is posted to the window's
/// thread and not waited for, so a busy main thread never stalls the slide; otherwise it is made
/// at once, which from another thread waits for the main thread to handle it (it never waits on
/// the caller, so this cannot deadlock).
fn move_to(hwnd: isize, left: i32, top: i32, from_slide_thread: bool) -> windows::core::Result<()> {
    let mut flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    if from_slide_thread {
        flags |= SWP_ASYNCWINDOWPOS;
    }
    // SAFETY: plain Win32 call; a stale handle only makes it fail.
    unsafe { SetWindowPos(HWND(hwnd), HWND(0), left, top, 0, 0, flags) }
}

/// [`move_to`] for a one-off move (not a slide frame), logging a failure.
fn move_logged(hwnd: isize, left: i32, top: i32, what: &str) {
    if let Err(err) = move_to(hwnd, left, top, false) {
        log::warn!("shelf slide: {what} failed: {err}");
    }
}

/// Moves the window from `from` to `to` (outer tops) over `duration` on `curve`, one step per
/// composition frame, on its own thread; stops as soon as a newer show or hide takes over, then
/// runs `done` if it reached the end.
fn animate(
    track: Track,
    from: i32,
    to: i32,
    duration: Duration,
    curve: CubicBezier,
    generation: u64,
    done: Option<Box<dyn FnOnce() + Send>>,
) {
    let spawned = std::thread::Builder::new()
        .name("shelf-slide".into())
        .spawn(move || {
            let start = Instant::now();
            loop {
                // A newer show or hide can take over right after this check: at most one stale
                // frame gets posted, and a show from hidden lays the window out again anyway.
                if !SHELF_SLIDE.is_current(generation) {
                    return;
                }

                let progress = start.elapsed().as_secs_f64() / duration.as_secs_f64();
                let top = from + (f64::from(to - from) * curve.ease(progress)).round() as i32;
                // A failed frame is not logged: the next one tries again.
                let _ = move_to(track.hwnd, track.left, top, true);
                if progress >= 1.0 {
                    break;
                }

                // SAFETY: no arguments; waits for the next composition pass.
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(FALLBACK_FRAME);
                }
            }

            if let Some(done) = done {
                done();
            }
        });

    if let Err(err) = spawned {
        log::warn!("shelf slide thread failed to start: {err}");
    }
}

/// Takes a show generation and, when the shelf slides, parks the hidden window below the monitor
/// (or keeps a closing one where it is) before it is shown. Returns the slide to play after
/// the show with [`play_open`].
pub fn prepare_open(
    app: &AppHandle,
    window: &WebviewWindow,
    turning_back: bool,
) -> Option<(Track, u64)> {
    let generation = SHELF_SLIDE.begin_show();

    let rest = if turning_back { *lock_resting() } else { None };
    let Some(track) = track(app, window, rest) else {
        // A shelf turning back without a slide (animations just turned off, a monitor plugged in
        // below...) would stay where the close left it: put it back on its resting position.
        if let (true, Some((left, top)), Some(hwnd)) = (turning_back, rest, hwnd_of(window)) {
            move_logged(hwnd.0, left, top, "return to rest");
        }
        return None;
    };

    if !turning_back {
        // Already on screen and not closing: nothing to slide in.
        if window.is_visible().unwrap_or(false) {
            return None;
        }
        *lock_resting() = Some((track.left, track.rest_top));
        move_logged(
            track.hwnd,
            track.left,
            track.below_top,
            "park below the screen",
        );
    }

    Some((track, generation))
}

/// Slides the shown shelf up to its resting top.
pub fn play_open(track: Track, generation: u64) {
    let Some(from) = outer_rect(HWND(track.hwnd)).map(|rect| rect.top) else {
        move_logged(track.hwnd, track.left, track.rest_top, "move to rest");
        return;
    };

    animate(
        track,
        from,
        track.rest_top,
        OPEN_DURATION,
        OPEN_CURVE,
        generation,
        None,
    );
}

/// Hides the shelf: slides it below the monitor first when it can, then hides it on the main
/// thread and puts it back on its resting position.
pub fn hide(app: &AppHandle, window: &WebviewWindow) -> Result<()> {
    // SAFETY: plain Win32 query.
    let focused = hwnd_of(window).is_some_and(|hwnd| unsafe { GetForegroundWindow() } == hwnd);
    let rest = *lock_resting();
    let track = if focused {
        None
    } else {
        track(app, window, rest)
    };

    let Some(track) = track else {
        SHELF_SLIDE.hide_now();
        window.hide().map_err(|e| anyhow::anyhow!(e))?;
        return Ok(());
    };

    let generation = SHELF_SLIDE.begin_hide();
    let from = outer_rect(HWND(track.hwnd))
        .map(|rect| rect.top)
        .unwrap_or(track.rest_top);
    let window = window.clone();
    let done = move || {
        let target = window.clone();
        let result = window.run_on_main_thread(move || {
            if SHELF_SLIDE.is_current(generation) {
                if let Err(err) = target.hide() {
                    log::warn!("hide the shelf after its slide failed: {err}");
                }
                move_logged(track.hwnd, track.left, track.rest_top, "return to rest");
            }
            SHELF_SLIDE.finish_hide(generation);
        });
        if let Err(err) = result {
            log::warn!("finish the shelf slide failed: {err}");
            SHELF_SLIDE.finish_hide(generation);
        }
    };

    animate(
        track,
        from,
        track.below_top,
        CLOSE_DURATION,
        CLOSE_CURVE,
        generation,
        Some(Box::new(done)),
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::RECT;

    use super::monitor_below;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    /// A 1920×1080 monitor at the origin, with a 349 px high shelf docked at its bottom.
    const MONITOR: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    const SHELF: RECT = RECT {
        left: 8,
        top: 723,
        right: 1912,
        bottom: 1072,
    };

    #[test]
    fn a_monitor_stacked_below_blocks_the_slide() {
        let below = rect(0, 1080, 1920, 2160);
        assert!(monitor_below(&[MONITOR, below], &MONITOR, &SHELF));
    }

    #[test]
    fn a_monitor_beside_or_diagonal_does_not() {
        let beside = rect(1920, 0, 5360, 1440);
        let diagonal = rect(1920, 1080, 3840, 2160);
        assert!(!monitor_below(
            &[MONITOR, beside, diagonal],
            &MONITOR,
            &SHELF
        ));
    }

    #[test]
    fn a_monitor_further_down_than_the_shelf_does_not() {
        let far = rect(0, 1080 + 400, 1920, 2560);
        assert!(!monitor_below(&[MONITOR, far], &MONITOR, &SHELF));
    }

    #[test]
    fn the_shelf_monitor_alone_does_not() {
        assert!(!monitor_below(&[MONITOR], &MONITOR, &SHELF));
    }
}
