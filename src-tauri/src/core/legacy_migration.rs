//! One-time import of the data the app stored under its previous name (EcoPaste,
//! identifier `com.ayangweb.eco-paste`) into the Plico data dir.
//!
//! The data dir is derived from the bundle identifier, so after the rename Plico starts in an
//! empty folder. On first launch the old `<env>` folder is copied next to the new one: the
//! database through `VACUUM INTO` (a consistent snapshot even while EcoPaste is still running),
//! everything else file by file. The copy is built in a staging folder and renamed into place
//! at the end, so a failure or a crash never leaves a half-filled Plico folder and the next
//! launch tries again. If EcoPaste used a custom data folder, that folder is copied the same way
//! to `PlicoData` next to it. The old folders are only read (SQLite may refresh the `-shm` index
//! of a database EcoPaste still has open).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};
use tauri::{AppHandle, Manager};

use crate::core::paths::{
    env_dir, has_valid_storage_identity, point_storage_manifest, rebase_storage_manifest,
    storage_manifest_data_dir, write_storage_identity, CUSTOM_DATA_DIR_NAME,
    LEGACY_CUSTOM_DATA_DIR_NAME, STORAGE_MANIFEST_FILENAME,
};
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

    let language = crate::i18n::system_locale()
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

    if let Err(err) = fill_staging(&old_env, &staging, &new_env, env).await {
        if let Err(cleanup_err) = remove_staging(&staging) {
            log::warn!("legacy migration: staging cleanup failed: {cleanup_err}");
        }
        return Err(err);
    }

    rename_with_retry(&staging, &new_env)?;
    log::info!("legacy migration: copied {old_env:?} to {new_env:?}");

    Ok(MigrationOutcome::Migrated)
}

async fn fill_staging(old_env: &Path, staging: &Path, new_env: &Path, env: &str) -> Result<()> {
    copy_data_root(old_env, staging).await?;

    let manifest = staging.join(STORAGE_MANIFEST_FILENAME);
    let Some(old_custom) =
        storage_manifest_data_dir(&manifest)?.filter(|data_dir| data_dir != old_env)
    else {
        return rebase_storage_manifest(&manifest, old_env, new_env);
    };

    // EcoPaste kept its data in a folder the user chose. Plico must not open that database (its
    // migrations would change it and EcoPaste could no longer start), so it gets its own copy.
    if !old_custom.is_dir() {
        log::warn!(
            "legacy migration: custom data dir {old_custom:?} is missing, using the default"
        );
        return point_storage_manifest(&manifest, new_env);
    }

    match copy_custom_data_dir(&old_custom, env).await {
        Ok(new_custom) => point_storage_manifest(&manifest, &new_custom),
        Err(err) => {
            // E.g. the chosen drive is read-only now: keep the data, in the default dir.
            log::warn!(
                "legacy migration: copy next to {old_custom:?} failed, using the default dir: {err}"
            );
            copy_data_root(&old_custom, staging).await?;
            point_storage_manifest(&manifest, new_env)
        }
    }
}

/// Copies a data root (files plus a consistent snapshot of its database) into `target`.
async fn copy_data_root(source: &Path, target: &Path) -> Result<()> {
    copy_dir(source, target, &is_live_database_file)?;

    let db = source.join(DB_DIR).join(DB_FILENAME);
    if db.exists() {
        snapshot_database(&db, &target.join(DB_DIR).join(DB_FILENAME)).await?;
    }

    Ok(())
}

