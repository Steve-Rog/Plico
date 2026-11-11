use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::core::Result;
use crate::settings::WindowPosition;

/// Shelf height in logical pixels (cards ~ 220px + header/search/footer).
pub const SHELF_HEIGHT_LOGICAL: f64 = 340.0;
/// Gap between the shelf and the work-area edges, in logical pixels.
pub const SHELF_MARGIN_LOGICAL: f64 = 8.0;

struct MonitorInfo {
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    /// Monitor area minus taskbar / app bars.
    work_position: PhysicalPosition<i32>,
    work_size: PhysicalSize<u32>,
    scale: f64,
}

fn monitor_from_cursor(
    window: &WebviewWindow,
) -> Result<Option<(MonitorInfo, PhysicalPosition<f64>)>> {
    let cursor = window.cursor_position().map_err(|e| anyhow::anyhow!(e))?;
    let scale = window.scale_factor().map_err(|e| anyhow::anyhow!(e))?;

    let logical = cursor.to_logical::<f64>(scale);

    let monitor = window
        .monitor_from_point(logical.x, logical.y)
        .map_err(|e| anyhow::anyhow!(e))?;

    let Some(monitor) = monitor else {
        return Ok(None);
    };

    let work = monitor.work_area();
    Ok(Some((
        MonitorInfo {
            position: *monitor.position(),
            size: *monitor.size(),
            work_position: work.position,
            work_size: work.size,
            scale: monitor.scale_factor(),
        },
        cursor,
    )))
}

pub fn position_window(window: &WebviewWindow, position: WindowPosition) -> Result<()> {
    let Some((monitor, cursor)) = monitor_from_cursor(window)? else {
        return Ok(());
    };

    match position {
        WindowPosition::Remember => {}
        WindowPosition::FollowCursor => apply_follow(window, &monitor, &cursor)?,
        WindowPosition::Center => apply_center(window, &monitor)?,
        WindowPosition::Bottom => apply_bottom(window, &monitor)?,
    }

    Ok(())
}

/// Docks the window to the bottom of the cursor monitor's work area, spanning its full width.
/// Uses the target monitor's own scale factor so mixed-DPI setups get the right size.
fn apply_bottom(window: &WebviewWindow, monitor: &MonitorInfo) -> Result<()> {
    let margin = (SHELF_MARGIN_LOGICAL * monitor.scale).round() as i32;
    let height = (SHELF_HEIGHT_LOGICAL * monitor.scale).round() as i32;
    let width = (monitor.work_size.width as i32 - margin * 2).max(360);
    let x = monitor.work_position.x + margin;
    let y = monitor.work_position.y + monitor.work_size.height as i32 - height - margin;

    // The config's minHeight (600) is meant for the vertical list; the shelf is shorter.
    window
        .set_min_size(None::<tauri::Size>)
        .map_err(|e| anyhow::anyhow!(e))?;
    // Move first so the resize happens on the target monitor (avoids a DPI-change rescale).
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|e| anyhow::anyhow!(e))?;
    window
        .set_size(PhysicalSize::new(width as u32, height as u32))
        .map_err(|e| anyhow::anyhow!(e))?;
    // `set_position` moves the outer frame, which on Windows includes invisible resize
    // borders; shift by the frame offset so the visible client area lands exactly at (x, y).
    let outer = window.outer_position().map_err(|e| anyhow::anyhow!(e))?;
    let inner = window.inner_position().map_err(|e| anyhow::anyhow!(e))?;
    window
        .set_position(PhysicalPosition::new(
            x - (inner.x - outer.x),
            y - (inner.y - outer.y),
        ))
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

fn apply_follow(
    window: &WebviewWindow,
    monitor: &MonitorInfo,
    cursor: &PhysicalPosition<f64>,
) -> Result<()> {
    let win_size = window.inner_size().map_err(|e| anyhow::anyhow!(e))?;
    let mon_x = monitor.position.x as f64;
    let mon_y = monitor.position.y as f64;
    let mon_w = monitor.size.width as f64;
    let mon_h = monitor.size.height as f64;

    let x = cursor.x.min(mon_x + mon_w - win_size.width as f64);
    let y = cursor.y.min(mon_y + mon_h - win_size.height as f64);

    window
        .set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}

/// Centers the window on the monitor under the cursor.
/// Fallback when the saved position is no longer valid (monitor unplugged).
pub(super) fn center_on_cursor_monitor(window: &WebviewWindow) -> Result<()> {
    let Some((monitor, _)) = monitor_from_cursor(window)? else {
        return Ok(());
    };
    apply_center(window, &monitor)
}

fn apply_center(window: &WebviewWindow, monitor: &MonitorInfo) -> Result<()> {
    let win_size = window.inner_size().map_err(|e| anyhow::anyhow!(e))?;
    let mon_x = monitor.position.x as f64;
    let mon_y = monitor.position.y as f64;
    let mon_w = monitor.size.width as f64;
    let mon_h = monitor.size.height as f64;

    let x = mon_x + (mon_w - win_size.width as f64) / 2.0;
    let y = mon_y + (mon_h - win_size.height as f64) / 2.0;

    window
        .set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))
        .map_err(|e| anyhow::anyhow!(e))?;
    Ok(())
}
