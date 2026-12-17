//! Finds which app a clipboard change came from. Called in the clipboard event callback,
//! it returns a stable id (macOS bundle id / Windows exe absolute path). On macOS the display name
//! and the icon PNG bytes come with it; on Windows they are slow to get and are read later, by
//! `AppsRegistry::source_app`.
//!
//! It must run **synchronously** as soon as the callback fires: after an await the frontmost app
//! may already have changed.
//! Any failure (no frontmost app / our own copy / platform API error) returns `None` and never
//! blocks storing the item.
//!
//! Platform APIs: macOS `NSWorkspace.frontmostApplication`, Windows `GetForegroundWindow` and
//! `crate::clipboard::app_identity`.

use crate::db::models::Platform;

#[derive(Debug, Clone)]
pub struct FrontmostApp {
    /// Stable key. macOS = bundle id (e.g. `com.apple.Safari`), Windows = exe absolute path.
    pub id: String,
    /// The app that hosts the window, when it is not the app itself (Windows UWP apps). An
    /// exclusion or a pinboard rule made for the host applies too.
    pub host_id: Option<String>,
    pub platform: Platform,
    /// Display name (localizedName, else the bundle id).
    #[cfg(target_os = "macos")]
    pub name: String,
    /// App icon PNG bytes; `None` when extraction fails.
    #[cfg(target_os = "macos")]
    pub icon_png: Option<Vec<u8>>,
    /// Application User Model ID of a packaged app, for its name and icon.
    #[cfg(target_os = "windows")]
    pub aumid: Option<String>,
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
                host_id: None,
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
    use crate::clipboard::app_identity;

    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    pub(super) fn detect() -> Option<FrontmostApp> {
        // Our own writebacks are told apart by WritebackGuard's content_hash, so the app itself is
        // not filtered here, as on macOS: even when the source is Plico, the guard short-circuits
        // downstream.
        // SAFETY: no arguments; a null window is handled by `from_window`.
        let app = app_identity::from_window(unsafe { GetForegroundWindow() })?;

        Some(FrontmostApp {
            id: app.id,
            host_id: app.host_id,
            platform: Platform::Windows,
            aumid: app.aumid,
        })
    }
}
