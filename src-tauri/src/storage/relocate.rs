//! Moving the data folder: copy the content folders, switch the database and the stores to the
//! new place, then remove the old copy. A failed copy or database open switches back.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::Context;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::StorageUsage;
use crate::core::fs::copy_dir;
use crate::core::paths::{self, StorageLocation};
use crate::core::sync::LockExt;
use crate::core::Result;
use crate::db::DatabaseState;
use crate::settings::Settings;

const STORAGE_CONTENT_DIRS: [&str; 4] = ["db", "resources", "config", "state"];

/// Refreshed state after changing or resetting the data folder.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeStorageLocationResult {
    pub location: StorageLocation,
    pub storage_usage: StorageUsage,
}

/// Moves the data folder to `target` and switches the running app to it. Image edits and the
/// clipboard watcher are paused for the move; nothing changes when `target` is the current folder.
pub async fn change_location(
    app: AppHandle,
    db: &DatabaseState,
    target: PathBuf,
) -> Result<ChangeStorageLocationResult> {
    let current = paths::app_data_dir(&app)?;
    if current == target {
        return refreshed_result(&app).await;
    }

    reject_nested_storage_move(&current, &target)?;
    if target != paths::default_data_dir(&app)? {
        paths::validate_storage_target(&target)?;
    }

    let edits = crate::clipboard::image_edit::suspend(&app).await;
    let edit_files = crate::clipboard::image_edit::lock_files(&app).await;
    let _pause_guard = app
        .try_state::<crate::clipboard::WatcherPause>()
        .map(|watcher| watcher.pause_for_data_change());
    let switch_error = Arc::new(Mutex::new(None::<String>));
    let switch_error_for_task = switch_error.clone();
    let app_for_db = app.clone();
    let current_for_db = current.clone();
    let target_for_db = target.clone();

    db.close_and_replace(|| async move {
        let switch_result = async {
            let (from, to) = (current_for_db.clone(), target_for_db.clone());
            super::blocking(move || copy_storage_data(&from, &to)).await?;
            paths::set_app_data_dir(&app_for_db, target_for_db.clone())
        }
        .await;

        if let Err(err) = switch_result {
            *switch_error_for_task.lock_or_recover() = Some(err.to_string());
            paths::set_app_data_dir(&app_for_db, current_for_db.clone())?;
            return crate::db::init(&app_for_db).await;
        }

        match crate::db::init(&app_for_db).await {
            Ok(pool) => Ok(pool),
            Err(err) => {
                *switch_error_for_task.lock_or_recover() = Some(err.to_string());
                paths::set_app_data_dir(&app_for_db, current_for_db.clone())?;
                crate::db::init(&app_for_db).await
            }
        }
    })
    .await?;

    if let Some(message) = switch_error.lock_or_recover().take() {
        return Err(anyhow::anyhow!(message).into());
    }

    let settings = rebase_storage_states(&app).await?;
    let default = paths::default_data_dir(&app)?;
    super::blocking(move || remove_old_storage_data(&current, &default)).await?;
    drop(edit_files);
    drop(edits);
    crate::settings::emit_updated(&app, &settings);
    emit_clipboard_imported(&app);

    refreshed_result(&app).await
}

/// Location and usage of the data folder now in use.
async fn refreshed_result(app: &AppHandle) -> Result<ChangeStorageLocationResult> {
    Ok(ChangeStorageLocationResult {
        location: paths::storage_location(app)?,
        storage_usage: super::storage_usage(app).await?,
    })
}

fn reject_nested_storage_move(current: &Path, target: &Path) -> Result<()> {
    if target.starts_with(current) || current.starts_with(target) {
        return Err(anyhow::anyhow!(crate::i18n::text(
            crate::i18n::commands::Key::StorageDirsNested
        ))
        .into());
    }

    Ok(())
}

fn copy_storage_data(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("failed to create storage dir {dst:?}"))?;
    for name in STORAGE_CONTENT_DIRS {
        replace_path(&src.join(name), &dst.join(name))?;
    }
    paths::write_storage_identity(dst)?;
    Ok(())
}

/// The default folder keeps its `storage.json` (the pointer to the custom folder); a custom
/// folder goes entirely.
fn remove_old_storage_data(old: &Path, default: &Path) -> Result<()> {
    if old == default {
        return remove_bootstrap_storage_payload(old);
    }

    remove_custom_storage_root(old)
}

fn remove_custom_storage_root(old: &Path) -> Result<()> {
    if old.exists() {
        fs::remove_dir_all(old)
            .with_context(|| format!("failed to remove old data dir {old:?}"))?;
    }

    let Some(container) = old.parent() else {
        return Ok(());
    };
    let container_name = container.file_name().and_then(|name| name.to_str());
    if container_name != Some(paths::CUSTOM_DATA_DIR_NAME)
        && container_name != Some(paths::LEGACY_CUSTOM_DATA_DIR_NAME)
    {
        return Ok(());
    }

    match fs::remove_dir(container) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::DirectoryNotEmpty => Ok(()),
        Err(err) => {
            Err(anyhow::anyhow!("failed to remove old data container {container:?}: {err}").into())
        }
    }
}