/// Copies EcoPaste's custom data dir (`<parent>/EcoPasteData/<env>`) to Plico's own container
/// next to it (`<parent>/PlicoData/<env>`), through a staging folder like the default dir.
/// Returns the new data dir. A finished copy left by an earlier attempt is reused.
async fn copy_custom_data_dir(old_custom: &Path, env: &str) -> Result<PathBuf> {
    let container = old_custom
        .parent()
        .context("custom data dir has no parent")?;
    let base = match container.file_name() {
        Some(name) if name == LEGACY_CUSTOM_DATA_DIR_NAME => container
            .parent()
            .context("custom data dir has no parent")?,
        _ => container,
    };
    let new_custom = base.join(CUSTOM_DATA_DIR_NAME).join(env);

    if new_custom.exists() {
        if has_valid_storage_identity(&new_custom)? {
            log::info!("legacy migration: reusing the earlier copy at {new_custom:?}");
            return Ok(new_custom);
        }
        return Err(anyhow::anyhow!("{new_custom:?} exists and is not a Plico data dir").into());
    }

    let staging = base
        .join(CUSTOM_DATA_DIR_NAME)
        .join(format!(".{env}.migrating"));
    remove_staging(&staging)?;

    let copied = async {
        copy_data_root(old_custom, &staging).await?;
        write_storage_identity(&staging)
    }
    .await;
    if let Err(err) = copied {
        if let Err(cleanup_err) = remove_staging(&staging) {
            log::warn!("legacy migration: custom staging cleanup failed: {cleanup_err}");
        }
        return Err(err);
    }

    rename_with_retry(&staging, &new_custom)?;
    log::info!("legacy migration: copied custom data dir {old_custom:?} to {new_custom:?}");

    Ok(new_custom)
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

    let copied = sqlx::query("VACUUM INTO ?")
        .bind(target.to_string_lossy().into_owned())
        .execute(&mut conn)
        .await;

    // Closed on the error path too: a dropped connection is closed later by its worker, and
    // until then Windows keeps the source file locked, so a retry could not replace it.
    let closed = conn.close().await;
    copied.with_context(|| format!("failed to copy database {source:?}"))?;
    closed.context("failed to close database")?;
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

/// Moves the finished staging folder into place. On Windows an antivirus or the search indexer can
/// still hold the files just copied, so a refused rename is tried again for about a second.
fn rename_with_retry(from: &Path, to: &Path) -> Result<()> {
    const ATTEMPTS: u32 = 5;
    const PAUSE: std::time::Duration = std::time::Duration::from_millis(200);

    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err)
                if attempt < ATTEMPTS && err.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                log::warn!("legacy migration: move to {to:?} refused (attempt {attempt}): {err}");
                attempt += 1;
                std::thread::sleep(PAUSE);
            }
            Err(err) => {
                return Err(anyhow::Error::new(err)
                    .context(format!("failed to move {from:?} to {to:?}"))
                    .into());
            }
        }
    }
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

    fn point_old_manifest_at(layout: &Layout, data_dir: &Path) {
        let manifest = serde_json::json!({
            "version": 1,
            "environment": "prod",
            "dataDir": data_dir,
            "updatedAt": "2026-11-10T00:00:00Z",
        });
        write(
            &layout.old_env().join("storage.json"),
            &manifest.to_string(),
        );
    }

    fn new_manifest_data_dir(layout: &Layout) -> PathBuf {
        let copied: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(layout.new_env().join("storage.json")).unwrap(),
        )
        .unwrap();
        PathBuf::from(copied["dataDir"].as_str().unwrap())
    }

    fn custom_dirs(layout: &Layout) -> (PathBuf, PathBuf) {
        let base = layout.local_data.parent().unwrap().join("D-drive");
        (base.join("EcoPasteData/prod"), base.join("PlicoData/prod"))
    }

    #[tokio::test]
    async fn custom_data_dir_is_copied_next_to_it_and_left_untouched() {
        let layout = Layout::new();
        let (old_custom, new_custom) = custom_dirs(&layout);
        write(
            &old_custom.join(".ecopaste-storage.json"),
            r#"{"version":1,"environment":"prod","createdAt":"2026-01-01T00:00:00Z"}"#,
        );
        write(&old_custom.join("config/settings.json"), r#"{"a":1}"#);
        write(&old_custom.join("resources/images/ab/abc.png"), "png");
        let conn = create_db(&old_custom.join("db/clipboard.db"), 4).await;
        point_old_manifest_at(&layout, &old_custom);
        let before = without_shm(snapshot_tree(&old_custom));

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);

        assert_eq!(new_manifest_data_dir(&layout), new_custom);
        assert_eq!(
            fs::read_to_string(new_custom.join("config/settings.json")).unwrap(),
            r#"{"a":1}"#
        );
        assert!(new_custom.join("resources/images/ab/abc.png").exists());
        assert!(has_valid_storage_identity(&new_custom).unwrap());
        assert!(!new_custom
            .parent()
            .unwrap()
            .join(".prod.migrating")
            .exists());

        let mut copy = SqliteConnectOptions::new()
            .filename(new_custom.join("db/clipboard.db"))
            .read_only(true)
            .connect()
            .await
            .unwrap();
        let count: i64 = sqlx::query("SELECT COUNT(*) FROM items")
            .fetch_one(&mut copy)
            .await
            .unwrap()
            .get(0);
        assert_eq!(count, 4);

        // Compared while EcoPaste's connection is still open: closing it checkpoints the WAL.
        assert_eq!(without_shm(snapshot_tree(&old_custom)), before);
        drop(conn);
    }

    #[tokio::test]
    async fn missing_custom_data_dir_falls_back_to_the_default() {
        let layout = Layout::new();
        let (old_custom, _) = custom_dirs(&layout);
        point_old_manifest_at(&layout, &old_custom);

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);
        assert_eq!(new_manifest_data_dir(&layout), layout.new_env());
    }

    #[tokio::test]
    async fn an_earlier_copy_of_the_custom_dir_is_reused() {
        let layout = Layout::new();
        let (old_custom, new_custom) = custom_dirs(&layout);
        write(&old_custom.join("config/settings.json"), r#"{"old":true}"#);
        point_old_manifest_at(&layout, &old_custom);
        write_storage_identity(&new_custom).unwrap();
        write(
            &new_custom.join("config/settings.json"),
            r#"{"copied":true}"#,
        );

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);
        assert_eq!(new_manifest_data_dir(&layout), new_custom);
        assert_eq!(
            fs::read_to_string(new_custom.join("config/settings.json")).unwrap(),
            r#"{"copied":true}"#
        );
    }

    #[tokio::test]
    async fn a_foreign_folder_in_the_way_falls_back_to_the_default() {
        let layout = Layout::new();
        let (old_custom, new_custom) = custom_dirs(&layout);
        write(&old_custom.join("config/settings.json"), r#"{"a":1}"#);
        point_old_manifest_at(&layout, &old_custom);
        write(&new_custom.join("someone-else.txt"), "not ours");

        assert_eq!(layout.migrate().await.unwrap(), MigrationOutcome::Migrated);
        assert_eq!(new_manifest_data_dir(&layout), layout.new_env());
        assert_eq!(
            fs::read_to_string(layout.new_env().join("config/settings.json")).unwrap(),
            r#"{"a":1}"#
        );
        assert_eq!(
            fs::read_to_string(new_custom.join("someone-else.txt")).unwrap(),
            "not ours"
        );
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
