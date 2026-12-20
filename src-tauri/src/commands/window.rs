use tauri::AppHandle;

use crate::core::Result;
use crate::window;

pub use window::lifecycle::LifecycleSnapshot;
pub use window::preview::{ClipboardPreviewState, PreviewAnchorRect};

#[tauri::command]
pub async fn show_window(app: AppHandle, label: String) -> Result<()> {
    window::show_window(&app, &label)
}

#[tauri::command]
pub async fn hide_window(app: AppHandle, label: String) -> Result<()> {
    window::hide_window_on_request(&app, &label)
}

#[tauri::command]
pub async fn get_pending_shelf_open(webview: tauri::WebviewWindow) -> Option<u64> {
    if webview.label() != window::CLIPBOARD_WINDOW_LABEL {
        return None;
    }

    window::shelf_open::pending()
}

#[tauri::command]
pub async fn notify_shelf_view_ready(
    webview: tauri::WebviewWindow,
    opening_id: u64,
) -> Result<bool> {
    use tauri::Manager;

    if webview.label() != window::CLIPBOARD_WINDOW_LABEL {
        return Ok(false);
    }

    window::shelf_open::view_ready(webview.app_handle(), opening_id).await
}

/// The frontend WebView reports ready after its basic setup; the lifecycle manager moves the
/// window to `Ready`.
/// The frontend passes its own window label, nothing hard-coded.
#[tauri::command]
pub async fn notify_window_ready(app: AppHandle, label: String) {
    window::lifecycle::on_ready(&app, &label);
}

/// Marks whether the current window has an unsaved draft. An owner can set it again; the window
/// can be destroyed only when all owners cleared it.
#[tauri::command]
pub async fn set_window_dirty(app: AppHandle, label: String, owner: String, dirty: bool) {
    if label.is_empty() || owner.is_empty() {
        return;
    }

    window::lifecycle::set_dirty(&app, &label, &owner, dirty);
}

/// Takes a short keep-alive lease on the current window, so a native dialog or background action
/// in progress is not cut by the idle destroy.
#[tauri::command]
pub async fn acquire_window_keepalive(
    app: AppHandle,
    label: String,
    owner: String,
    reason: String,
    timeout_ms: Option<u64>,
) {
    if label.is_empty() || owner.is_empty() {
        return;
    }

    window::lifecycle::acquire_keepalive(&app, &label, &owner, &reason, timeout_ms);
}

/// Releases a keep-alive lease. No-op when there is none.
#[tauri::command]
pub async fn release_window_keepalive(app: AppHandle, label: String, owner: String) {
    if label.is_empty() || owner.is_empty() {
        return;
    }

    window::lifecycle::release_keepalive(&app, &label, &owner);
}

/// Lifecycle debug snapshot, for the Preferences diagnostics panel.
#[tauri::command]
pub async fn get_window_lifecycle_snapshot(app: AppHandle) -> Vec<LifecycleSnapshot> {
    window::lifecycle::snapshot(&app)
}

/// Opens Preferences on a given setting. Works also when Preferences was released for being idle
/// (it is rebuilt, then scrolls),
/// instead of the frontend's `show_window` + `emitTo` (the rebuild is async and loses the event).
#[tauri::command]
pub async fn open_preference_with_highlight(app: AppHandle, setting_id: String) -> Result<()> {
    window::open_preference_with_highlight(&app, setting_id)
}

/// Takes the highlight target kept while Preferences was being rebuilt; `null` when none.
#[tauri::command]
pub async fn take_pending_preference_highlight() -> Option<String> {
    window::take_pending_preference_highlight()
}

#[tauri::command]
pub async fn show_taskbar_icon(app: AppHandle, visible: bool) -> Result<()> {
    window::show_taskbar_icon(&app, visible)
}

/// Plays one soft trackpad tick when the pointer selects another card (macOS; no-op elsewhere).
#[tauri::command]
pub async fn haptic_tick(app: AppHandle) -> Result<()> {
    window::haptic_tick(&app)
}

#[tauri::command]
pub async fn set_clipboard_window_pinned(pinned: bool) {
    window::set_clipboard_window_pinned(pinned);
}

/// Pauses the shelf's auto-hide for a while, so native dialogs such as a file picker do not hide
/// it on blur.
#[tauri::command]
pub async fn set_clipboard_window_auto_hide_suspended(suspended: bool) {
    window::set_clipboard_window_auto_hide_suspended(suspended);
}

#[tauri::command]
pub async fn set_clipboard_window_editing(app: AppHandle, editing: bool) -> Result<()> {
    window::set_clipboard_window_editing(&app, editing)
}

#[tauri::command]
pub async fn show_clipboard_preview(
    app: AppHandle,
    item_id: String,
    anchor: PreviewAnchorRect,
) -> Result<Option<ClipboardPreviewState>> {
    window::preview::show_clipboard_preview(&app, item_id, anchor)
}

#[tauri::command]
pub async fn close_clipboard_preview(app: AppHandle) -> Result<()> {
    window::preview::close_clipboard_preview(&app)
}

/// Closes the text editor window (saved or cancelled) and gives the keyboard back to the shelf.
#[tauri::command]
pub async fn close_text_editor(app: AppHandle) -> Result<()> {
    window::text_editor::close(&app)
}

/// The current editor session, for the editor page's first render.
#[tauri::command]
pub async fn get_text_editor_session() -> Result<Option<window::text_editor::TextEditorSession>> {
    Ok(window::text_editor::current_session())
}

#[tauri::command]
pub async fn get_clipboard_preview_state() -> Result<Option<ClipboardPreviewState>> {
    window::preview::get_clipboard_preview_state()
}

/// Type-to-search: the frontend reports whether the search query is non-empty, so the
/// Windows keyboard hook can turn Space into a typed space instead of the preview key.
#[tauri::command]
pub async fn set_clipboard_search_typing(active: bool) {
    #[cfg(target_os = "windows")]
    crate::keyboard::set_search_typing(active);
    #[cfg(not(target_os = "windows"))]
    let _ = active;
}
