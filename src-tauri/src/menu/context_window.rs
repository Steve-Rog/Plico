//! Windows custom context-menu window (webview).
//!
//! A `focusable: false` webview window replaces muda: muda's `TrackPopupMenu` must bring the
//! menu owner to the front, which takes focus away from the app the user was in (Explorer rename
//! box,
//! browser address bar IME, ...). This window never takes focus and sits invisibly on the desktop
//! like the shelf.
//!
//! - Created on demand on the first right click / submenu hover; a right click does `set_size +
//!   set_position + emit + show`.
//! - Outside click closes it: reuses the global mouse hook of [`crate::mouse`]; when the menu is
//!   visible and the pointer is outside it,
//!   it hides (no polling).
//! - Item click: the frontend emits `clipboard://menu-action` straight to the shelf, and the
//!   dispatch is
//!   the same as on macOS.

use std::sync::{LazyLock, Mutex};

use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, WebviewUrl,
    WebviewWindowBuilder,
};

use crate::commands::{
    ContextMenuItemPayload, ContextMenuShowPayload, ContextSubmenuGroupInput,
    ShowContextSubmenuInput,
};
use crate::core::sync::LockExt;
use crate::core::{AppError, Result};
use crate::settings::{Language, ShelfShortcuts};
use crate::window::{lifecycle, CLIPBOARD_WINDOW_LABEL};

use super::clipboard_item::{
    ClipboardItemMenuRequest, ClipboardMenuAction, MenuAnchor, ACTION_GROUPS,
};
use super::send_to::{self, SendRow};

pub const CONTEXT_MENU_WINDOW_LABEL: &str = "context-menu";
pub const CONTEXT_SUBMENU_WINDOW_LABEL: &str = "context-submenu";

/// Event the frontend listens to: the menu window renders it and calls `show`.
const CONTEXT_MENU_SHOW_EVENT: &str = "context-menu://show";
const CONTEXT_SUBMENU_SHOW_EVENT: &str = "context-submenu://show";

// Geometry constants (logical px): they must match the frontend `ContextMenu` CSS, or hit-testing
// and clipping go wrong. The frontend has the same tokens at the top of `ContextMenu/index.tsx`.
const MENU_WIDTH: u32 = 220;
const SUBMENU_WIDTH: u32 = 220;
/// "Send to": room for a device name with its offline suffix.
const SEND_SUBMENU_WIDTH: u32 = 300;
const ITEM_HEIGHT: u32 = 32;
/// Two lines of small text.
const HINT_HEIGHT: u32 = 48;
const SEPARATOR_HEIGHT: u32 = 9;
const MENU_PADDING_Y: u32 = 8; // 4 at the top and 4 at the bottom
const SURFACE_BORDER: u32 = 2;
/// From the row to the submenu: past the menu's own padding and border, 3 px stay between the two.
const SUBMENU_GAP: u32 = 8;
/// From the top of a menu window to its first row.
const FIRST_ROW_TOP: u32 = (MENU_PADDING_Y + SURFACE_BORDER) / 2;

static CONTEXT_BUILD_LOCK: Mutex<()> = Mutex::new(());
static CONTEXT_MENU_PAYLOAD: LazyLock<Mutex<Option<ContextMenuShowPayload>>> =
    LazyLock::new(|| Mutex::new(None));
static CONTEXT_SUBMENU_PAYLOAD: LazyLock<Mutex<Option<ShowContextSubmenuInput>>> =
    LazyLock::new(|| Mutex::new(None));

/// Sets up the Windows custom context-menu module in setup.
///
/// Menu windows are created on demand, so no hidden WebView loads at startup.
pub fn init(app: &AppHandle) {
    let _ = app;
}

/// Rebuilds the main context-menu window when needed.
pub fn build_context_menu_window(app: &AppHandle) -> Result<()> {
    build_menu_window(
        app,
        CONTEXT_MENU_WINDOW_LABEL,
        "index.html/#/context-menu",
        MENU_WIDTH,
        240,
    )?;

    Ok(())
}