fn remove_bootstrap_storage_payload(dir: &Path) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }

    for entry in
        fs::read_dir(dir).with_context(|| format!("failed to read old data dir {dir:?}"))?
    {
        let entry = entry.with_context(|| format!("failed to read entry under {dir:?}"))?;
        if entry.file_name() == "storage.json" {
            continue;
        }

        remove_path(&entry.path())?;
    }

    Ok(())
}

fn replace_path(src: &Path, dst: &Path) -> Result<()> {
    if dst.exists() {
        remove_path(dst)?;
    }

    if !src.exists() {
        return Ok(());
    }

    if src.is_dir() {
        copy_dir(src, dst)?;
        return Ok(());
    }

    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create parent dir {parent:?}"))?;
    }
    fs::copy(src, dst).with_context(|| format!("failed to copy {src:?} to {dst:?}"))?;
    Ok(())
}

fn remove_path(path: &Path) -> Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path).with_context(|| format!("failed to remove {path:?}"))?;
        return Ok(());
    }

    fs::remove_file(path).with_context(|| format!("failed to remove {path:?}"))?;
    Ok(())
}

async fn rebase_storage_states(app: &AppHandle) -> Result<Settings> {
    let settings = app.state::<crate::settings::SettingsStore>().rebase(app)?;
    app.state::<crate::window::WindowStateStore>().rebase(app)?;
    app.state::<crate::clipboard::ImageStore>().rebase(app)?;
    app.state::<crate::clipboard::AppIconStore>().rebase(app)?;
    app.state::<crate::clipboard::FileIconStore>().rebase(app)?;

    if let Some(registry) = app.try_state::<crate::clipboard::AppsRegistry>() {
        registry.load_from_db().await?;
    }

    Ok(settings)
}

fn emit_clipboard_imported(app: &AppHandle) {
    if let Err(err) = app.emit(
        crate::clipboard::CLIPBOARD_UPDATED_EVENT,
        serde_json::json!({ "imported": true }),
    ) {
        log::warn!("emit clipboard imported event failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn bootstrap_storage_cleanup_keeps_only_manifest() {
        let temp = tempdir().unwrap();
        fs::write(temp.path().join("storage.json"), "{}").unwrap();
        fs::write(temp.path().join(".ecopaste-storage.json"), "{}").unwrap();
        fs::create_dir_all(temp.path().join("db")).unwrap();
        fs::write(temp.path().join("db").join("clipboard.db"), b"db").unwrap();
        fs::create_dir_all(temp.path().join("resources")).unwrap();
        fs::write(temp.path().join("resources").join("image.png"), b"image").unwrap();

        remove_bootstrap_storage_payload(temp.path()).unwrap();

        assert!(temp.path().join("storage.json").exists());
        assert!(!temp.path().join(".ecopaste-storage.json").exists());
        assert!(!temp.path().join("db").exists());
        assert!(!temp.path().join("resources").exists());
    }

    #[test]
    fn remove_custom_storage_root_deletes_empty_container() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("PlicoData").join("dev");
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("config").join("settings.json"), "{}").unwrap();

        remove_custom_storage_root(&root).unwrap();

        assert!(!root.exists());
        assert!(!temp.path().join("PlicoData").exists());
    }

    #[test]
    fn remove_custom_storage_root_keeps_container_with_sibling_environment() {
        let temp = tempdir().unwrap();
        let container = temp.path().join("PlicoData");
        let root = container.join("dev");
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("config").join("settings.json"), "{}").unwrap();
        fs::create_dir_all(container.join("prod")).unwrap();

        remove_custom_storage_root(&root).unwrap();

        assert!(!root.exists());
        assert!(container.exists());
        assert!(container.join("prod").exists());
    }

    #[test]
    fn nested_moves_are_refused() {
        let base = Path::new("/data/Plico");

        assert!(reject_nested_storage_move(base, &base.join("inner")).is_err());
        assert!(reject_nested_storage_move(&base.join("inner"), base).is_err());
        assert!(reject_nested_storage_move(base, Path::new("/other/Plico")).is_ok());
    }

    #[test]
    fn copy_storage_data_copies_only_the_content_folders() {
        let temp = tempdir().unwrap();
        let src = temp.path().join("src");
        let dst = temp.path().join("dst");
        fs::create_dir_all(src.join("db")).unwrap();
        fs::write(src.join("db/clipboard.db"), b"db").unwrap();
        fs::create_dir_all(src.join("logs")).unwrap();
        fs::write(src.join("logs/app.log"), b"log").unwrap();
        fs::create_dir_all(dst.join("resources")).unwrap();
        fs::write(dst.join("resources/stale.png"), b"stale").unwrap();

        copy_storage_data(&src, &dst).unwrap();

        assert_eq!(fs::read(dst.join("db/clipboard.db")).unwrap(), b"db");
        assert!(!dst.join("logs").exists());
        assert!(!dst.join("resources").exists());
    }
}
