//! The Windows tray icon, following Microsoft's notification-area guidance: a transparent glyph
//! (no tile), the exact pixel size for the display scale (16 px at 100%, 20 at 125%, 24 at
//! 150%, 32 at 200% ...) and a variant per taskbar theme (cream ribbon on a dark taskbar,
//! graphite on a light one). The frames are built by `scripts/assets/build-tray-icons.ps1`.
//!
//! A watcher thread follows the taskbar theme and the display scale in the registry and swaps
//! the icon when either changes.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use anyhow::Context;
use tauri::image::Image;
use tauri::AppHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HANDLE, POINT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Registry::{
    RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY,
    REG_NOTIFY_CHANGE_LAST_SET,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON;

use crate::core::Result;

/// The Windows mode (light / dark) of the taskbar.
const PERSONALIZE_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
/// Display settings, the per-monitor scale included.
const DESKTOP_KEY: PCWSTR = w!(r"Control Panel\Desktop");

/// Tray frames per taskbar theme, smallest first: (pixel size, PNG bytes).
const DARK_FRAMES: &[(u32, &[u8])] = &[
    (16, include_bytes!("../../assets/tray/dark-16.png")),
    (20, include_bytes!("../../assets/tray/dark-20.png")),
    (24, include_bytes!("../../assets/tray/dark-24.png")),
    (32, include_bytes!("../../assets/tray/dark-32.png")),
    (40, include_bytes!("../../assets/tray/dark-40.png")),
    (48, include_bytes!("../../assets/tray/dark-48.png")),
    (64, include_bytes!("../../assets/tray/dark-64.png")),
];
const LIGHT_FRAMES: &[(u32, &[u8])] = &[
    (16, include_bytes!("../../assets/tray/light-16.png")),
    (20, include_bytes!("../../assets/tray/light-20.png")),
    (24, include_bytes!("../../assets/tray/light-24.png")),
    (32, include_bytes!("../../assets/tray/light-32.png")),
    (40, include_bytes!("../../assets/tray/light-40.png")),
    (48, include_bytes!("../../assets/tray/light-48.png")),
    (64, include_bytes!("../../assets/tray/light-64.png")),
];

/// The (pixel size, light taskbar, update dot) the tray shows now, packed as
/// `size << 2 | light << 1 | dot`; 0 before the first icon.
static SHOWN: AtomicU32 = AtomicU32::new(0);

/// True when the taskbar uses the light theme (`SystemUsesLightTheme`; the taskbar follows the
/// Windows mode, not the app mode). Dark when the value cannot be read, the Windows 11 default.
fn taskbar_is_light() -> bool {
    // SAFETY: PERSONALIZE_KEY is a static, NUL-terminated wide string literal.
    let path = unsafe { PERSONALIZE_KEY.to_string() }.unwrap_or_default();
    windows_registry::CURRENT_USER
        .open(path)
        .and_then(|key| key.get_u32("SystemUsesLightTheme"))
        .map(|value| value == 1)
        .unwrap_or(false)
}

/// Pixel size of a small icon on the primary monitor, where the tray lives: `SM_CXSMICON` at
/// that monitor's DPI (16 px at 96 DPI).
fn tray_icon_size() -> u32 {
    // SAFETY: plain Win32 queries with valid out pointers.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() {
            dpi_x = 96;
        }
        u32::try_from(GetSystemMetricsForDpi(SM_CXSMICON, dpi_x))
            .ok()
            .filter(|size| *size > 0)
            .unwrap_or(16)
    }
}

/// The frame to show at `size`: the exact size, else the next larger one (Windows only ever
/// scales it down), else the largest.
fn frame_for(frames: &'static [(u32, &'static [u8])], size: u32) -> &'static [u8] {
    frames
        .iter()
        .find(|(frame, _)| *frame >= size)
        .or_else(|| frames.last())
        .map(|(_, bytes)| *bytes)
        .unwrap_or_default()
}

fn icon_for(light: bool, size: u32, dot: bool) -> Result<Image<'static>> {
    let (frames, fill) = if light {
        (LIGHT_FRAMES, super::badge::CORAL_DEEP)
    } else {
        (DARK_FRAMES, super::badge::CORAL)
    };
    let icon = Image::from_bytes(frame_for(frames, size)).context("decode tray icon frame")?;
    Ok(super::with_update_badge(icon, dot, Some(fill)))
}

/// The packed [`SHOWN`] value for this icon.
fn state(light: bool, size: u32, dot: bool) -> u32 {
    size << 2 | u32::from(light) << 1 | u32::from(dot)
}

/// The icon for the current taskbar theme and display scale, with the update dot when `dot`.
pub fn current_icon(dot: bool) -> Result<Image<'static>> {
    let light = taskbar_is_light();
    let size = tray_icon_size();
    SHOWN.store(state(light, size, dot), Ordering::Relaxed);

    icon_for(light, size, dot)
}