/// Rebuilds the submenu window when needed.
pub fn build_context_submenu_window(app: &AppHandle) -> Result<()> {
    build_menu_window(
        app,
        CONTEXT_SUBMENU_WINDOW_LABEL,
        "index.html/#/context-submenu",
        SUBMENU_WIDTH,
        120,
    )
}

fn build_menu_window(
    app: &AppHandle,
    label: &str,
    url: &str,
    width: u32,
    height: u32,
) -> Result<()> {
    let _guard = CONTEXT_BUILD_LOCK.lock_or_recover();

    if app.get_webview_window(label).is_some() {
        return Ok(());
    }

    WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .inner_size(width as f64, height as f64)
        .decorations(false)
        .transparent(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .focusable(false)
        .visible(false)
        .skip_taskbar(true)
        .drag_and_drop(false)
        .build()
        .map_err(|err| AppError::Other(anyhow::anyhow!("build {label} window: {err}")))?;

    Ok(())
}

/// Shows the item context menu at the cursor: compute size + position → `set_size`
/// → `set_position` → emit the data → `show`.
pub(super) fn show_for_clipboard_item(
    app: &AppHandle,
    request: &ClipboardItemMenuRequest,
) -> Result<()> {
    let lang = crate::i18n::current_language(app);
    let shelf = super::shelf_shortcuts(app);
    let groups = build_groups(request, lang, &shelf);
    if groups.is_empty() {
        return Ok(());
    }

    let (width, height) = compute_size(&groups);
    let payload = ContextMenuShowPayload {
        item_id: request.item_id.clone(),
        is_favorite: request.is_favorite,
        is_pinned: request.is_pinned,
        groups,
        highlight_index: highlight_index(request),
    };
    set_context_menu_payload(Some(payload.clone()));

    hide_submenu(app);
    build_context_menu_window(app)?;

    let window = app
        .get_webview_window(CONTEXT_MENU_WINDOW_LABEL)
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("context-menu window missing")))?;

    let origin = match request.anchor {
        Some(anchor) => anchor_screen_point(app, anchor)?,
        None => window
            .cursor_position()
            .map_err(|err| AppError::Other(anyhow::anyhow!("cursor_position: {err}")))?,
    };
    let (x, y) = compute_position(&window, origin, width, height)?;

    window
        .set_size(LogicalSize::new(width as f64, height as f64))
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-menu set_size: {err}")))?;
    window
        .set_position(LogicalPosition::new(x as f64, y as f64))
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-menu set_position: {err}")))?;

    window
        .emit(CONTEXT_MENU_SHOW_EVENT, payload)
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-menu emit show: {err}")))?;
    // Before `show`: a `hide` racing in between then leaves the flag off (the old behaviour),
    // never on with no menu, which would swallow the shelf's arrows and Enter.
    crate::keyboard::set_context_menu_keys(true);
    if let Err(err) = window.show() {
        crate::keyboard::set_context_menu_keys(false);
        return Err(AppError::Other(anyhow::anyhow!("context-menu show: {err}")));
    }
    lifecycle::on_shown(app, CONTEXT_MENU_WINDOW_LABEL);

    Ok(())
}

