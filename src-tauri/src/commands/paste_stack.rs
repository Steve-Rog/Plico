//! Paste Stack commands: the panel and the shelf read and change the stack; the logic is in
//! [`crate::paste_stack`].

use tauri::AppHandle;

use crate::core::{AppError, Result};
use crate::paste_stack::{self, PasteStackStatus, PasteStackView, MAX_STACK_ITEMS};

/// The stack with its items, decorated like shelf cards, in paste order.
#[tauri::command]
pub async fn get_paste_stack(app: AppHandle) -> Result<PasteStackView> {
    paste_stack::view(&app).await
}

/// Whether a stack runs and how many items it holds, without loading them.
#[tauri::command]
pub fn get_paste_stack_status(app: AppHandle) -> PasteStackStatus {
    paste_stack::status(&app)
}

/// Starts a stack, or ends the running one.
#[tauri::command]
pub async fn toggle_paste_stack(app: AppHandle) -> Result<()> {
    paste_stack::toggle(&app)
}

/// Ends the stack and closes its panel.
#[tauri::command]
pub async fn close_paste_stack(app: AppHandle) -> Result<()> {
    paste_stack::stop(&app)
}

/// Adds history items in the order given, starting a stack when none runs; returns how many
/// were new.
#[tauri::command]
pub async fn add_to_paste_stack(app: AppHandle, ids: Vec<String>) -> Result<usize> {
    if ids.is_empty() || ids.len() > MAX_STACK_ITEMS {
        return Err(AppError::Other(anyhow::anyhow!(
            "between 1 and {MAX_STACK_ITEMS} items can be added at once"
        )));
    }
    if ids.iter().any(|id| id.trim().is_empty()) {
        return Err(AppError::Other(anyhow::anyhow!("empty item id")));
    }

    paste_stack::add(&app, &ids)
}

#[tauri::command]
pub async fn remove_from_paste_stack(app: AppHandle, id: String) -> Result<()> {
    paste_stack::remove(&app, &id);
    Ok(())
}

#[tauri::command]
pub async fn reverse_paste_stack(app: AppHandle) -> Result<()> {
    paste_stack::reverse(&app);
    Ok(())
}

/// Empties the stack and keeps it running.
#[tauri::command]
pub async fn clear_paste_stack(app: AppHandle) -> Result<()> {
    paste_stack::clear(&app);
    Ok(())
}
