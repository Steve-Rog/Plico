//! One-time import of the data the app stored under its previous name (EcoPaste,
//! identifier `com.ayangweb.eco-paste`) into the Plico data dir.
//!
//! The data dir is derived from the bundle identifier, so after the rename Plico starts in an
//! empty folder. On first launch the old `<env>` folder is copied next to the new one: the
//! database through `VACUUM INTO` (a consistent snapshot even while EcoPaste is still running),
//! everything else file by file. The copy is built in a staging folder and renamed into place
//! at the end, so a failure or a crash never leaves a half-filled Plico folder and the next
//! launch tries again. The old folder is only read.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};
use tauri::{AppHandle, Manager};

use crate::core::paths::{env_dir, rebase_storage_manifest, STORAGE_MANIFEST_FILENAME};
use crate::core::{AppError, Result};
use crate::i18n::commands::Key as CommandKey;
use crate::settings::Language;

/// Bundle identifier of the app before the rename; its data dir sits next to ours.
pub const LEGACY_IDENTIFIER: &str = "com.ayangweb.eco-paste";
/// Product name before the rename, used by the old launch-at-login entry.
pub const LEGACY_APP_NAME: &str = "EcoPaste";

const DB_DIR: &str = "db";
const DB_FILENAME: &str = "clipboard.db";

#[derive(Debug, PartialEq, Eq)]
pub enum MigrationOutcome {
    /// Old data copied into the new data dir.
    Migrated,
    /// The new data dir already exists: migrated before, or Plico already has its own data.
    AlreadyPresent,
    /// No data from the old app.
    NothingToMigrate,
}

/// Copies the old app's data for the current environment into this app's data dir, if needed.
/// Runs in setup before anything resolves the data dir.
pub async fn migrate_legacy_data(app: &AppHandle) -> Result<MigrationOutcome> {
    let local_data = app
        .path()
        .app_local_data_dir()
        .context("failed to resolve app local data dir")?;
    let Some(base) = local_data.parent() else {
        return Ok(MigrationOutcome::NothingToMigrate);
    };

    let outcome = migrate_env_dir(&local_data, &base.join(LEGACY_IDENTIFIER), env_dir()).await?;
    if outcome == MigrationOutcome::Migrated {
        remove_legacy_launchers();
    }

    Ok(outcome)
}

/// Tells the user the import failed and quits once they close the message. Setup stops before
/// creating the new data dir, so the next launch tries the import again.
pub fn report_failure_and_exit(app: &AppHandle, err: &AppError) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

    let language = tauri_plugin_os::locale()
        .map(|tag| Language::from_system_locale(&tag))
        .unwrap_or_default();
    let message = format!(
        "{}\n\n{err}",
        crate::i18n::commands::label(language, CommandKey::LegacyMigrationFailed)
    );

    let exit_handle = app.clone();
    app.dialog()
        .message(message)
        .title("Plico")
        .kind(MessageDialogKind::Error)
        .show(move |_| exit_handle.exit(1));
}

/// Path-only core of [`migrate_legacy_data`], kept free of `AppHandle` for tests.
pub(crate) async fn migrate_env_dir(
    local_data: &Path,
    legacy_root: &Path,
    env: &str,
) -> Result<MigrationOutcome> {
    let new_env = local_data.join(env);
    let old_env = legacy_root.join(env);

    if new_env == old_env || new_env.exists() {
        return Ok(MigrationOutcome::AlreadyPresent);
    }
    if !old_env.is_dir() {
        return Ok(MigrationOutcome::NothingToMigrate);
    }

    let staging = local_data.join(format!(".{env}.migrating"));
    remove_staging(&staging)?;

    if let Err(err) = fill_staging(&old_env, &staging, &new_env).await {
        if let Err(cleanup_err) = remove_staging(&staging) {
            log::warn!("legacy migration: staging cleanup failed: {cleanup_err}");
        }
        return Err(err);
    }

    fs::rename(&staging, &new_env)
        .with_context(|| format!("failed to move {staging:?} to {new_env:?}"))?;
    log::info!("legacy migration: copied {old_env:?} to {new_env:?}");

    Ok(MigrationOutcome::Migrated)
}

