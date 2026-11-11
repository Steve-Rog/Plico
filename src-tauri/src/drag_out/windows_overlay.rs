//! A small translucent window that follows the pointer while a card is dragged over the shelf
//! (Windows).
//!
//! The shell draws the drag image only if the window under the pointer cooperates, and the shelf's
//! own WebView2 drop target does not, so over the shelf the card would not be visible at all. This
//! window shows it there; outside the shelf the shell's own drag image takes over and this one is
//! hidden.
//!
//! It is owned by the tracker thread, which also pumps its (few) messages.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BLENDFUNCTION, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW,
    ShowWindow, TranslateMessage, UpdateLayeredWindow, MSG, PM_REMOVE, SW_HIDE, SW_SHOWNOACTIVATE,
    ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use super::tracker::GhostSource;

/// Distance of the card from the pointer, so it hangs below-right and the pointer stays visible.
const POINTER_GAP: i32 = 14;

pub struct GhostOverlay {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    /// What `dc` held before `bitmap`; selected back so the bitmap is free before it is deleted.
    previous: HGDIOBJ,
    size: SIZE,
    shown: bool,
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, message, wparam, lparam)
}

impl GhostOverlay {
    /// Builds the card image and the (hidden) window. Returns `None` when anything fails: the drag
    /// itself does not depend on it.
    pub fn new(source: &GhostSource) -> Option<Self> {
        // SAFETY: plain Win32 / GDI calls; every handle is owned by the returned value (or released
        // on the failure paths).
        unsafe {
            // Before any GDI allocation, so this early return leaks nothing.
            let instance = GetModuleHandleW(None).ok()?;
            let (bitmap, size) = super::windows_dragimage::render_card(source)?;

            let screen = GetDC(None);
            let dc = CreateCompatibleDC(screen);
            ReleaseDC(None, screen);
            if dc.is_invalid() {
                let _ = DeleteObject(bitmap);
                return None;
            }
            let previous = SelectObject(dc, bitmap);

            let class_name = w!("PlicoDragGhost");
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            // Registering twice returns 0 with ERROR_CLASS_ALREADY_EXISTS, which is fine.
            RegisterClassW(&class);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT,
                class_name,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                size.cx,
                size.cy,
                None,
                None,
                instance,
                None,
            );
            if hwnd.0 == 0 {
                SelectObject(dc, previous);
                let _ = DeleteDC(dc);
                let _ = DeleteObject(bitmap);
                return None;
            }

            Some(Self {
                hwnd,
                dc,
                bitmap,
                previous,
                size,
                shown: false,
            })
        }
    }

    /// Moves the card next to the pointer (screen px) or hides it.
    pub fn update(&mut self, pointer: (i32, i32), visible: bool) {
        // SAFETY: `hwnd`, `dc` and `bitmap` are valid for the life of `self`.
        unsafe {
            if !visible {
                if self.shown {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                    self.shown = false;
                }
                return;
            }

            let position = POINT {
                x: pointer.0 + POINTER_GAP,
                y: pointer.1 + POINTER_GAP,
            };
            let origin = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&position),
                Some(&self.size),
                self.dc,
                Some(&origin),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            if !self.shown {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.shown = true;
            }
        }
    }

    /// Handles the window's pending messages; call it regularly from the owning thread.
    pub fn pump(&self) {
        // SAFETY: standard message pump for a window created on this thread.
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

impl Drop for GhostOverlay {
    fn drop(&mut self) {
        // SAFETY: releases exactly what `new` created.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap);
        }
    }
}
