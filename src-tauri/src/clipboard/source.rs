//! Finds which app a clipboard change came from. Called in the clipboard event callback,
//! it returns a stable id (macOS bundle id / Windows exe absolute path), a display name and the
//! icon PNG bytes when available.
//!
//! It must run **synchronously** as soon as the callback fires: after an await the frontmost app
//! may already have changed.
//! Any failure (no frontmost app / our own copy / platform API error) returns `None` and never
//! blocks storing the item.
//!
//! Platform APIs: macOS `NSWorkspace.frontmostApplication`, Windows `GetForegroundWindow`
//! + `QueryFullProcessImageNameW`. Icons are extracted by `crate::clipboard::icon` on both.

use crate::db::models::Platform;

#[derive(Debug, Clone)]
pub struct FrontmostApp {
    /// Stable key. macOS = bundle id (e.g. `com.apple.Safari`), Windows = exe absolute path.
    pub id: String,
    /// Display name (localizedName, then FileDescription, then the exe stem).
    pub name: String,
    pub platform: Platform,
    /// App icon PNG bytes; `None` when extraction fails.
    pub icon_png: Option<Vec<u8>>,
}

/// Finds the current frontmost app. Failures are not errors, only trace logs (the callback is
/// frequent, so no noise).
pub fn detect_frontmost() -> Option<FrontmostApp> {
    #[cfg(target_os = "macos")]
    {
        macos::detect()
    }
    #[cfg(target_os = "windows")]
    {
        windows::detect()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{FrontmostApp, Platform};
    use crate::clipboard::icon;

    use std::path::PathBuf;

    use objc2::msg_send;
    use objc2::rc::{autoreleasepool, Retained};
    use objc2_app_kit::{NSRunningApplication, NSWorkspace};
    use objc2_foundation::{NSString, NSURL};

    pub(super) fn detect() -> Option<FrontmostApp> {
        autoreleasepool(|_| {
            let workspace = NSWorkspace::sharedWorkspace();
            let app = workspace.frontmostApplication()?;

            // Processes without a bundle id (command-line children, etc.) are not stored: their
            // key would not be stable.
            let id = app.bundleIdentifier().map(|s| s.to_string())?;
            let name = app
                .localizedName()
                .map(|s| s.to_string())
                .unwrap_or_else(|| id.clone());

            let icon_png =
                unsafe { bundle_path(&app) }.and_then(|path| icon::icon_png(&path, None));

            Some(FrontmostApp {
                id,
                name,
                platform: Platform::Macos,
                icon_png,
            })
        })
    }

    /// Gets the .app path through NSRunningApplication.bundleURL. objc2-app-kit does not generate
    /// this getter with the current features, so msg_send! it; the NSURL's path NSString → String.
    unsafe fn bundle_path(app: &NSRunningApplication) -> Option<PathBuf> {
        let url: Option<Retained<NSURL>> = msg_send![app, bundleURL];
        let url = url?;
        let path: Option<Retained<NSString>> = msg_send![&*url, path];
        Some(PathBuf::from(path?.to_string()))
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::{FrontmostApp, Platform};
    use crate::clipboard::icon;

    use std::path::Path;

    use winapi::shared::minwindef::{DWORD, FALSE};
    use winapi::shared::windef::HWND;
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::OpenProcess;
    use winapi::um::winbase::QueryFullProcessImageNameW;
    use winapi::um::winnt::PROCESS_QUERY_LIMITED_INFORMATION;
    use winapi::um::winuser::{GetForegroundWindow, GetWindowThreadProcessId};

    pub(super) fn detect() -> Option<FrontmostApp> {
        let exe_path = unsafe { foreground_exe_path() }?;
        // Our own writebacks are told apart by WritebackGuard's content_hash, so the app itself is
        // not filtered here, as on macOS: even when the source is Plico, the guard short-circuits
        // downstream.
        let name = Path::new(&exe_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&exe_path)
            .to_owned();
        let icon_png = icon::icon_png(Path::new(&exe_path), None);

        Some(FrontmostApp {
            id: exe_path,
            name,
            platform: Platform::Windows,
            icon_png,
        })
    }

    unsafe fn foreground_exe_path() -> Option<String> {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid: DWORD = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        // PROCESS_QUERY_LIMITED_INFORMATION is enough for QueryFullProcessImageNameW and needs no
        // administrator rights.
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if handle.is_null() {
            return None;
        }

        let mut buf = [0u16; 1024];
        let mut size: DWORD = buf.len() as DWORD;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(handle);

        if ok == 0 || size == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..size as usize]))
    }
}