async fn fill_staging(old_env: &Path, staging: &Path, new_env: &Path) -> Result<()> {
    copy_dir(old_env, staging, &is_live_database_file)?;

    let old_db = old_env.join(DB_DIR).join(DB_FILENAME);
    if old_db.exists() {
        snapshot_database(&old_db, &staging.join(DB_DIR).join(DB_FILENAME)).await?;
    }

    rebase_storage_manifest(&staging.join(STORAGE_MANIFEST_FILENAME), old_env, new_env)
}

/// The database and its sidecars are copied through [`snapshot_database`], not as raw files.
fn is_live_database_file(relative: &Path) -> bool {
    let mut components = relative.components();
    let (Some(dir), Some(file), None) = (components.next(), components.next(), components.next())
    else {
        return false;
    };

    dir.as_os_str() == DB_DIR
        && file
            .as_os_str()
            .to_str()
            .is_some_and(|name| name.starts_with(DB_FILENAME))
}

/// Writes a consistent copy of a SQLite database, including what is still in its WAL.
async fn snapshot_database(source: &Path, target: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).with_context(|| format!("failed to create {parent:?}"))?;
    }

    // Without a WAL file no connection is writing (EcoPaste keeps one while it runs), so the
    // file is opened as immutable: SQLite then creates no `-wal` / `-shm` next to it. With a
    // WAL the normal read-only open is the only consistent read; SQLite updates the existing
    // `-shm` index, never the data.
    let writer_active = sidecar(source, "-wal").exists();
    let mut conn = SqliteConnectOptions::new()
        .filename(source)
        .read_only(true)
        .immutable(!writer_active)
        .connect()
        .await
        .with_context(|| format!("failed to open {source:?}"))?;

    sqlx::query("VACUUM INTO ?")
        .bind(target.to_string_lossy().into_owned())
        .execute(&mut conn)
        .await
        .with_context(|| format!("failed to copy database {source:?}"))?;

    conn.close().await.context("failed to close database")?;
    Ok(())
}

fn sidecar(database: &Path, suffix: &str) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Recursive copy that skips files for which `skip(relative path)` is true.
fn copy_dir(source: &Path, target: &Path, skip: &dyn Fn(&Path) -> bool) -> Result<()> {
    let mut pending: Vec<PathBuf> = vec![PathBuf::new()];

    while let Some(relative) = pending.pop() {
        let from_dir = source.join(&relative);
        let to_dir = target.join(&relative);
        fs::create_dir_all(&to_dir).with_context(|| format!("failed to create {to_dir:?}"))?;

        for entry in
            fs::read_dir(&from_dir).with_context(|| format!("failed to read {from_dir:?}"))?
        {
            let entry = entry.with_context(|| format!("failed to read {from_dir:?}"))?;
            let child = relative.join(entry.file_name());
            let file_type = entry
                .file_type()
                .with_context(|| format!("failed to inspect {:?}", entry.path()))?;

            if file_type.is_dir() {
                pending.push(child);
            } else if file_type.is_file() && !skip(&child) {
                fs::copy(entry.path(), target.join(&child))
                    .with_context(|| format!("failed to copy {:?}", entry.path()))?;
            }
        }
    }

    Ok(())
}

fn remove_staging(staging: &Path) -> Result<()> {
    if staging.exists() {
        fs::remove_dir_all(staging).with_context(|| format!("failed to remove {staging:?}"))?;
    }
    Ok(())
}

/// The old app's login item and (Windows) elevated-launch task would start EcoPaste next to
/// Plico. Best effort: a leftover is logged, not fatal.
fn remove_legacy_launchers() {
    if let Err(err) = crate::autostart::remove_entry_named(LEGACY_APP_NAME) {
        log::warn!("legacy migration: removing the old login item failed: {err}");
    }

    #[cfg(target_os = "windows")]
    crate::admin::remove_legacy_scheduled_task();
}

