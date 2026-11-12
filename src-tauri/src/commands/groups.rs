//! Pinboard (custom group) commands: list, create, edit, order, delete, SVG icons, membership.

use std::path::Path;

use chrono::Utc;
use serde::Deserialize;
use tauri::{AppHandle, Emitter, State};

use crate::core::{AppError, Result};
use crate::db::models::ClipboardGroup;
use crate::db::DatabaseState;

/// Matches `TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED` in the frontend's `src/constants/events.ts`.
const CLIPBOARD_GROUPS_UPDATED_EVENT: &str = "clipboard-groups://updated";

const DEFAULT_CLIPBOARD_GROUP_ICON: &str = "i-lets-icons:folder";
const MAX_GROUP_NAME_CHARS: usize = 32;
const MAX_GROUP_ICON_BYTES: usize = 256 * 1024;

/// Input to create or update a custom pinboard.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardGroupInput {
    pub name: String,
    pub icon: String,
    /// Pinboard tab color `#RRGGBB`; empty or missing = neutral.
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub is_hidden: bool,
}

/// Input to save the pinboard order and which pinboards the shelf shows, in one go.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardGroupLayoutInput {
    pub order: Vec<String>,
    pub visible_ids: Vec<String>,
}

/// Normalizes a pinboard name before saving: trimmed, with a length limit.
fn normalize_group_name(name: &str) -> Result<String> {
    let normalized = name.trim();
    if normalized.is_empty() {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::PinboardNameEmpty).to_owned(),
        ));
    }

    if normalized.chars().count() > MAX_GROUP_NAME_CHARS {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::PinboardNameTooLong).to_owned(),
        ));
    }

    Ok(normalized.to_owned())
}

/// Normalizes a pinboard icon; empty falls back to the default preset, custom SVG gets basic checks.
fn normalize_group_icon(icon: &str) -> Result<String> {
    let normalized = icon.trim();
    if normalized.is_empty() {
        return Ok(DEFAULT_CLIPBOARD_GROUP_ICON.to_owned());
    }

    if normalized.len() > MAX_GROUP_ICON_BYTES {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgTooLarge).to_owned(),
        ));
    }

    if normalized.starts_with("<svg") {
        normalize_group_svg(normalized)?;
    }

    Ok(normalized.to_owned())
}

/// Accepts `#RRGGBB` (any case, stored lowercase); empty means no color.
fn normalize_group_color(color: Option<&str>) -> Result<Option<String>> {
    let Some(color) = color.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };

    let valid = color.len() == 7
        && color.starts_with('#')
        && color[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        return Err(AppError::Clipboard(format!(
            "invalid pinboard color: {color}"
        )));
    }

    Ok(Some(color.to_ascii_lowercase()))
}

/// Basic shape checks for a custom SVG icon.
fn normalize_group_svg(icon: &str) -> Result<()> {
    let normalized = icon.trim_start();
    if !normalized.starts_with("<svg") {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgInvalid).to_owned(),
        ));
    }

    let lower = normalized.to_ascii_lowercase();
    if lower.contains("<script") || lower.contains("<foreignobject") {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgUnsafe).to_owned(),
        ));
    }

    Ok(())
}

/// Broadcasts a pinboard change so open windows refresh their pinboard list.
fn emit_clipboard_groups_updated(app: &AppHandle) {
    if let Err(err) = app.emit(CLIPBOARD_GROUPS_UPDATED_EVENT, ()) {
        log::warn!("emit clipboard groups updated failed: {err}");
    }
}

/// Lists all pinboards (thin wrapper), for the frontend's tab bar.
/// Ordered by `sort_order` ascending, then by `created_at`.
#[tauri::command]
pub async fn list_clipboard_groups(db: State<'_, DatabaseState>) -> Result<Vec<ClipboardGroup>> {
    let pool = db.pool().await;
    crate::db::groups::list_groups(&pool).await
}

/// Creates a custom pinboard.
#[tauri::command]
pub async fn create_clipboard_group(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    input: ClipboardGroupInput,
) -> Result<ClipboardGroup> {
    let pool = db.pool().await;
    let name = normalize_group_name(&input.name)?;
    let icon = normalize_group_icon(&input.icon)?;
    let color = normalize_group_color(input.color.as_deref())?;
    let now = Utc::now();
    let group = ClipboardGroup {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        icon,
        color,
        is_hidden: input.is_hidden,
        sort_order: crate::db::groups::next_group_sort_order(&pool).await?,
        created_at: now,
        updated_at: now,
    };

    crate::db::groups::insert_group(&pool, &group).await?;
    emit_clipboard_groups_updated(&app);

    Ok(group)
}

/// Updates a custom pinboard's name, icon and visibility.
#[tauri::command]
pub async fn update_clipboard_group(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
    input: ClipboardGroupInput,
) -> Result<()> {
    let pool = db.pool().await;
    let name = normalize_group_name(&input.name)?;
    let icon = normalize_group_icon(&input.icon)?;
    let color = normalize_group_color(input.color.as_deref())?;

    crate::db::groups::update_group(&pool, &id, &name, &icon, color.as_deref(), input.is_hidden)
        .await?;
    emit_clipboard_groups_updated(&app);

    Ok(())
}

/// Updates the order and visibility of the custom pinboards in one go.
#[tauri::command]
pub async fn update_clipboard_groups_layout(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    input: ClipboardGroupLayoutInput,
) -> Result<()> {
    let pool = db.pool().await;

    crate::db::groups::update_group_layout(&pool, &input.order, &input.visible_ids).await?;
    emit_clipboard_groups_updated(&app);

    Ok(())
}

/// Deletes a custom pinboard.
#[tauri::command]
pub async fn delete_clipboard_group(
    app: AppHandle,
    db: State<'_, DatabaseState>,
    id: String,
) -> Result<()> {
    let pool = db.pool().await;

    crate::db::groups::delete_group(&pool, &id).await?;
    emit_clipboard_groups_updated(&app);

    Ok(())
}

/// Reads an SVG file the user picked in the Tauri dialog, to save it as a pinboard icon.
#[tauri::command]
pub async fn import_clipboard_group_svg(path: String) -> Result<String> {
    let path = Path::new(&path);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension != "svg" {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgPickFile).to_owned(),
        ));
    }

    let bytes = std::fs::read(path).map_err(|err| {
        AppError::Clipboard(format!(
            "{}: {err}",
            crate::i18n::text(crate::i18n::commands::Key::SvgReadFailed)
        ))
    })?;
    if bytes.len() > MAX_GROUP_ICON_BYTES {
        return Err(AppError::Clipboard(
            crate::i18n::text(crate::i18n::commands::Key::SvgTooLarge).to_owned(),
        ));
    }

    let icon = String::from_utf8(bytes).map_err(|_| {
        AppError::Clipboard(crate::i18n::text(crate::i18n::commands::Key::SvgNotUtf8).to_owned())
    })?;
    normalize_group_svg(&icon)?;

    Ok(icon)
}

/// Adds the item to a pinboard, or removes it if it is already there. Returns whether the item is
/// in the pinboard afterwards. An item can belong to several pinboards.
#[tauri::command]
pub async fn toggle_clipboard_item_group(
    db: State<'_, DatabaseState>,
    id: String,
    group_id: String,
) -> Result<bool> {
    let pool = db.pool().await;

    crate::db::groups::toggle_item_group(&pool, &id, &group_id).await
}
