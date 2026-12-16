//! History backup export / import, and recognizing received backup files.
//!
//! `.plicobak` (`.ecopastebak` before the rename, same format) has two forms: plain mode is a
//! standard ZIP; encrypted mode is our own container.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use anyhow::{anyhow, Context};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, AeadInPlace, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Sqlite, SqlitePool};
use tauri::{AppHandle, Emitter, Manager};
use tempfile::{NamedTempFile, TempDir};
use walkdir::WalkDir;
use zeroize::Zeroizing;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::core::sync::LockExt;
use crate::core::{AppError, Result};

mod container;
mod merge;

use container::*;
use merge::*;

pub const BACKUP_EXTENSION: &str = "plicobak";
/// Extension of backups made before the rename to Plico; same format, still importable.
pub const LEGACY_BACKUP_EXTENSION: &str = "ecopastebak";
pub const BACKUP_RECEIVED_EVENT: &str = "backup://received";

const SETTINGS_FILENAME: &str = "settings.json";
const DB_FILENAME: &str = "clipboard.db";
const DB_ARCHIVE_DIR: &str = "db";
const RESOURCES_ARCHIVE_DIR: &str = "resources";
const CONFIG_ARCHIVE_DIR: &str = "config";
const MANIFEST_FILENAME: &str = "manifest.json";

/// A backup-received event kept while the Preferences window does not exist.
///
/// `emit_received_backup` cannot push the event when Preferences was released for being idle: the
/// rebuild is async and the frontend listener is not mounted yet. It goes into this slot instead
/// and the rebuilt frontend pulls it with `take_pending_backup`; the two paths (push while alive /
/// pull after a rebuild) exclude each other, so nothing is lost.
static PENDING_BACKUP: LazyLock<Mutex<Option<BackupReceivedPayload>>> =
    LazyLock::new(|| Mutex::new(None));

/// Whether the app is ready to create windows safely (set on `RunEvent::Ready`).
///
/// When a file association cold-starts the app on macOS, the system delivers `RunEvent::Opened`
/// **synchronously** through ObjC `application:openURLs:` while the event loop is just starting
/// and `setup` has not finished. Creating Preferences then would panic, and that callback cannot
/// unwind across the `extern "C"` boundary: abort (crash). So before ready the path only goes into
/// [`PENDING_OPEN_FILES`], and after `Ready` [`mark_app_ready`] delivers them all.
#[cfg(target_os = "macos")]
static APP_READY: AtomicBool = AtomicBool::new(false);