/// Shows the submenu window next to the rectangle of a main menu item.
pub fn show_submenu(app: &AppHandle, input: ShowContextSubmenuInput) -> Result<()> {
    if input.groups.is_empty() {
        hide_submenu(app);

        return Ok(());
    }

    set_context_submenu_payload(Some(input.clone()));
    build_context_submenu_window(app)?;

    let root = app
        .get_webview_window(CONTEXT_MENU_WINDOW_LABEL)
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("context-menu window missing")))?;
    let submenu = app
        .get_webview_window(CONTEXT_SUBMENU_WINDOW_LABEL)
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("context-submenu window missing")))?;

    let (width, height) = compute_submenu_size(input.action, &input.groups);
    let (x, y) = compute_submenu_position(&root, &input.anchor, width, height)?;

    submenu
        .set_size(LogicalSize::new(width as f64, height as f64))
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-submenu set_size: {err}")))?;
    submenu
        .set_position(LogicalPosition::new(x as f64, y as f64))
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-submenu set_position: {err}")))?;

    submenu
        .emit(CONTEXT_SUBMENU_SHOW_EVENT, input)
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-submenu emit show: {err}")))?;
    submenu
        .show()
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-submenu show: {err}")))?;
    lifecycle::on_shown(app, CONTEXT_SUBMENU_WINDOW_LABEL);

    Ok(())
}

/// The row highlighted when the menu opens; see `ContextMenuShowPayload::highlight_index`.
fn highlight_index(request: &ClipboardItemMenuRequest) -> Option<usize> {
    if request.paste_as_only {
        let last = request.paste_formats.iter().position(|entry| entry.is_last);
        return Some(last.unwrap_or(0));
    }

    request.anchor.is_some().then_some(0)
}

fn build_groups(
    request: &ClipboardItemMenuRequest,
    lang: Language,
    shelf: &ShelfShortcuts,
) -> Vec<Vec<ContextMenuItemPayload>> {
    if request.paste_as_only {
        let rows = request
            .paste_formats
            .iter()
            .map(|entry| ContextMenuItemPayload {
                action: entry.action,
                label: entry.label.clone(),
                accelerator: None,
                groups: Vec::new(),
            })
            .collect::<Vec<_>>();
        return if rows.is_empty() {
            Vec::new()
        } else {
            vec![rows]
        };
    }

    let mut active = request.available_actions.to_vec();
    if !request.groups.is_empty() {
        active.push(ClipboardMenuAction::MoveToGroup);
    }

    ACTION_GROUPS
        .iter()
        .map(|group| {
            group
                .iter()
                .filter(|a| active.contains(a))
                .map(|a| ContextMenuItemPayload {
                    action: *a,
                    label: a
                        .label(
                            lang,
                            request.is_favorite,
                            request.is_pinned,
                            request.has_note,
                        )
                        .into(),
                    accelerator: a.accelerator(shelf),
                    groups: build_group_items(*a, request, lang),
                })
                .collect::<Vec<_>>()
        })
        .filter(|g| !g.is_empty())
        .collect()
}