/// Swaps the tray icon when the taskbar theme or the display scale changed since it was set.
/// The new state is remembered only once the icon is on screen, so a failed swap is retried on
/// the next change. Main thread only, like the update dot swap (see `super::BADGED`).
fn refresh(app: &AppHandle) {
    let light = taskbar_is_light();
    let size = tray_icon_size();
    let dot = super::BADGED.load(Ordering::Relaxed);
    let state = state(light, size, dot);
    if SHOWN.load(Ordering::Relaxed) == state {
        return;
    }

    let Some(tray) = app.tray_by_id(super::TRAY_ID) else {
        return;
    };
    let swapped = icon_for(light, size, dot).and_then(|icon| {
        tray.set_icon(Some(icon)).context("tray set_icon")?;
        Ok(())
    });
    match swapped {
        Ok(()) => {
            SHOWN.store(state, Ordering::Relaxed);
            log::info!(
                "tray icon: {} taskbar, {size} px",
                if light { "light" } else { "dark" }
            );
        }
        Err(err) => log::warn!("tray icon swap failed: {err:?}"),
    }
}

/// Runs [`refresh`] on the main thread.
fn schedule_refresh(app: &AppHandle) {
    let main_app = app.clone();
    if let Err(err) = app.run_on_main_thread(move || refresh(&main_app)) {
        log::warn!("tray icon: schedule refresh failed: {err}");
    }
}

/// A registry key watched for changes, with the event its notification signals.
struct Watched {
    key: HKEY,
    event: HANDLE,
    subtree: bool,
}

impl Watched {
    /// Opens an HKCU key for change notifications only, with its own auto-reset event.
    fn open(path: PCWSTR, subtree: bool) -> Option<Self> {
        let mut key = HKEY::default();
        // SAFETY: valid out pointer; the key lives as long as the watcher thread.
        let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, 0, KEY_NOTIFY, &mut key) };
        if opened.is_err() {
            return None;
        }

        // SAFETY: an unnamed auto-reset event, kept for the life of the thread.
        match unsafe { CreateEventW(None, false, false, None) } {
            Ok(event) => Some(Self {
                key,
                event,
                subtree,
            }),
            Err(err) => {
                log::warn!("tray icon: create event failed: {err}");
                // SAFETY: the key was opened above and is not used again.
                unsafe {
                    let _ = RegCloseKey(key);
                }
                None
            }
        }
    }

    /// Asks for one asynchronous notification; it has to be armed again after it fires.
    fn arm(&self) {
        // SAFETY: valid key and event handles.
        let armed = unsafe {
            RegNotifyChangeKeyValue(
                self.key,
                BOOL::from(self.subtree),
                REG_NOTIFY_CHANGE_LAST_SET,
                self.event,
                true,
            )
        };
        if let Err(err) = armed {
            log::warn!("tray icon: registry notification failed: {err}");
        }
    }
}

/// The display scale is written to the registry before Windows applies it, so after a change
/// under `Control Panel\Desktop` the icon is checked again once this has passed.
const SCALE_SETTLE: Duration = Duration::from_millis(500);

/// Starts a thread that waits for registry changes to the Windows theme
/// (`Themes\Personalize`) and the display scale (`Control Panel\Desktop`, per-monitor settings
/// included) and refreshes the tray icon after each one. It runs for the life of the app, so
/// its keys and events are released with the process.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("tray-theme".into())
        .spawn(move || {
            let watched: Vec<Watched> = [(PERSONALIZE_KEY, false), (DESKTOP_KEY, true)]
                .into_iter()
                .filter_map(|(path, subtree)| {
                    let opened = Watched::open(path, subtree);
                    if opened.is_none() {
                        log::warn!("tray icon: cannot watch a registry key, it will not follow it");
                    }
                    opened
                })
                .collect();
            if watched.is_empty() {
                return;
            }

            for key in &watched {
                key.arm();
            }
            // A change between the first icon and arming the keys would otherwise be missed.
            schedule_refresh(&app);

            let events: Vec<HANDLE> = watched.iter().map(|key| key.event).collect();
            loop {
                // SAFETY: valid event handles.
                let fired = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
                let index = fired.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                let Some(key) = watched.get(index) else {
                    log::warn!(
                        "tray icon: wait failed ({fired:?}, {:?}), no longer following changes",
                        windows::core::Error::from_win32()
                    );
                    return;
                };

                key.arm();
                schedule_refresh(&app);
                if key.subtree {
                    std::thread::sleep(SCALE_SETTLE);
                    schedule_refresh(&app);
                }
            }
        });

    if let Err(err) = spawned {
        log::warn!("tray icon: theme watcher thread failed to start: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::{frame_for, DARK_FRAMES, LIGHT_FRAMES};

    #[test]
    fn exact_size_is_picked() {
        for (size, bytes) in DARK_FRAMES {
            assert_eq!(frame_for(DARK_FRAMES, *size), *bytes);
        }
    }

    #[test]
    fn missing_size_takes_the_next_larger_frame() {
        assert_eq!(frame_for(DARK_FRAMES, 18), DARK_FRAMES[1].1);
        assert_eq!(frame_for(LIGHT_FRAMES, 30), LIGHT_FRAMES[3].1);
    }

    #[test]
    fn larger_than_all_frames_takes_the_largest() {
        assert_eq!(frame_for(DARK_FRAMES, 96), DARK_FRAMES[6].1);
    }

    #[test]
    fn every_frame_decodes_at_its_size() {
        for (size, bytes) in DARK_FRAMES.iter().chain(LIGHT_FRAMES) {
            let image = tauri::image::Image::from_bytes(bytes).unwrap();
            assert_eq!((image.width(), image.height()), (*size, *size));
        }
    }
}