/// Paths of files opened before ready (only used on a cold start through a file association).
#[cfg(target_os = "macos")]
static PENDING_OPEN_FILES: LazyLock<Mutex<Vec<PathBuf>>> = LazyLock::new(|| Mutex::new(Vec::new()));

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportHistoryBackupOptions {
    pub mode: BackupExportMode,
    /// Wiped from memory on drop; `Zeroizing` also keeps it out of `Debug` output.
    pub password: Option<Zeroizing<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistoryBackupInput {
    pub path: String,
    /// Wiped from memory on drop; `Zeroizing` also keeps it out of `Debug` output.
    pub password: Option<Zeroizing<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistoryBackupOptions {
    pub strategy: BackupImportStrategy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackupImportStrategy {
    Merge,
    Overwrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackupExportMode {
    Encrypted,
    Plain,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportHistoryBackupResult {
    pub path: String,
    pub total_bytes: u64,
    pub item_count: i64,
    pub text_count: i64,
    pub image_count: i64,
    pub files_count: i64,
    pub resource_bytes: u64,
    pub exported_at: DateTime<Utc>,
    pub mode: BackupExportMode,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHistoryBackupResult {
    pub strategy: BackupImportStrategy,
    pub imported_items: u64,
    pub skipped_items: u64,
    pub imported_resources: u64,
    pub imported_settings: bool,
    pub requires_restart: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupReceivedPayload {
    pub path: String,
    pub source: BackupReceiveSource,
    pub mode: BackupContainerMode,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BackupReceiveSource {
    OpenFile,
    DragDrop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BackupContainerMode {
    Encrypted,
    Plain,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupManifest {
    format_version: u16,
    app_name: String,
    app_version: String,
    exported_at: DateTime<Utc>,
    platform: String,
    encryption: ManifestEncryption,
    item_count: i64,
    text_count: i64,
    image_count: i64,
    files_count: i64,
    resource_bytes: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
enum ManifestEncryption {
    None,
    Password,
}

#[derive(Debug, Clone, Copy)]
struct BackupCounts {
    item_count: i64,
    text_count: i64,
    image_count: i64,
    files_count: i64,
}

#[derive(Debug, Clone)]
struct BackupSourcePaths {
    db_path: PathBuf,
    resources_dir: PathBuf,
    settings_path: PathBuf,
}

/// Exports the current environment's history database, resources and settings as a `.plicobak`
/// backup.
pub async fn export_history_backup(
    app: &AppHandle,
    pool: &SqlitePool,
    target_path: String,
    options: ExportHistoryBackupOptions,
) -> Result<ExportHistoryBackupResult> {
    let target = normalize_backup_path(PathBuf::from(target_path))?;
    let password = validate_password_options(options.mode, options.password)?;
    let exported_at = Utc::now();
    let counts = load_counts(pool).await?;
    let source_paths = backup_source_paths(app)?;
    let resource_bytes = crate::core::fs::dir_size(&source_paths.resources_dir)?;
    let manifest = build_manifest(app, exported_at, options.mode, counts, resource_bytes)?;

    // The backup copies the raw file: what old deletions left in it must be gone first.
    crate::db::erase::clean_residue(pool).await?;
    checkpoint_database(pool).await?;

    let payload_file = NamedTempFile::new().context("failed to create temporary backup payload")?;
    write_payload_zip(&source_paths, payload_file.path(), &manifest, &target)?;
    ensure_payload_importable(payload_file.path())?;
    let total_bytes = write_container(&target, payload_file.path(), options.mode, password)?;

    Ok(ExportHistoryBackupResult {
        path: target.to_string_lossy().into_owned(),
        total_bytes,
        item_count: counts.item_count,
        text_count: counts.text_count,
        image_count: counts.image_count,
        files_count: counts.files_count,
        resource_bytes,
        exported_at,
        mode: options.mode,
    })
}

/// Imports history and settings from a `.plicobak` / `.ecopastebak`; merge writes into the
/// current DB, overwrite swaps the current data in place.
pub async fn import_history_backup(
    app: &AppHandle,
    db: &crate::db::DatabaseState,
    input: ImportHistoryBackupInput,
    options: ImportHistoryBackupOptions,
) -> Result<ImportHistoryBackupResult> {
    validate_import_options(&input, &options)?;

    let path = PathBuf::from(input.path);
    ensure_backup_extension(&path)?;
    let password = input.password;
    let temp = run_blocking(move || prepare_import(&path, password.as_deref().map(String::as_str)))
        .await?;

    let pause_guard =
        app.try_state::<crate::clipboard::WatcherPause>()
            .map(|watcher| match options.strategy {
                BackupImportStrategy::Merge => watcher.pause_filing(),
                BackupImportStrategy::Overwrite => watcher.pause_for_data_change(),
            });
    let lan_pause: Option<crate::lan::ReceivePause> =
        match app.try_state::<crate::lan::LanService>() {
            Some(service) => Some(service.suspend_receive().await),
            None => None,
        };
    let imported = match options.strategy {
        BackupImportStrategy::Merge => {
            let pool = db.pool().await;
            merge_import(app, &pool, temp.path(), &options).await
        }
        BackupImportStrategy::Overwrite => overwrite_import(app, db, temp.path(), &options).await,
    };
    drop(lan_pause);
    drop(pause_guard);

    // Deleting up to 32 GiB of extracted files blocks too; a failure is logged and leaves them
    // to the system's temp cleanup.
    let _ = run_blocking(move || {
        drop(temp);
        Ok(())
    })
    .await;

    imported
}

/// Reads, decrypts (Argon2 + XChaCha20) and extracts a backup into a temp dir, and checks the
/// extracted files: the blocking part of an import.
fn prepare_import(path: &Path, password: Option<&str>) -> Result<TempDir> {
    let payload = read_backup_payload(path, password)?;
    let temp = extract_payload_zip(payload)?;
    validate_extracted_payload(temp.path())?;

    Ok(temp)
}

/// Runs blocking backup work (file reads of up to 16 GiB, key derivation, extraction) off the
/// async runtime.
async fn run_blocking<T, F>(work: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| {
            log::error!("backup task did not finish: {err}");
            AppError::clipboard(err)
        })?
}

/// Reads a backup file's header and returns its container mode; does not decrypt or import.
pub fn inspect_backup_file(path: &Path) -> Result<BackupContainerMode> {
    ensure_backup_extension(path)?;

    let mut file = File::open(path).with_context(|| format!("failed to open backup {path:?}"))?;
    ensure_backup_file_size(&file)?;
    inspect_backup_reader(&mut file)
}

/// Turns a file opened by the system or dropped on the app into a Preferences backup-received
/// event.
///
/// Preferences can be released when idle: if the window is alive, show it and push the event;
/// if it is gone, store the payload in [`PENDING_BACKUP`] first, then show it to rebuild it:
/// the rebuilt frontend pulls it with `take_pending_backup`, avoiding "async rebuild, lost push".
pub fn emit_received_backup(
    app: &AppHandle,
    path: PathBuf,
    source: BackupReceiveSource,
) -> Result<()> {
    let mode = inspect_backup_file(&path)?;

    let payload = BackupReceivedPayload {
        path: path.to_string_lossy().into_owned(),
        source,
        mode,
    };

    let exists = app
        .get_webview_window(crate::window::PREFERENCE_WINDOW_LABEL)
        .is_some();

    if !exists {
        set_pending_backup(payload.clone());
    }

    crate::window::show_window(app, crate::window::PREFERENCE_WINDOW_LABEL)?;

    if exists {
        app.emit(BACKUP_RECEIVED_EVENT, payload)
            .context("failed to emit backup received event")?;
    }

    Ok(())
}

/// Stores the pending backup-received event, replacing the old one (only the latest is kept).
fn set_pending_backup(payload: BackupReceivedPayload) {
    let mut guard = PENDING_BACKUP.lock_or_recover();
    *guard = Some(payload);
}

/// Takes and clears the pending backup-received event, for the rebuilt Preferences' first render.
pub fn take_pending_backup() -> Option<BackupReceivedPayload> {
    let mut guard = PENDING_BACKUP.lock_or_recover();
    guard.take()
}

/// Handles one "system opened a file" request, whatever the app's readiness.
///
/// On a macOS cold start by double-clicking an associated file, the system delivers
/// `RunEvent::Opened` synchronously through ObjC `application:openURLs:` before `setup` finishes.
/// Creating a window then reads state that is not `manage`d yet and panics, and the panic
/// cannot cross tao's `extern "C"` callback boundary (`panic_cannot_unwind`) → abort.
///
/// So before ready the path goes into [`PENDING_OPEN_FILES`] and [`mark_app_ready`] drains it on
/// `RunEvent::Ready`; when ready it is handled at once. Callers still wrap it in `catch_unwind` so
/// no leftover panic can escape.
#[cfg(target_os = "macos")]
pub fn handle_open_file(app: &AppHandle, path: PathBuf, source: BackupReceiveSource) {
    if !is_backup_path(&path) {
        return;
    }

    if !APP_READY.load(Ordering::Acquire) {
        let mut guard = PENDING_OPEN_FILES.lock_or_recover();
        guard.push(path);
        return;
    }

    if let Err(err) = emit_received_backup(app, path, source) {
        log::error!("handle open file failed: {err:?}");
    }
}

/// Marks the app ready and drains the files kept during startup.
///
/// Called on `RunEvent::Ready`: the event loop runs and every state is `manage`d, so windows are
/// safe.
/// [`APP_READY`] is set before draining, so an `Opened` arriving later is handled at once.
#[cfg(target_os = "macos")]
pub fn mark_app_ready(app: &AppHandle) {
    APP_READY.store(true, Ordering::Release);

    let pending: Vec<PathBuf> = {
        let mut guard = PENDING_OPEN_FILES.lock_or_recover();
        std::mem::take(&mut *guard)
    };

    for path in pending {
        if let Err(err) = emit_received_backup(app, path, BackupReceiveSource::OpenFile) {
            log::error!("drain pending open file failed: {err:?}");
        }
    }
}

/// Finds a backup path in the process arguments, for the Windows file association and the
/// second-instance callback.
pub fn backup_path_from_args(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .map(PathBuf::from)
        .find(|path| is_backup_path(path))
}

/// Whether a path looks like a backup (including `.ecopastebak` from before the rename).
pub fn is_backup_path(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case(BACKUP_EXTENSION)
                || ext.eq_ignore_ascii_case(LEGACY_BACKUP_EXTENSION)
        })
}

/// Checks the export password against the mode: encrypted needs one of at least 8 characters,
/// plain must not get one. Returns the password wiped from memory on drop.
fn validate_password_options(
    mode: BackupExportMode,
    password: Option<Zeroizing<String>>,
) -> Result<Option<Zeroizing<String>>> {
    match mode {
        BackupExportMode::Encrypted => {
            let Some(password) = password else {
                return Err(AppError::user(
                    crate::i18n::commands::Key::BackupPasswordRequired,
                ));
            };
            if password.chars().count() < 8 {
                return Err(AppError::user(
                    crate::i18n::commands::Key::BackupPasswordTooShort,
                ));
            }

            Ok(Some(password))
        }
        BackupExportMode::Plain => {
            if password.is_some_and(|value| !value.is_empty()) {
                return Err(AppError::user(
                    crate::i18n::commands::Key::BackupPlainWithPassword,
                ));
            }

            Ok(None)
        }
    }
}

/// Checks the import password against what the file is: an encrypted container needs one, a
/// plain ZIP must not get one.
fn validate_import_options(
    input: &ImportHistoryBackupInput,
    _options: &ImportHistoryBackupOptions,
) -> Result<()> {
    let path = PathBuf::from(input.path.as_str());
    match inspect_backup_file(&path)? {
        BackupContainerMode::Encrypted => {
            if input.password.as_deref().is_none_or(String::is_empty) {
                return Err(AppError::user(
                    crate::i18n::commands::Key::BackupPasswordRequired,
                ));
            }
        }
        BackupContainerMode::Plain => {
            if input
                .password
                .as_deref()
                .is_some_and(|value| !value.is_empty())
            {
                return Err(AppError::user(
                    crate::i18n::commands::Key::BackupPlainWithPassword,
                ));
            }
        }
    }

    Ok(())
}

/// The export target: refuses an empty path or another extension, adds `.plicobak` when missing.
fn normalize_backup_path(path: PathBuf) -> Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupPickSaveLocation,
        ));
    }

    match path.extension().and_then(|value| value.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case(BACKUP_EXTENSION) => Ok(path),
        Some(_) => Err(AppError::user(
            crate::i18n::commands::Key::BackupWrongExtension,
        )),
        None => Ok(path.with_extension(BACKUP_EXTENSION)),
    }
}

fn ensure_backup_extension(path: &Path) -> Result<()> {
    if is_backup_path(path) {
        return Ok(());
    }

    Err(AppError::user(crate::i18n::commands::Key::BackupPickFile))
}

/// Folds the WAL into the main database file so the copied `clipboard.db` is complete; fails when
/// another connection keeps it from doing so.
async fn checkpoint_database(pool: &SqlitePool) -> Result<()> {
    let (busy, ..): (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(pool)
        .await
        .context("failed to checkpoint backup database")?;
    if busy != 0 {
        return Err(anyhow!("the database is busy, try the backup again").into());
    }

    Ok(())
}

async fn load_counts(pool: &SqlitePool) -> Result<BackupCounts> {
    let item_count = count_items(pool, None).await?;
    let text_count = count_items(pool, Some("text")).await?;
    let image_count = count_items(pool, Some("image")).await?;
    let files_count = count_items(pool, Some("files")).await?;

    Ok(BackupCounts {
        item_count,
        text_count,
        image_count,
        files_count,
    })
}

async fn count_items(pool: &SqlitePool, kind: Option<&str>) -> Result<i64> {
    let count = if let Some(kind) = kind {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM clipboard_items WHERE kind = ?")
            .bind(kind)
            .fetch_one(pool)
            .await
    } else {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM clipboard_items")
            .fetch_one(pool)
            .await
    }
    .context("failed to count backup items")?;

    Ok(count)
}

fn build_manifest(
    app: &AppHandle,
    exported_at: DateTime<Utc>,
    mode: BackupExportMode,
    counts: BackupCounts,
    resource_bytes: u64,
) -> Result<BackupManifest> {
    Ok(BackupManifest {
        format_version: FORMAT_VERSION,
        app_name: app.package_info().name.to_string(),
        app_version: app.package_info().version.to_string(),
        exported_at,
        platform: current_platform().to_owned(),
        encryption: match mode {
            BackupExportMode::Encrypted => ManifestEncryption::Password,
            BackupExportMode::Plain => ManifestEncryption::None,
        },
        item_count: counts.item_count,
        text_count: counts.text_count,
        image_count: counts.image_count,
        files_count: counts.files_count,
        resource_bytes,
    })
}

fn current_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else {
        "windows"
    }
}

/// The source paths a backup may contain, so logs, caches and temp files never end up in it.
fn backup_source_paths(app: &AppHandle) -> Result<BackupSourcePaths> {
    Ok(BackupSourcePaths {
        db_path: crate::db::db_path(app)?,
        resources_dir: crate::core::paths::resources_dir(app)?,
        settings_path: crate::core::paths::config_dir(app)?.join(SETTINGS_FILENAME),
    })
}

/// Whether two paths are the same file, comparing canonical forms when they exist.
fn same_path(left: &Path, right: &Path) -> bool {
    let left = fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());

    left == right
}

/// Refuses an extracted backup without its manifest, database or settings file.
fn validate_extracted_payload(root: &Path) -> Result<()> {
    if !root.join(MANIFEST_FILENAME).exists() {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupMissingManifest,
        ));
    }
    if !root.join(DB_ARCHIVE_DIR).join(DB_FILENAME).exists() {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupMissingDatabase,
        ));
    }
    if !root
        .join(CONFIG_ARCHIVE_DIR)
        .join(SETTINGS_FILENAME)
        .exists()
    {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupMissingSettings,
        ));
    }

    Ok(())
}