/// Rows of a submenu row: the pinboards, the "paste as" formats, or the devices to send to.
fn build_group_items(
    action: ClipboardMenuAction,
    request: &ClipboardItemMenuRequest,
    lang: Language,
) -> Vec<ContextSubmenuGroupInput> {
    match action {
        ClipboardMenuAction::MoveToGroup => request
            .groups
            .iter()
            .map(|group| ContextSubmenuGroupInput {
                checked: request.current_group_ids.contains(&group.id),
                id: group.id.clone(),
                label: group.name.clone(),
                ..Default::default()
            })
            .collect(),
        ClipboardMenuAction::PasteAs => request
            .paste_formats
            .iter()
            .map(|entry| ContextSubmenuGroupInput {
                checked: entry.is_last,
                id: format!("{:?}", entry.action),
                label: entry.label.clone(),
                action: Some(entry.action),
                ..Default::default()
            })
            .collect(),
        ClipboardMenuAction::SendTo => request
            .send
            .as_ref()
            .map(|send| build_send_items(send_to::rows(send, lang)))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The window draws a separator as part of the row below it.
fn build_send_items(rows: Vec<SendRow>) -> Vec<ContextSubmenuGroupInput> {
    let mut items = Vec::with_capacity(rows.len());
    let mut separator_before = false;
    for row in rows {
        let item = match row {
            SendRow::Separator => {
                separator_before = true;
                continue;
            }
            SendRow::Hint(text) => ContextSubmenuGroupInput {
                id: "hint".to_owned(),
                label: text.to_owned(),
                disabled: true,
                hint: true,
                ..Default::default()
            },
            SendRow::NoDevices(text) => ContextSubmenuGroupInput {
                id: "noDevices".to_owned(),
                label: text.to_owned(),
                disabled: true,
                ..Default::default()
            },
            SendRow::Device {
                id,
                name,
                offline,
                enabled,
            } => ContextSubmenuGroupInput {
                id,
                label: name,
                detail: offline.map(str::to_owned),
                disabled: !enabled,
                ..Default::default()
            },
            SendRow::AddDevice(text) => ContextSubmenuGroupInput {
                id: "addDevice".to_owned(),
                label: text.to_owned(),
                action: Some(ClipboardMenuAction::AddDevice),
                ..Default::default()
            },
        };
        items.push(ContextSubmenuGroupInput {
            separator_before: std::mem::take(&mut separator_before),
            ..item
        });
    }
    items
}

fn compute_size(groups: &[Vec<ContextMenuItemPayload>]) -> (u32, u32) {
    let item_count: u32 = groups.iter().map(|g| g.len() as u32).sum();
    let separator_count = groups.len().saturating_sub(1) as u32;
    let root_height = compute_surface_height(item_count, separator_count);

    add_surface_border(MENU_WIDTH, root_height)
}

fn compute_submenu_size(
    action: ClipboardMenuAction,
    rows: &[ContextSubmenuGroupInput],
) -> (u32, u32) {
    let width = if action == ClipboardMenuAction::SendTo {
        SEND_SUBMENU_WIDTH
    } else {
        SUBMENU_WIDTH
    };
    let count = |matches: fn(&ContextSubmenuGroupInput) -> bool| {
        rows.iter().filter(|row| matches(row)).count() as u32
    };
    let hints = count(|row| row.hint);
    let items = compute_surface_height(count(|row| !row.hint), count(|row| row.separator_before));

    add_surface_border(width, items + hints * HINT_HEIGHT)
}

fn compute_surface_height(item_count: u32, separator_count: u32) -> u32 {
    MENU_PADDING_Y + item_count * ITEM_HEIGHT + separator_count * SEPARATOR_HEIGHT
}

fn add_surface_border(width: u32, height: u32) -> (u32, u32) {
    (width, height + SURFACE_BORDER)
}

/// A point of the clipboard window's viewport (logical) as a physical screen point, for a menu
/// opened from the keyboard at its card.
fn anchor_screen_point(app: &AppHandle, anchor: MenuAnchor) -> Result<PhysicalPosition<f64>> {
    let shelf = app
        .get_webview_window(CLIPBOARD_WINDOW_LABEL)
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("clipboard window missing")))?;
    let origin = shelf
        .inner_position()
        .map_err(|err| AppError::Other(anyhow::anyhow!("clipboard inner_position: {err}")))?;
    let scale = shelf
        .scale_factor()
        .map_err(|err| AppError::Other(anyhow::anyhow!("clipboard scale_factor: {err}")))?;

    Ok(PhysicalPosition::new(
        origin.x as f64 + anchor.x * scale,
        origin.y as f64 + anchor.y * scale,
    ))
}