#[cfg(test)]
mod tests {
    use super::*;

    use sqlx::sqlite::SqliteJournalMode;
    use sqlx::Row;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("plico-migration-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    struct Layout {
        _temp: TempDir,
        local_data: PathBuf,
        legacy_root: PathBuf,
    }

    impl Layout {
        fn new() -> Self {
            let temp = TempDir::new();
            let local_data = temp.0.join("app.plico");
            let legacy_root = temp.0.join(LEGACY_IDENTIFIER);
            fs::create_dir_all(&local_data).unwrap();
            Self {
                _temp: temp,
                local_data,
                legacy_root,
            }
        }

        fn old_env(&self) -> PathBuf {
            self.legacy_root.join("prod")
        }

        fn new_env(&self) -> PathBuf {
            self.local_data.join("prod")
        }

        async fn migrate(&self) -> Result<MigrationOutcome> {
            migrate_env_dir(&self.local_data, &self.legacy_root, "prod").await
        }
    }

    /// Creates a WAL database with `rows` rows, keeping the connection open so part of the data
    /// stays in the WAL file, like a running EcoPaste.
    async fn create_db(path: &Path, rows: i64) -> sqlx::SqliteConnection {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut conn = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .connect()
            .await
            .unwrap();
        sqlx::query("CREATE TABLE items (id INTEGER PRIMARY KEY, text TEXT NOT NULL)")
            .execute(&mut conn)
            .await
            .unwrap();
        for id in 0..rows {
            sqlx::query("INSERT INTO items (id, text) VALUES (?, ?)")
                .bind(id)
                .bind(format!("item {id}"))
                .execute(&mut conn)
                .await
                .unwrap();
        }
        conn
    }

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn snapshot_tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    files.push((path.clone(), fs::read(&path).unwrap()));
                }
            }
        }
        files.sort();
        files
    }

    fn without_shm(files: Vec<(PathBuf, Vec<u8>)>) -> Vec<(PathBuf, Vec<u8>)> {
        files
            .into_iter()
            .filter(|(path, _)| !path.to_string_lossy().ends_with("-shm"))
            .collect()
    }

    #[tokio::test]
    async fn nothing_to_do_for_a_new_user() {
        let layout = Layout::new();

        assert_eq!(
            layout.migrate().await.unwrap(),
            MigrationOutcome::NothingToMigrate
        );
        assert!(!layout.new_env().exists());
    }

    #[tokio::test]
    async fn existing_plico_data_is_never_overwritten() {
        let layout = Layout::new();
        write(&layout.old_env().join("config/settings.json"), "old");
        write(&layout.new_env().join("config/settings.json"), "new");

        assert_eq!(
            layout.migrate().await.unwrap(),
            MigrationOutcome::AlreadyPresent
        );
        assert_eq!(
            fs::read_to_string(layout.new_env().join("config/settings.json")).unwrap(),
            "new"
        );
    }

    #[tokio::test]
    async fn same_identifier_is_a_no_op() {
        let layout = Layout::new();
        write(&layout.old_env().join("config/settings.json"), "old");

        let outcome = migrate_env_dir(&layout.legacy_root, &layout.legacy_root, "prod")
            .await
            .unwrap();

        assert_eq!(outcome, MigrationOutcome::AlreadyPresent);
    }

    #[tokio::test]
    async fn copies_files_and_database_and_leaves_the_old_dir_untouched() {
        let layout = Layout::new();
        let old = layout.old_env();
        write(&old.join("config/settings.json"), r#"{"language":"it-IT"}"#);
        write(&old.join("state/window-state.json"), "{}");
        write(&old.join("resources/clipboard-images/a.png"), "png-bytes");
        let live = create_db(&old.join("db/clipboard.db"), 25).await;
        let manifest = serde_json::json!({
            "version": 1,
            "environment": "prod",
            "dataDir": old,
            "updatedAt": "2026-11-10T00:00:00Z",
        });
        write(&old.join("storage.json"), &manifest.to_string());
        let before = snapshot_tree(&old);

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);
        // Compared before EcoPaste's own connection closes (its checkpoint rewrites the files).
        // `-shm` is SQLite's shared-memory index, which every reader updates.
        assert_eq!(without_shm(snapshot_tree(&old)), without_shm(before));
        drop(live);

        let new = layout.new_env();
        assert_eq!(
            fs::read_to_string(new.join("config/settings.json")).unwrap(),
            r#"{"language":"it-IT"}"#
        );
        assert_eq!(
            fs::read(new.join("resources/clipboard-images/a.png")).unwrap(),
            b"png-bytes"
        );
        assert!(new.join("state/window-state.json").exists());
        assert!(!new.join("db/clipboard.db-wal").exists());

        let mut conn = SqliteConnectOptions::new()
            .filename(new.join("db/clipboard.db"))
            .read_only(true)
            .connect()
            .await
            .unwrap();
        let count: i64 = sqlx::query("SELECT COUNT(*) AS n FROM items")
            .fetch_one(&mut conn)
            .await
            .unwrap()
            .get("n");
        assert_eq!(count, 25);

        let rebased: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(new.join("storage.json")).unwrap()).unwrap();
        assert_eq!(rebased["dataDir"], serde_json::json!(new));

        assert!(!layout.local_data.join(".prod.migrating").exists());
    }

    #[tokio::test]
    async fn closed_database_gets_no_new_files_next_to_it() {
        let layout = Layout::new();
        let db = layout.old_env().join("db/clipboard.db");
        create_db(&db, 3).await.close().await.unwrap();
        let before = snapshot_tree(&layout.old_env());
        assert!(!sidecar(&db, "-wal").exists());

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);

        assert_eq!(snapshot_tree(&layout.old_env()), before);
    }

    #[tokio::test]
    async fn manifest_pointing_to_a_custom_dir_is_kept() {
        let layout = Layout::new();
        let custom = layout
            .local_data
            .parent()
            .unwrap()
            .join("EcoPasteData/prod");
        let manifest = serde_json::json!({
            "version": 1,
            "environment": "prod",
            "dataDir": custom,
            "updatedAt": "2026-11-10T00:00:00Z",
        });
        write(
            &layout.old_env().join("storage.json"),
            &manifest.to_string(),
        );

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);

        let copied: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(layout.new_env().join("storage.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(copied["dataDir"], serde_json::json!(custom));
    }

    #[tokio::test]
    async fn failed_copy_leaves_nothing_behind_and_can_be_retried() {
        let layout = Layout::new();
        write(&layout.old_env().join("config/settings.json"), "{}");
        write(&layout.old_env().join("db/clipboard.db"), "not a database");

        assert!(layout.migrate().await.is_err());
        assert!(!layout.new_env().exists());
        assert!(!layout.local_data.join(".prod.migrating").exists());

        fs::remove_file(layout.old_env().join("db/clipboard.db")).unwrap();
        create_db(&layout.old_env().join("db/clipboard.db"), 1).await;

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);
        assert!(layout.new_env().join("db/clipboard.db").exists());
    }

    #[test]
    fn only_top_level_database_files_are_skipped() {
        assert!(is_live_database_file(Path::new("db/clipboard.db")));
        assert!(is_live_database_file(Path::new("db/clipboard.db-wal")));
        assert!(is_live_database_file(Path::new("db/clipboard.db-shm")));
        assert!(!is_live_database_file(Path::new("db/other.db")));
        assert!(!is_live_database_file(Path::new(
            "resources/db/clipboard.db"
        )));
        assert!(!is_live_database_file(Path::new("clipboard.db")));
    }
}