fn read_json_file(path: &Path) -> Result<serde_json::Value> {
    let content = fs::read_to_string(path).with_context(|| format!("failed to read {path:?}"))?;
    Ok(serde_json::from_str(&content).with_context(|| format!("failed to parse {path:?}"))?)
}

fn app_error<T>(message: impl Into<String>) -> Result<T> {
    Err(AppError::Other(anyhow!(message.into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::commands::Key;
    use std::io::Cursor;
    use tempfile::tempdir;
    use zip::ZipArchive;

    #[test]
    fn payload_with_a_symlink_is_refused_before_extraction() {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options = SimpleFileOptions::default();
            zip.start_file("manifest.json", options).unwrap();
            zip.write_all(b"{}").unwrap();
            zip.add_symlink(
                "resources/clipboard-images/origin/ab/ab.png",
                "/etc/hosts",
                options,
            )
            .unwrap();
            zip.finish().unwrap();
        }

        assert_backup_error(
            extract_payload_zip(Cursor::new(buffer.get_ref())),
            Key::BackupNotValid,
        );
    }

    #[test]
    fn payload_database_sidecars_are_dropped_on_extraction() {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options = SimpleFileOptions::default();
            for name in [
                "manifest.json",
                "db/clipboard.db",
                "db/clipboard.db-wal",
                "db/clipboard.db-shm",
                "db/clipboard.db-journal",
                "config/settings.json",
            ] {
                zip.start_file(name, options).unwrap();
                zip.write_all(b"x").unwrap();
            }
            zip.finish().unwrap();
        }

        let extracted = extract_payload_zip(Cursor::new(buffer.get_ref())).unwrap();
        let db = extracted.path().join("db");

        assert!(db.join("clipboard.db").exists());
        for suffix in ["-wal", "-shm", "-journal"] {
            assert!(!db.join(format!("clipboard.db{suffix}")).exists());
        }
    }

    /// Windows and default macOS volumes ignore case, so SQLite would open an upper-case entry.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn payload_database_sidecar_case_variants_are_dropped() {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options = SimpleFileOptions::default();
            for name in ["db/clipboard.db", "DB/CLIPBOARD.DB-WAL"] {
                zip.start_file(name, options).unwrap();
                zip.write_all(b"x").unwrap();
            }
            zip.finish().unwrap();
        }

        let extracted = extract_payload_zip(Cursor::new(buffer.get_ref())).unwrap();

        assert!(!extracted.path().join("db/clipboard.db-wal").exists());
    }

    /// A plain backup written by Plico 1.3.2 (zip 4.6.1, the same entries and options as
    /// `write_payload_zip`) still goes through the whole import: unzip, validation, opening the
    /// database and merging its item and pinboard into the current history.
    #[tokio::test]
    async fn backup_written_with_zip_4_imports() {
        use crate::db::test_support::memory_pool;

        let temp = tempdir().unwrap();
        let path = temp.path().join("plico-1.3.2.plicobak");
        fs::write(&path, include_bytes!("testdata/plico-1.3.2-zip4.plicobak")).unwrap();

        ensure_backup_extension(&path).unwrap();
        assert_eq!(
            inspect_backup_file(&path).unwrap(),
            BackupContainerMode::Plain
        );
        let payload = read_backup_payload(&path, None).unwrap();
        let extracted = extract_payload_zip(payload).unwrap();
        validate_extracted_payload(extracted.path()).unwrap();
        assert_eq!(
            fs::read(
                extracted
                    .path()
                    .join("resources/clipboard-images/origin/fixture.txt")
            )
            .unwrap(),
            b"fixture"
        );

        let backup = open_backup_db(&extracted.path().join(DB_ARCHIVE_DIR).join(DB_FILENAME))
            .await
            .unwrap();
        let current = memory_pool().await;
        let outcome = merge_history(&current, &backup).await.unwrap();
        backup.close().await;

        assert_eq!(outcome.imported_items, 1);
        let item = crate::db::items::find_item_by_id(&current, "fixture-item")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(item.content, "Hello from a zip 4.6 backup");
        assert!(item.is_favorite);
        assert!(item.source_device_id.is_none());
        assert!(item.source_device_name.is_none());
        let pinboards: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM clipboard_item_groups WHERE item_id = 'fixture-item'",
        )
        .fetch_one(&current)
        .await
        .unwrap();
        assert_eq!(pinboards, 1);
    }

    #[test]
    fn backup_extension_validation_accepts_expected_suffix() {
        let path = normalize_backup_path(PathBuf::from("demo.plicobak")).unwrap();
        assert_eq!(path, PathBuf::from("demo.plicobak"));
    }

    #[test]
    fn backup_extension_validation_appends_missing_suffix() {
        let path = normalize_backup_path(PathBuf::from("demo")).unwrap();
        assert_eq!(path, PathBuf::from("demo.plicobak"));
    }

    #[test]
    fn backups_from_before_the_rename_are_recognised() {
        assert!(is_backup_path(Path::new("old.ecopastebak")));
        assert!(is_backup_path(Path::new("new.PLICOBAK")));
        assert!(!is_backup_path(Path::new("notes.zip")));
    }

    #[test]
    fn backup_extension_validation_rejects_other_suffix() {
        assert!(normalize_backup_path(PathBuf::from("demo.zip")).is_err());
    }

    #[test]
    fn inspect_backup_reader_recognizes_plain_zip() {
        let mut cursor = Cursor::new(b"PK\x03\x04demo".to_vec());

        assert_eq!(
            inspect_backup_reader(&mut cursor).unwrap(),
            BackupContainerMode::Plain
        );
    }

    /// Writes a complete encrypted container to a file removed at the end of the test.
    fn encrypted_backup_file(header: &ContainerHeader, ciphertext: &[u8]) -> NamedTempFile {
        let mut file = tempfile::Builder::new()
            .suffix(".plicobak")
            .tempfile()
            .unwrap();
        write_header(&mut file, header).unwrap();
        file.write_all(ciphertext).unwrap();

        file
    }

    /// Compares the same localized error the command layer sends to the frontend.
    fn assert_backup_error<T: std::fmt::Debug>(result: Result<T>, key: Key) {
        let error = result.unwrap_err();
        assert!(matches!(error, AppError::Clipboard(message) if message == crate::i18n::text(key)));
    }

    #[test]
    fn encrypted_backup_checks_password_and_authenticates_the_payload() {
        let payload = b"synthetic backup payload";
        let password = "test-password";
        let encrypted = encrypt_payload(payload, password).unwrap();
        let backup = encrypted_backup_file(&encrypted.header, &encrypted.ciphertext);

        assert_eq!(
            inspect_backup_file(backup.path()).unwrap(),
            BackupContainerMode::Encrypted
        );
        assert_eq!(
            payload_bytes(read_backup_payload(backup.path(), Some(password)).unwrap()),
            payload
        );
        assert_backup_error(
            read_backup_payload(backup.path(), None),
            Key::BackupPasswordRequired,
        );
        assert_backup_error(
            read_backup_payload(backup.path(), Some("wrong-test-password")),
            Key::BackupWrongPassword,
        );

        let mut altered_ciphertext = encrypted.ciphertext.clone();
        altered_ciphertext[0] ^= 1;
        let backup = encrypted_backup_file(&encrypted.header, &altered_ciphertext);
        assert_backup_error(
            read_backup_payload(backup.path(), Some(password)),
            Key::BackupWrongPassword,
        );

        let mut header = serde_json::to_value(&encrypted.header).unwrap();
        let nonce_byte = &mut header["cipher"]["nonce"][0];
        *nonce_byte = (nonce_byte.as_u64().unwrap() ^ 1).into();
        let header = serde_json::from_value(header).unwrap();
        let backup = encrypted_backup_file(&header, &encrypted.ciphertext);
        assert_backup_error(
            read_backup_payload(backup.path(), Some(password)),
            Key::BackupWrongPassword,
        );
    }

    /// Builds header fields without invoking Argon2 for validation-only tests.
    fn encrypted_test_header() -> serde_json::Value {
        serde_json::json!({
            "formatVersion": FORMAT_VERSION,
            "mode": "encrypted",
            "kdf": {
                "algorithm": "argon2id",
                "memoryKib": ARGON2_MEMORY_KIB,
                "timeCost": ARGON2_TIME_COST,
                "parallelism": ARGON2_PARALLELISM,
                "salt": vec![0; SALT_LEN],
            },
            "cipher": { "algorithm": "xchacha20poly1305", "nonce": vec![0; NONCE_LEN] },
        })
    }

    #[test]
    fn imported_key_derivation_parameters_have_upper_bounds() {
        let mut header = encrypted_test_header();
        for (field, maximum) in [
            ("memoryKib", MAX_ARGON2_MEMORY_KIB),
            ("timeCost", MAX_ARGON2_TIME_COST),
            ("parallelism", MAX_ARGON2_PARALLELISM),
        ] {
            header["kdf"][field] = maximum.into();
        }
        let kdf: KdfHeader = serde_json::from_value(header["kdf"].clone()).unwrap();
        assert!(kdf.import_params().is_ok());

        for field in ["memoryKib", "timeCost", "parallelism"] {
            let mut kdf = header["kdf"].clone();
            kdf[field] = (kdf[field].as_u64().unwrap() + 1).into();
            let kdf: KdfHeader = serde_json::from_value(kdf).unwrap();
            assert_backup_error(kdf.import_params(), Key::BackupHeaderInvalid);
        }
    }

    #[test]
    fn imported_key_derivation_parameters_have_lower_bounds() {
        for (field, value) in [
            ("memoryKib", 0),
            ("timeCost", 0),
            ("parallelism", 0),
            // Argon2 needs at least 8 KiB per lane.
            ("memoryKib", 8 * MAX_ARGON2_PARALLELISM - 1),
        ] {
            let mut kdf = encrypted_test_header()["kdf"].clone();
            kdf["parallelism"] = MAX_ARGON2_PARALLELISM.into();
            kdf[field] = value.into();
            let kdf: KdfHeader = serde_json::from_value(kdf).unwrap();
            assert_backup_error(kdf.import_params(), Key::BackupHeaderInvalid);
        }
    }

    #[test]
    fn imported_key_derivation_accepts_historical_parameters() {
        // Every Plico and EcoPaste v1 encrypted backup was written with 64 MiB, 3 passes, 1 lane.
        let mut kdf = encrypted_test_header()["kdf"].clone();
        kdf["memoryKib"] = (64 * 1024).into();
        kdf["timeCost"] = 3.into();
        kdf["parallelism"] = 1.into();
        let kdf: KdfHeader = serde_json::from_value(kdf).unwrap();
        assert!(kdf.import_params().is_ok());
    }

    #[test]
    fn encrypted_backup_rejects_unknown_algorithms() {
        for section in ["kdf", "cipher"] {
            let mut header = encrypted_test_header();
            header[section]["algorithm"] = "unsupported".into();
            let header = serde_json::from_value(header).unwrap();
            let backup = encrypted_backup_file(&header, &[]);
            assert_backup_error(
                read_backup_payload(backup.path(), Some("test-password")),
                Key::BackupEncryptionUnsupported,
            );
        }
    }

    #[test]
    fn encrypted_backup_rejects_invalid_header_lengths() {
        for length in [0_u32, 64 * 1024 + 1] {
            let mut backup = NamedTempFile::new().unwrap();
            backup.write_all(MAGIC).unwrap();
            backup.write_all(&length.to_le_bytes()).unwrap();
            assert_backup_error(
                read_backup_payload(backup.path(), Some("test-password")),
                Key::BackupHeaderInvalid,
            );
        }
    }

    #[test]
    fn encrypted_backup_rejects_truncated_headers() {
        for length_bytes in [&[][..], &1_u32.to_le_bytes()[..]] {
            let mut backup = NamedTempFile::new().unwrap();
            backup.write_all(MAGIC).unwrap();
            backup.write_all(length_bytes).unwrap();
            assert!(read_backup_payload(backup.path(), Some("test-password")).is_err());
        }
    }

    #[test]
    fn payload_zip_contains_only_backup_whitelist() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        let resources = root.join("resources");
        fs::create_dir_all(resources.join("clipboard-images/origin")).unwrap();
        fs::write(root.join("clipboard.db"), b"db").unwrap();
        fs::write(root.join("settings.json"), b"{}").unwrap();
        fs::write(root.join("window-state.json"), b"skip").unwrap();
        fs::write(root.join("settings.json.bak"), b"skip").unwrap();
        fs::write(resources.join("clipboard-images/origin/demo.png"), b"image").unwrap();
        fs::create_dir_all(resources.join("clipboard-images/file-thumbnails/ab")).unwrap();
        fs::write(
            resources.join("clipboard-images/file-thumbnails/ab/abcd.png"),
            b"thumb",
        )
        .unwrap();

        let payload = root.join("payload.zip");
        let target = root.join("backup.plicobak");
        let manifest = BackupManifest {
            format_version: FORMAT_VERSION,
            app_name: "Plico".to_owned(),
            app_version: "0.0.0".to_owned(),
            exported_at: Utc::now(),
            platform: "macos".to_owned(),
            encryption: ManifestEncryption::None,
            item_count: 1,
            text_count: 1,
            image_count: 0,
            files_count: 0,
            resource_bytes: 5,
        };
        let source_paths = BackupSourcePaths {
            db_path: root.join("clipboard.db"),
            resources_dir: resources,
            settings_path: root.join("settings.json"),
        };

        write_payload_zip(&source_paths, &payload, &manifest, &target).unwrap();

        let file = File::open(payload).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        let mut names = Vec::new();
        for index in 0..archive.len() {
            let file = archive.by_index(index).unwrap();
            names.push(file.name().unwrap().into_owned());
        }
        names.sort();

        assert_eq!(
            names,
            vec![
                "config/settings.json",
                "db/clipboard.db",
                "manifest.json",
                "resources/clipboard-images/origin/demo.png",
            ]
        );
    }

    /// Reads a payload back into memory, for comparisons.
    fn payload_bytes(mut payload: BackupPayload) -> Vec<u8> {
        let mut bytes = Vec::new();
        payload.read_to_end(&mut bytes).unwrap();

        bytes
    }

    /// A deflated payload ZIP with `entries` of `data`, named `resources/<index>.bin`.
    fn payload_zip(entries: usize, data: &[u8]) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for index in 0..entries {
                zip.start_file(format!("resources/{index}.bin"), options)
                    .unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }

        buffer.into_inner()
    }

    /// Renames the first entry in both its local and central header, padded to the same length
    /// with leading `/` (a root `enclosed_name` drops), as a crafted ZIP would (`ZipWriter` refuses names that climb out of the folder).
    fn rename_first_entry(zip: &mut [u8], from: &str, to: &str) {
        let to = format!("{to:/>width$}", width = from.len());
        assert_eq!(to.len(), from.len());
        let mut renamed = 0;
        for start in 0..zip.len().saturating_sub(from.len()) {
            if &zip[start..start + from.len()] == from.as_bytes() {
                zip[start..start + from.len()].copy_from_slice(to.as_bytes());
                renamed += 1;
            }
        }
        assert_eq!(renamed, 2);
    }

    /// Rewrites the uncompressed size declared by every local and central header, as a crafted
    /// ZIP would. The entries' data must not contain a header signature.
    fn declare_uncompressed_size(zip: &mut [u8], size: u32) {
        for start in 0..zip.len().saturating_sub(4) {
            let offset = match &zip[start..start + 4] {
                b"PK\x03\x04" => 22,
                b"PK\x01\x02" => 24,
                _ => continue,
            };
            zip[start + offset..start + offset + 4].copy_from_slice(&size.to_le_bytes());
        }
    }

    #[test]
    fn backup_file_one_byte_over_the_limit_is_refused() {
        ensure_backup_len(MAX_BACKUP_FILE_BYTES).unwrap();
        assert_backup_error(
            ensure_backup_len(MAX_BACKUP_FILE_BYTES + 1),
            Key::BackupTooLarge,
        );
    }

    /// The same limit on a real file, before any byte is read. A sparse file on Unix volumes;
    /// NTFS would reserve the whole length.
    #[cfg(unix)]
    #[test]
    fn oversized_backup_file_is_refused_before_reading() {
        let backup = tempfile::Builder::new()
            .suffix(".plicobak")
            .tempfile()
            .unwrap();
        backup.as_file().set_len(MAX_BACKUP_FILE_BYTES + 1).unwrap();

        assert_backup_error(inspect_backup_file(backup.path()), Key::BackupTooLarge);
        assert_backup_error(
            read_backup_payload(backup.path(), None),
            Key::BackupTooLarge,
        );
    }

    #[test]
    fn payload_with_too_many_entries_is_refused() {
        let limits = PayloadLimits {
            entries: 3,
            uncompressed_bytes: u64::MAX,
            ..PAYLOAD_LIMITS
        };

        extract_payload_zip_within(Cursor::new(payload_zip(3, b"x")), limits).unwrap();
        assert_backup_error(
            extract_payload_zip_within(Cursor::new(payload_zip(4, b"x")), limits),
            Key::BackupTooLarge,
        );
    }

    #[test]
    fn payload_declaring_too_many_bytes_is_refused() {
        let limits = PayloadLimits {
            entries: usize::MAX,
            uncompressed_bytes: 10,
            ..PAYLOAD_LIMITS
        };

        extract_payload_zip_within(Cursor::new(payload_zip(2, b"12345")), limits).unwrap();
        assert_backup_error(
            extract_payload_zip_within(Cursor::new(payload_zip(3, b"12345")), limits),
            Key::BackupTooLarge,
        );
    }

    /// A few hundred bytes that declare ~36 GiB hit the real limit before anything is written.
    #[test]
    fn payload_declaring_a_zip_bomb_size_is_refused() {
        let mut zip = payload_zip(9, b"x");
        declare_uncompressed_size(&mut zip, u32::MAX - 1);
        assert!(9 * u64::from(u32::MAX - 1) > MAX_PAYLOAD_UNCOMPRESSED_BYTES);

        assert_backup_error(extract_payload_zip(Cursor::new(zip)), Key::BackupTooLarge);
    }

    /// Refused by the zip reader's own size check or by `copy_entry_within`, whichever comes
    /// first; `entry_copy_stops_past_the_declared_size` covers the latter alone.
    #[test]
    fn payload_entry_larger_than_declared_is_refused() {
        let mut zip = payload_zip(1, &[0u8; 64 * 1024]);
        declare_uncompressed_size(&mut zip, 16);

        assert_backup_error(extract_payload_zip(Cursor::new(zip)), Key::BackupNotValid);
    }

    /// The copy stops on its own at the declared size, whatever the zip reader enforces.
    #[test]
    fn entry_copy_stops_past_the_declared_size() {
        let mut buffer = [0u8; 4];
        let mut written = Vec::new();
        copy_entry_within(&mut &[7u8; 10][..], &mut written, 10, &mut buffer).unwrap();
        assert_eq!(written, [7u8; 10]);

        let mut written = Vec::new();
        assert_backup_error(
            copy_entry_within(&mut &[7u8; 11][..], &mut written, 10, &mut buffer),
            Key::BackupNotValid,
        );
        assert!(written.len() <= 10);
    }

    /// Rewrites a 32-bit ZIP's end record (no comment) as ZIP64 records: an end record
    /// declaring `entries` entries and a `directory_bytes` directory, its locator, and a 32-bit
    /// end record that defers to them. The locator points `gap` bytes before the record, as in a
    /// ZIP with bytes prepended.
    fn with_zip64_end(zip: &[u8], entries: u64, directory_bytes: u64, gap: u64) -> Vec<u8> {
        let (body, end) = zip.split_at(zip.len() - 22);
        assert_eq!(&end[..4], b"PK\x05\x06");
        let directory_offset = u32::from_le_bytes(end[16..20].try_into().unwrap());

        let mut out = body.to_vec();
        let record_offset = out.len() as u64;
        out.extend_from_slice(b"PK\x06\x06");
        out.extend_from_slice(&44u64.to_le_bytes());
        out.extend_from_slice(&[45, 0, 45, 0]);
        out.extend_from_slice(&[0; 8]);
        for value in [
            entries,
            entries,
            directory_bytes,
            u64::from(directory_offset),
        ] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(b"PK\x06\x07");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(record_offset - gap).to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&[0xff; 12]);
        out.extend_from_slice(&[0; 2]);

        out
    }

    /// The real directory size a 32-bit ZIP's end record (no comment) declares.
    fn directory_size(zip: &[u8]) -> u64 {
        let end = &zip[zip.len() - 22..];

        u64::from(u32::from_le_bytes(end[12..16].try_into().unwrap()))
    }

    /// A ZIP64 end record is read before zip sizes its entry table from it: honest counts open,
    /// too many entries or too large a directory are refused, and so is a record zip would have
    /// to search for far before its locator.
    #[test]
    fn zip64_end_records_are_checked_before_zip_opens_the_payload() {
        let zip = payload_zip(2, b"x");
        let directory = directory_size(&zip);

        let honest = with_zip64_end(&zip, 2, directory, 0);
        let extracted = extract_payload_zip(Cursor::new(honest)).unwrap();
        assert!(extracted.path().join("resources/1.bin").is_file());

        let entries = MAX_PAYLOAD_ENTRIES as u64 + 1;
        assert_backup_error(
            extract_payload_zip(Cursor::new(with_zip64_end(&zip, entries, directory, 0))),
            Key::BackupTooLarge,
        );
        let directory = MAX_CENTRAL_DIRECTORY_BYTES + 1;
        assert_backup_error(
            extract_payload_zip(Cursor::new(with_zip64_end(&zip, 2, directory, 0))),
            Key::BackupTooLarge,
        );

        let zip = payload_zip(1_000, b"x");
        let directory = directory_size(&zip);
        let gap = 64 * 1024;
        assert!(zip.len() as u64 > gap);
        assert_backup_error(
            extract_payload_zip(Cursor::new(with_zip64_end(&zip, 1_000, directory, gap))),
            Key::BackupNotValid,
        );
    }

    /// zip falls back to an earlier end record when the last one fails, so every one in the
    /// window is checked; and a ZIP64 record found between the declared offset and the locator
    /// (bytes prepended to the ZIP) is checked like one at the declared offset.
    #[test]
    fn every_zip64_end_record_zip_could_use_is_checked() {
        let zip = payload_zip(2, b"x");
        let directory = directory_size(&zip);
        let entries = MAX_PAYLOAD_ENTRIES as u64 + 1;

        let mut trailing = with_zip64_end(&zip, entries, directory, 0);
        trailing.extend_from_slice(b"PK\x05\x06");
        trailing.extend_from_slice(&[0; 18]);
        assert_backup_error(
            extract_payload_zip(Cursor::new(trailing)),
            Key::BackupTooLarge,
        );

        assert_backup_error(
            extract_payload_zip(Cursor::new(with_zip64_end(&zip, entries, directory, 100))),
            Key::BackupTooLarge,
        );
    }

    /// zip opens a payload at offset 0 only, so it never searches the file for headers: a ZIP
    /// with bytes prepended, which zip would otherwise find, is refused.
    #[test]
    fn payload_with_bytes_before_the_zip_is_refused() {
        let zip = payload_zip(2, b"x");
        extract_payload_zip(Cursor::new(zip.clone())).unwrap();

        let mut prefixed = vec![0u8; 64];
        prefixed.extend_from_slice(&zip);
        assert!(ZipArchive::new(Cursor::new(prefixed.clone())).is_ok());
        assert!(extract_payload_zip(Cursor::new(prefixed)).is_err());
    }

    /// A payload with more entries than a 32-bit end record holds gets real ZIP64 records from
    /// zip's writer, and they pass the check.
    #[test]
    fn zip64_payload_written_by_zip_opens() {
        let entries = usize::from(u16::MAX) + 1;
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            for index in 0..entries {
                zip.start_file(format!("{index}"), options).unwrap();
            }
            zip.finish().unwrap();
        }
        let zip = buffer.into_inner();
        assert!(zip.windows(4).any(|bytes| bytes == b"PK\x06\x06"));

        let archive = open_payload_zip(Cursor::new(zip), PAYLOAD_LIMITS).unwrap();
        assert_eq!(archive.len(), entries);
    }

    /// zip may read only `open_read_bytes` while it parses the central directory; the budget no
    /// longer applies once the archive is open, so larger entries still extract.
    #[test]
    fn central_directory_reads_are_bounded() {
        let limits = PayloadLimits {
            open_read_bytes: 1024,
            ..PAYLOAD_LIMITS
        };
        let zip = payload_zip(100, b"x");
        assert!(directory_size(&zip) > 1024);
        assert_backup_error(
            open_payload_zip(Cursor::new(zip), limits),
            Key::BackupTooLarge,
        );

        let mut state = 0x2545_f491_4f6c_dd1du64;
        let noise: Vec<u8> = (0..64 * 1024)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[0]
            })
            .collect();
        let limits = PayloadLimits {
            open_read_bytes: 16 * 1024,
            ..PAYLOAD_LIMITS
        };
        let zip = payload_zip(1, &noise);
        assert!(zip.len() > 32 * 1024, "the entry must not compress");
        let extracted = extract_payload_zip_within(Cursor::new(zip), limits).unwrap();
        assert_eq!(
            fs::read(extracted.path().join("resources/0.bin")).unwrap(),
            noise
        );
    }

    /// An extraction declaring more than the temp volume holds is refused before writing.
    #[test]
    fn import_larger_than_the_free_space_is_refused() {
        let temp_root = std::env::temp_dir();
        assert!(crate::core::fs::available_space(&temp_root).unwrap() > 0);

        ensure_free_space(&temp_root, 0).unwrap();
        assert_backup_error(ensure_free_space(&temp_root, u64::MAX), Key::BackupNoSpace);
    }

    /// The import's blocking work runs on another thread than the async caller, and the whole
    /// preparation (read, decrypt, extract, validate) goes through it.
    #[tokio::test]
    async fn import_preparation_runs_off_the_async_runtime() {
        let caller = std::thread::current().id();
        let worker = run_blocking(|| Ok(std::thread::current().id()))
            .await
            .unwrap();
        assert_ne!(worker, caller);

        let temp = tempdir().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("resources")).unwrap();
        fs::write(root.join("clipboard.db"), b"db").unwrap();
        fs::write(root.join("settings.json"), b"{}").unwrap();
        let source_paths = BackupSourcePaths {
            db_path: root.join("clipboard.db"),
            resources_dir: root.join("resources"),
            settings_path: root.join("settings.json"),
        };
        let manifest = BackupManifest {
            format_version: FORMAT_VERSION,
            app_name: "Plico".to_owned(),
            app_version: "1.0.0".to_owned(),
            exported_at: Utc::now(),
            platform: "macos".to_owned(),
            encryption: ManifestEncryption::None,
            item_count: 0,
            text_count: 0,
            image_count: 0,
            files_count: 0,
            resource_bytes: 0,
        };
        let target = root.join("backup.plicobak");
        let payload = root.join("payload.zip");
        write_payload_zip(&source_paths, &payload, &manifest, &target).unwrap();
        let password = Zeroizing::new("test-password".to_owned());
        write_container(
            &target,
            &payload,
            BackupExportMode::Encrypted,
            Some(password),
        )
        .unwrap();

        let extracted = run_blocking(move || prepare_import(&target, Some("test-password")))
            .await
            .unwrap();
        assert!(extracted.path().join(MANIFEST_FILENAME).is_file());
    }

    /// An export with an image-sized resource comes back byte for byte, plain and encrypted.
    #[test]
    fn backup_round_trips_within_the_limits() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        let image_dir = root.join("resources/clipboard-images/origin/ab");
        fs::create_dir_all(&image_dir).unwrap();
        let image: Vec<u8> = (0..256 * 1024u32)
            .map(|value| (value.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        fs::write(image_dir.join("ab.png"), &image).unwrap();
        fs::write(root.join("clipboard.db"), b"db").unwrap();
        fs::write(root.join("settings.json"), b"{}").unwrap();
        let source_paths = BackupSourcePaths {
            db_path: root.join("clipboard.db"),
            resources_dir: root.join("resources"),
            settings_path: root.join("settings.json"),
        };
        let manifest = BackupManifest {
            format_version: FORMAT_VERSION,
            app_name: "Plico".to_owned(),
            app_version: "1.4.0".to_owned(),
            exported_at: Utc::now(),
            platform: "macos".to_owned(),
            encryption: ManifestEncryption::None,
            item_count: 1,
            text_count: 0,
            image_count: 1,
            files_count: 0,
            resource_bytes: image.len() as u64,
        };

        for (mode, password) in [
            (BackupExportMode::Plain, None),
            (BackupExportMode::Encrypted, Some("round-trip-123")),
        ] {
            let target = root.join(format!("round-{mode:?}.plicobak"));
            let payload = root.join("payload.zip");
            write_payload_zip(&source_paths, &payload, &manifest, &target).unwrap();
            ensure_payload_importable(&payload).unwrap();
            write_container(
                &target,
                &payload,
                mode,
                password.map(|value| Zeroizing::new(value.to_owned())),
            )
            .unwrap();

            let payload = read_backup_payload(&target, password).unwrap();
            let extracted = extract_payload_zip(payload).unwrap();
            validate_extracted_payload(extracted.path()).unwrap();
            assert_eq!(
                fs::read(
                    extracted
                        .path()
                        .join("resources/clipboard-images/origin/ab/ab.png")
                )
                .unwrap(),
                image
            );
            assert_eq!(
                fs::read(extracted.path().join("db/clipboard.db")).unwrap(),
                b"db"
            );
        }
    }

    /// The export refuses a payload the import would refuse, before writing the backup.
    #[cfg(unix)]
    #[test]
    fn export_refuses_a_payload_import_would_refuse() {
        let payload = tempfile::NamedTempFile::new().unwrap();
        payload
            .as_file()
            .set_len(MAX_BACKUP_FILE_BYTES - CONTAINER_OVERHEAD_BYTES + 1)
            .unwrap();

        assert_backup_error(
            ensure_payload_importable(payload.path()),
            Key::BackupExportTooLarge,
        );
    }

    /// Entry names go through `enclosed_name`, as zip's own `extract` did: names that climb out
    /// of the folder are refused, a leading root is dropped.
    #[test]
    fn payload_entry_names_stay_inside_the_folder() {
        for name in ["../evil.bin", "a/../../e.bin"] {
            let mut zip = payload_zip(1, b"x");
            rename_first_entry(&mut zip, "resources/0.bin", name);
            assert_backup_error(extract_payload_zip(Cursor::new(zip)), Key::BackupNotValid);
        }

        let mut zip = payload_zip(1, b"x");
        rename_first_entry(&mut zip, "resources/0.bin", "/db/x.bin");
        let extracted = extract_payload_zip(Cursor::new(zip)).unwrap();
        assert_eq!(fs::read(extracted.path().join("db/x.bin")).unwrap(), b"x");
    }

    #[test]
    fn payload_directory_entries_are_created() {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buffer);
            let options = SimpleFileOptions::default();
            zip.add_directory("resources/empty/", options).unwrap();
            zip.start_file("resources/empty/../x.bin", options).unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }

        let extracted = extract_payload_zip(Cursor::new(buffer.into_inner())).unwrap();
        assert!(extracted.path().join("resources/empty").is_dir());
        assert_eq!(
            fs::read(extracted.path().join("resources/x.bin")).unwrap(),
            b"x"
        );
    }

    #[test]
    fn payload_entry_names_too_long_or_deep_are_refused() {
        let deep = format!("{}x.bin", "a/".repeat(MAX_ENTRY_DEPTH + 1));
        let long = format!("resources/{}", "a".repeat(MAX_ENTRY_NAME_BYTES));
        for name in [deep, long] {
            let mut buffer = Cursor::new(Vec::new());
            {
                let mut zip = ZipWriter::new(&mut buffer);
                zip.start_file(name, SimpleFileOptions::default()).unwrap();
                zip.write_all(b"x").unwrap();
                zip.finish().unwrap();
            }

            assert_backup_error(
                extract_payload_zip(Cursor::new(buffer.into_inner())),
                Key::BackupNotValid,
            );
        }
    }

    #[test]
    fn import_password_is_wrapped_and_kept_out_of_debug_output() {
        let input: ImportHistoryBackupInput =
            serde_json::from_str(r#"{"path":"a.plicobak","password":"test-secret-123"}"#).unwrap();
        assert_eq!(
            input.password.as_deref().map(String::as_str),
            Some("test-secret-123")
        );
        assert!(!format!("{input:?}").contains("test-secret-123"));

        for json in [
            r#"{"path":"a.plicobak"}"#,
            r#"{"path":"a.plicobak","password":null}"#,
        ] {
            let input: ImportHistoryBackupInput = serde_json::from_str(json).unwrap();
            assert!(input.password.is_none());
        }
    }

    /// A backup written by EcoPaste (old extension, old app name in the manifest) goes through
    /// every import step Plico runs before merging: extension check, header, decryption,
    /// unzip and payload validation. Plain and encrypted.
    #[test]
    fn ecopaste_backup_passes_the_import_pipeline() {
        let temp = tempdir().unwrap();
        let root = temp.path();
        fs::create_dir_all(root.join("resources")).unwrap();
        fs::write(root.join("clipboard.db"), b"db").unwrap();
        fs::write(root.join("settings.json"), b"{}").unwrap();
        let source_paths = BackupSourcePaths {
            db_path: root.join("clipboard.db"),
            resources_dir: root.join("resources"),
            settings_path: root.join("settings.json"),
        };

        for (mode, password) in [
            (BackupExportMode::Plain, None),
            (BackupExportMode::Encrypted, Some("old-password-123")),
        ] {
            let target = root.join(format!("old-{mode:?}.ecopastebak"));
            let manifest = BackupManifest {
                format_version: FORMAT_VERSION,
                app_name: "EcoPaste".to_owned(),
                app_version: "1.1.0".to_owned(),
                exported_at: Utc::now(),
                platform: "windows".to_owned(),
                encryption: ManifestEncryption::None,
                item_count: 0,
                text_count: 0,
                image_count: 0,
                files_count: 0,
                resource_bytes: 0,
            };
            let payload = root.join("payload.zip");
            write_payload_zip(&source_paths, &payload, &manifest, &target).unwrap();
            write_container(
                &target,
                &payload,
                mode,
                password.map(|value| Zeroizing::new(value.to_owned())),
            )
            .unwrap();

            ensure_backup_extension(&target).unwrap();
            let expected = match mode {
                BackupExportMode::Plain => BackupContainerMode::Plain,
                BackupExportMode::Encrypted => BackupContainerMode::Encrypted,
            };
            assert_eq!(inspect_backup_file(&target).unwrap(), expected);

            let payload = read_backup_payload(&target, password).unwrap();
            let extracted = extract_payload_zip(payload).unwrap();
            validate_extracted_payload(extracted.path()).unwrap();
        }
    }

    #[tokio::test]
    async fn merge_preserves_is_sensitive_flag() {
        use crate::db::items::insert_item;
        use crate::db::models::{ClipboardItem, ClipboardKind};
        use crate::db::test_support::memory_pool;

        // The backup pool stands in for a real backup database, which is a
        // snapshot of the live clipboard.db and therefore already carries the
        // `is_sensitive` flag written by the production insert path.
        let backup = memory_pool().await;
        let current = memory_pool().await;

        let content = "AKIAIOSFODNN7EXAMPLE".to_owned();
        let item = ClipboardItem {
            is_sensitive: true,
            ..ClipboardItem::fixture("secret-1").with_content(ClipboardKind::Text, &content)
        };
        insert_item(&backup, &item).await.unwrap();

        let outcome = merge_history(&current, &backup).await.unwrap();
        assert_eq!(
            outcome.imported_items, 1,
            "sensitive item should be imported"
        );

        // Regression: the merge SELECT/INSERT used to omit `is_sensitive`, so
        // every imported row silently fell back to the column DEFAULT (0) and
        // secrets were rendered in plaintext. The flag must survive the merge.
        let imported: bool =
            sqlx::query_scalar("SELECT is_sensitive FROM clipboard_items WHERE id = ?")
                .bind("secret-1")
                .fetch_one(&current)
                .await
                .unwrap();
        assert!(
            imported,
            "merged sensitive item must keep is_sensitive = true"
        );
    }

    #[tokio::test]
    async fn merge_drops_file_names_that_could_leave_their_folder() {
        use crate::db::items::insert_item;
        use crate::db::models::{ClipboardItem, ClipboardKind};
        use crate::db::test_support::memory_pool;
        use chrono::DateTime;

        let backup = memory_pool().await;
        let current = memory_pool().await;
        let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        let valid_image = format!("{}.png", "ab".repeat(32));
        let image = |id: &str, content: &str| ClipboardItem {
            width: Some(1),
            height: Some(1),
            ..ClipboardItem::fixture(id).with_content(ClipboardKind::Image, content)
        };
        insert_item(&backup, &image("good", &valid_image))
            .await
            .unwrap();
        insert_item(&backup, &image("evil", "../../../.ssh/id_rsa"))
            .await
            .unwrap();
        // Text content is never a path: the same string as a text item is imported.
        let text = image("text", "../x").with_content(ClipboardKind::Text, "../x");
        insert_item(&backup, &text).await.unwrap();
        sqlx::query(
            "INSERT INTO clipboard_items (id, kind, content, content_hash, platform, created_at, \
             updated_at) VALUES ('odd-kind', 'Image', ?, 'odd-hash', 'macos', ?, ?)",
        )
        .bind(&valid_image)
        .bind(ts)
        .bind(ts)
        .execute(&backup)
        .await
        .unwrap();
        for (id, icon) in [
            ("app-good", valid_image.as_str()),
            ("app-evil", "/etc/passwd"),
        ] {
            sqlx::query(
                "INSERT INTO clipboard_apps (id, name, icon_file, platform, created_at, updated_at) \
                 VALUES (?, ?, ?, 'macos', ?, ?)",
            )
            .bind(id)
            .bind(id)
            .bind(icon)
            .bind(ts)
            .bind(ts)
            .execute(&backup)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO file_type_icons (cache_key, platform, icon_file, created_at, updated_at) \
                 VALUES (?, 'macos', ?, ?, ?)",
            )
            .bind(id)
            .bind(icon)
            .bind(ts)
            .bind(ts)
            .execute(&backup)
            .await
            .unwrap();
        }

        let outcome = merge_history(&current, &backup).await.unwrap();
        assert_eq!(outcome.imported_items, 2);
        assert_eq!(outcome.skipped_items, 0, "only duplicates count as skipped");

        let items: Vec<String> = sqlx::query_scalar("SELECT id FROM clipboard_items ORDER BY id")
            .fetch_all(&current)
            .await
            .unwrap();
        assert_eq!(items, ["good", "text"]);

        let apps: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT id, icon_file FROM clipboard_apps ORDER BY id")
                .fetch_all(&current)
                .await
                .unwrap();
        assert_eq!(
            apps,
            [
                ("app-evil".to_owned(), None),
                ("app-good".to_owned(), Some(valid_image.clone())),
            ],
            "an app keeps its row but loses a bad icon name"
        );

        let icons: Vec<String> = sqlx::query_scalar("SELECT cache_key FROM file_type_icons")
            .fetch_all(&current)
            .await
            .unwrap();
        assert_eq!(icons, ["app-good"]);
    }
}