/// Takes the monitor under `cursor` (physical) and clamps the menu rectangle inside it (that point
/// is the menu's top-left corner when possible, flipped to the other side past the right / bottom
/// edge). Returns logical coordinates.
fn compute_position(
    window: &tauri::WebviewWindow,
    cursor: PhysicalPosition<f64>,
    width: u32,
    height: u32,
) -> Result<(i32, i32)> {
    let scale = window
        .scale_factor()
        .map_err(|err| AppError::Other(anyhow::anyhow!("scale_factor: {err}")))?;
    let monitor = window
        .monitor_from_point(cursor.x, cursor.y)
        .map_err(|err| AppError::Other(anyhow::anyhow!("monitor_from_point: {err}")))?
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("no monitor under cursor")))?;

    let cx = (cursor.x / scale) as i32;
    let cy = (cursor.y / scale) as i32;
    let mon_x = (monitor.position().x as f64 / scale) as i32;
    let mon_y = (monitor.position().y as f64 / scale) as i32;
    let mon_w = (monitor.size().width as f64 / scale) as i32;
    let mon_h = (monitor.size().height as f64 / scale) as i32;

    let max_x = mon_x + mon_w - width as i32;
    let max_y = mon_y + mon_h - height as i32;

    // Past the right / bottom edge: flip to the left of / above the cursor, so the menu is not cut.
    let x = if cx > max_x { cx - width as i32 } else { cx }.clamp(mon_x, max_x.max(mon_x));
    let y = if cy > max_y { cy - height as i32 } else { cy }.clamp(mon_y, max_y.max(mon_y));

    Ok((x, y))
}

fn compute_submenu_position(
    root: &tauri::WebviewWindow,
    anchor: &crate::commands::ContextSubmenuAnchor,
    width: u32,
    height: u32,
) -> Result<(i32, i32)> {
    let scale = root
        .scale_factor()
        .map_err(|err| AppError::Other(anyhow::anyhow!("scale_factor: {err}")))?;
    let root_position = root
        .outer_position()
        .map_err(|err| AppError::Other(anyhow::anyhow!("context-menu outer_position: {err}")))?;
    let probe_x = root_position.x + ((anchor.left + anchor.width / 2.0) * scale) as i32;
    let probe_y = root_position.y + ((anchor.top + anchor.height / 2.0) * scale) as i32;
    let monitor = root
        .monitor_from_point(probe_x as f64, probe_y as f64)
        .map_err(|err| AppError::Other(anyhow::anyhow!("monitor_from_point: {err}")))?
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("no monitor under context menu")))?;

    let root_rect = LogicalRect {
        x: root_position.x as f64 / scale,
        y: root_position.y as f64 / scale,
        width: 0.0,
        height: 0.0,
    };
    let monitor_rect = LogicalRect {
        x: monitor.position().x as f64 / scale,
        y: monitor.position().y as f64 / scale,
        width: monitor.size().width as f64 / scale,
        height: monitor.size().height as f64 / scale,
    };

    Ok(compute_submenu_position_in_monitor(
        root_rect,
        LogicalRect {
            x: anchor.left,
            y: anchor.top,
            width: anchor.width,
            height: anchor.height,
        },
        monitor_rect,
        width,
        height,
    ))
}

#[derive(Debug, Clone, Copy)]
struct LogicalRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn compute_submenu_position_in_monitor(
    root: LogicalRect,
    anchor: LogicalRect,
    monitor: LogicalRect,
    width: u32,
    height: u32,
) -> (i32, i32) {
    let width = width as f64;
    let height = height as f64;
    let gap = SUBMENU_GAP as f64;
    let monitor_right = monitor.x + monitor.width;
    let monitor_bottom = monitor.y + monitor.height;
    let max_x = (monitor_right - width).max(monitor.x);
    let max_y = (monitor_bottom - height).max(monitor.y);

    let right_surface_x = root.x + anchor.x + anchor.width + gap;
    let left_surface_x = root.x + anchor.x - gap - width;
    let preferred_x = if right_surface_x + width <= monitor_right {
        right_surface_x
    } else {
        left_surface_x
    };
    // The first row of the submenu is level with the row it opens from.
    let y = root.y + anchor.y - FIRST_ROW_TOP as f64;

    (
        preferred_x.clamp(monitor.x, max_x) as i32,
        y.clamp(monitor.y, max_y) as i32,
    )
}

