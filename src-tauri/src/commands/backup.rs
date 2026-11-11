//! Backup commands: export `.plicobak`, recognize received backup files, import.

use std::path::PathBuf;

use serde::Deserialize;
use tauri::AppHandle;

use crate::backup::{
    BackupContainerMode, BackupReceiveSource, BackupReceivedPayload, ExportHistoryBackupOptions,
    ExportHistoryBackupResult, ImportHistoryBackupInput, ImportHistoryBackupOptions,
    ImportHistoryBackupResult,
};
use crate::core::Result;
use crate::db::DatabaseState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectHistoryBackupInput {
    pub path: String,
    #[serde(default)]
    pub source: Option<BackupReceiveSourceInput>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackupReceiveSourceInput {
    DragDrop,
    OpenFile,
}

impl From<BackupReceiveSourceInput> for BackupReceiveSource {
    fn from(value: BackupReceiveSourceInput) -> Self {
        match value {
            BackupReceiveSourceInput::DragDrop => BackupReceiveSource::DragDrop,
            BackupReceiveSourceInput::OpenFile => BackupReceiveSource::OpenFile,
        }
    }
}

/// Exports the current history as a `.plicobak` backup.
#[tauri::command]
pub async fn export_history_backup(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    target_path: String,
    options: ExportHistoryBackupOptions,
) -> Result<ExportHistoryBackupResult> {
    let pool = db.pool().await;
    crate::backup::export_history_backup(&app, &pool, target_path, options).await
}

/// Recognizes a backup file and tells the Preferences window; does not decrypt or import.
#[tauri::command]
pub async fn inspect_history_backup(
    app: AppHandle,
    input: InspectHistoryBackupInput,
) -> Result<BackupContainerMode> {
    let path = PathBuf::from(input.path);
    let mode = crate::backup::inspect_backup_file(&path)?;
    let source = input
        .source
        .map(BackupReceiveSource::from)
        .unwrap_or(BackupReceiveSource::DragDrop);

    crate::backup::emit_received_backup(&app, path, source)?;

    Ok(mode)
}

/// Takes the backup-received event kept while the Preferences window was being rebuilt. When a
/// backup is opened after that window was released for being idle, the event cannot reach a
/// frontend that is not mounted yet, so the rebuilt frontend asks for it. `null` when none.
#[tauri::command]
pub async fn take_pending_backup() -> Option<BackupReceivedPayload> {
    crate::backup::take_pending_backup()
}

/// Imports a `.plicobak` (or `.ecopastebak`) backup; a merge writes at once, an overwrite swaps
/// the current data in place.
#[tauri::command]
pub async fn import_history_backup(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    input: ImportHistoryBackupInput,
    options: ImportHistoryBackupOptions,
) -> Result<ImportHistoryBackupResult> {
    crate::backup::import_history_backup(&app, &db, input, options).await
}
