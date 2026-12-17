use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::core::Result;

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

fn monitor_from_cursor(window: &WebviewWindow) -> Result<Option<MonitorInfo>> {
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
    Ok(Some(MonitorInfo {
        position: *monitor.position(),
        size: *monitor.size(),
        work_position: work.position,
        work_size: work.size,
        scale: monitor.scale_factor(),
    }))
}

/// Docks the shelf to the bottom of the cursor monitor's work area, spanning its full width.
/// Uses the target monitor's own scale factor so mixed-DPI setups get the right size.
pub(super) fn dock_shelf(window: &WebviewWindow) -> Result<()> {
    let Some(monitor) = monitor_from_cursor(window)? else {
        return Ok(());
    };

    let margin = (SHELF_MARGIN_LOGICAL * monitor.scale).round() as i32;
    let height = (SHELF_HEIGHT_LOGICAL * monitor.scale).round() as i32;
    let width = (monitor.work_size.width as i32 - margin * 2).max(360);
    let x = monitor.work_position.x + margin;
    let y = monitor.work_position.y + monitor.work_size.height as i32 - height - margin;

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

/// Centers the window on the monitor under the cursor: the onboarding window, and any window
/// whose saved position is no longer valid (monitor unplugged).
pub(super) fn center_on_cursor_monitor(window: &WebviewWindow) -> Result<()> {
    let Some(monitor) = monitor_from_cursor(window)? else {
        return Ok(());
    };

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