/// The payload of the latest main context-menu show request, for a rebuilt WebView's first render.
pub fn context_menu_payload() -> Option<ContextMenuShowPayload> {
    CONTEXT_MENU_PAYLOAD.lock_or_recover().clone()
}

/// The payload of the latest submenu show request, for a rebuilt WebView's first render.
pub fn context_submenu_payload() -> Option<ShowContextSubmenuInput> {
    CONTEXT_SUBMENU_PAYLOAD.lock_or_recover().clone()
}

/// Updates the main context-menu payload for the first render.
fn set_context_menu_payload(payload: Option<ContextMenuShowPayload>) {
    let mut guard = CONTEXT_MENU_PAYLOAD.lock_or_recover();
    *guard = payload;
}

/// Updates the submenu payload for the first render.
fn set_context_submenu_payload(payload: Option<ShowContextSubmenuInput>) {
    let mut guard = CONTEXT_SUBMENU_PAYLOAD.lock_or_recover();
    *guard = payload;
}

/// Hides the menu window. For outside triggers such as the mouse hook or the shelf hiding.
pub fn hide(app: &AppHandle) {
    crate::keyboard::set_context_menu_keys(false);
    set_context_menu_payload(None);
    set_context_submenu_payload(None);

    for label in [CONTEXT_SUBMENU_WINDOW_LABEL, CONTEXT_MENU_WINDOW_LABEL] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if let Err(err) = window.hide() {
            log::warn!("hide {label} window failed: {err}");
            continue;
        }
        lifecycle::on_hidden(app, label, "context-menu-hide");
    }
}

/// Hides the submenu window.
pub fn hide_submenu(app: &AppHandle) {
    set_context_submenu_payload(None);

    let Some(window) = app.get_webview_window(CONTEXT_SUBMENU_WINDOW_LABEL) else {
        return;
    };
    if let Err(err) = window.hide() {
        log::warn!("hide context-submenu window failed: {err}");
        return;
    }
    lifecycle::on_hidden(app, CONTEXT_SUBMENU_WINDOW_LABEL, "context-submenu-hide");
}

/// Whether the menu window is visible. Lets the mouse hook decide whether an outside click closes
/// it.
pub fn is_visible(app: &AppHandle) -> bool {
    [CONTEXT_MENU_WINDOW_LABEL, CONTEXT_SUBMENU_WINDOW_LABEL]
        .iter()
        .any(|label| {
            app.get_webview_window(label)
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false)
        })
}

