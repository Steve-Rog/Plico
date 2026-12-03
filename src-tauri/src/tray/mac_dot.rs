//! The orange update dot on macOS. Menu bar icons are templates the system tints in one color,
//! so the dot cannot be part of the icon: the icon gets a transparent hole
//! ([`super::badge::with_dot`] with no fill) and an image view showing the orange dot is laid
//! over the status item's image, exactly where the hole is.

use std::cell::RefCell;
use std::io::Cursor;

use anyhow::{anyhow, Context};
use objc2::rc::Retained;
use objc2::{define_class, msg_send, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSControl, NSImage, NSImageView, NSResponder, NSView, NSWindowOrderingMode};
use objc2_foundation::{NSData, NSObject, NSPoint};
use tauri::tray::TrayIcon;

use super::badge;
use crate::core::Result;

/// Side of the dot image, in pixels: the same as the largest template frame, so the dot lands on
/// the hole cut into it.
const DOT_IMAGE_SIDE: u32 = 64;

define_class!(
    /// An image view that lets every click through to the status item under it: a plain
    /// `NSImageView` takes the mouse, so a click on the dot would not open the tray menu.
    #[unsafe(super(NSImageView, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PlicoTrayDotView"]
    struct DotView;

    impl DotView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }
    }
);

thread_local! {
    /// The dot view on screen, main thread only.
    static DOT_VIEW: RefCell<Option<Retained<DotView>>> = const { RefCell::new(None) };
}

/// Lays the orange dot over the tray icon (`on`) or removes it. Call after the icon itself was
/// set, so the view matches the image the status item shows.
pub fn show(tray: &TrayIcon, on: bool) -> Result<()> {
    let png = if on { Some(dot_png()?) } else { None };
    tray.with_inner_tray_icon(move |inner| {
        let mtm = MainThreadMarker::new().ok_or_else(|| anyhow!("not on the main thread"))?;
        DOT_VIEW.with_borrow_mut(|current| {
            if let Some(view) = current.take() {
                view.removeFromSuperview();
            }
            let Some(png) = png else {
                return Ok(());
            };

            let item = inner
                .ns_status_item()
                .ok_or_else(|| anyhow!("no status item"))?;
            let button = item
                .button(mtm)
                .ok_or_else(|| anyhow!("status item has no button"))?;
            let cell = button.cell().ok_or_else(|| anyhow!("button has no cell"))?;
            let rect = cell.imageRectForBounds(button.bounds());

            let image = NSImage::initWithData(NSImage::alloc(), &NSData::from_vec(png))
                .ok_or_else(|| anyhow!("decode the dot image"))?;
            image.setSize(rect.size);
            // SAFETY: `initWithFrame:` is NSView's designated initializer and returns a retained,
            // initialized view of the allocated class.
            let view: Retained<DotView> =
                unsafe { msg_send![DotView::alloc(mtm), initWithFrame: rect] };
            view.setImage(Some(&image));
            // Under tray-icon's click-catching view; the dot ignores clicks itself as well.
            button.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
            *current = Some(view);
            Ok(())
        })
    })
    .context("run on the tray icon")?
    .map_err(|err: anyhow::Error| err.context("tray update dot").into())
}

/// A transparent square with the orange dot where [`badge::with_dot`] cuts the hole.
fn dot_png() -> Result<Vec<u8>> {
    let side = DOT_IMAGE_SIDE;
    let blank = vec![0u8; (side * side * 4) as usize];
    let rgba = badge::with_dot(&blank, side, Some(badge::CORAL_DEEP));
    let image = image::RgbaImage::from_raw(side, side, rgba).context("dot image buffer")?;
    let mut png = Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .context("encode the dot image")?;
    Ok(png.into_inner())
}