/// Whether a physical point falls inside any menu window rectangle.
pub fn contains_physical_point(app: &AppHandle, x: i32, y: i32) -> bool {
    [CONTEXT_MENU_WINDOW_LABEL, CONTEXT_SUBMENU_WINDOW_LABEL]
        .iter()
        .any(|label| {
            let Some(window) = app.get_webview_window(label) else {
                return false;
            };
            if !window.is_visible().unwrap_or(false) {
                return false;
            }
            let Ok(position) = window.outer_position() else {
                return false;
            };
            let Ok(size) = window.outer_size() else {
                return false;
            };

            x >= position.x
                && x < position.x + size.width as i32
                && y >= position.y
                && y < position.y + size.height as i32
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::{SendDevice, SendHint, SendMenu};

    fn rect(x: f64, y: f64, width: f64, height: f64) -> LogicalRect {
        LogicalRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn compute_size_keeps_root_menu_single_column() {
        let groups = vec![
            vec![ContextMenuItemPayload {
                action: ClipboardMenuAction::Paste,
                label: "Paste".to_owned(),
                accelerator: None,
                groups: Vec::new(),
            }],
            vec![ContextMenuItemPayload {
                action: ClipboardMenuAction::MoveToGroup,
                label: "Move".to_owned(),
                accelerator: None,
                groups: vec![ContextSubmenuGroupInput {
                    id: "g1".to_owned(),
                    label: "Group".to_owned(),
                    ..Default::default()
                }],
            }],
        ];

        assert_eq!(
            compute_size(&groups),
            (
                MENU_WIDTH,
                MENU_PADDING_Y + ITEM_HEIGHT * 2 + SEPARATOR_HEIGHT + SURFACE_BORDER,
            )
        );
    }

    #[test]
    fn compute_submenu_position_prefers_right_side() {
        let position = compute_submenu_position_in_monitor(
            rect(100.0, 100.0, 0.0, 0.0),
            rect(8.0, 72.0, 220.0, 32.0),
            rect(0.0, 0.0, 800.0, 600.0),
            SUBMENU_WIDTH,
            120,
        );

        assert_eq!(position, (336, 167));
    }

    #[test]
    fn compute_submenu_position_flips_left_when_right_overflows() {
        let position = compute_submenu_position_in_monitor(
            rect(560.0, 100.0, 0.0, 0.0),
            rect(8.0, 72.0, 220.0, 32.0),
            rect(0.0, 0.0, 800.0, 600.0),
            SUBMENU_WIDTH,
            120,
        );

        assert_eq!(position, (340, 167));
    }

    #[test]
    fn a_wider_submenu_flips_left_without_covering_the_menu() {
        let anchor = rect(8.0, 72.0, 220.0, 32.0);
        let (x, _) = compute_submenu_position_in_monitor(
            rect(560.0, 100.0, 0.0, 0.0),
            anchor,
            rect(0.0, 0.0, 800.0, 600.0),
            SEND_SUBMENU_WIDTH,
            120,
        );

        assert_eq!(x + (SEND_SUBMENU_WIDTH + SUBMENU_GAP) as i32, 568);
    }

    #[test]
    fn compute_submenu_position_clamps_to_monitor_bottom() {
        let position = compute_submenu_position_in_monitor(
            rect(100.0, 520.0, 0.0, 0.0),
            rect(8.0, 72.0, 220.0, 32.0),
            rect(0.0, 0.0, 800.0, 600.0),
            SUBMENU_WIDTH,
            120,
        );

        assert_eq!(position, (336, 480));
    }

    #[test]
    fn compute_submenu_size_returns_visible_surface_window() {
        let rows = vec![ContextSubmenuGroupInput::default(); 2];

        assert_eq!(
            compute_submenu_size(ClipboardMenuAction::MoveToGroup, &rows),
            (
                SUBMENU_WIDTH,
                MENU_PADDING_Y + ITEM_HEIGHT * 2 + SURFACE_BORDER,
            )
        );
    }

    #[test]
    fn send_submenu_makes_room_for_its_hint_and_separator() {
        let send = SendMenu {
            hint: Some(SendHint::SensitiveOff),
            devices: vec![SendDevice::fixture("A", true)],
        };
        let rows = build_send_items(send_to::rows(&send, Language::ItIT));

        assert!(rows.iter().all(|row| row.disabled));
        assert!(rows[0].hint && !rows[0].separator_before && rows[1].separator_before);
        assert_eq!(
            compute_submenu_size(ClipboardMenuAction::SendTo, &rows),
            (
                SEND_SUBMENU_WIDTH,
                MENU_PADDING_Y + HINT_HEIGHT + SEPARATOR_HEIGHT + ITEM_HEIGHT + SURFACE_BORDER,
            )
        );
    }

    #[test]
    fn send_submenu_rows_keep_the_offline_suffix_apart_from_the_name() {
        let send = SendMenu {
            hint: None,
            devices: vec![SendDevice::fixture("A", false)],
        };
        let rows = build_send_items(send_to::rows(&send, Language::ItIT));

        assert_eq!(rows[0].label, "A");
        assert_eq!(rows[0].detail.as_deref(), Some("— non in linea"));
        assert!(!rows[0].disabled);
        assert_eq!(rows[1].action, Some(ClipboardMenuAction::AddDevice));
        assert!(rows[1].separator_before);
    }
}
