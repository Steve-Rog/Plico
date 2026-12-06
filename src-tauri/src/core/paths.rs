//! The single place that resolves the app data folders.
//!
//! Every persistent location takes its root from here, which gathers three things once spread
//! over the modules:
//! - the `app_local_data_dir().context(...)` boilerplate (once repeated in settings / window /
//!   db / storage / app_store);
//! - the folder names `db/`, `resources/`, `config/`, `state/`;
//! - dev / prod separation: dev data goes to `dev/`, release data to `prod/`, never mixed,
//!   so export / backup / migration can work on one environment's folder at a time.
//! - custom data folder: `<app_local_data>/<env>/storage.json` is always the startup anchor,
//!   and this bootstrap manifest points at the real data root.
//!
//! Only resolves paths, creates no folders: creation is up to each caller (settings / window / db
//! create their own, images / icons lazily on write), and doing it here would break that. Leaf
//! file names (`clipboard.db` /
//! `settings.json`, ...) stay with their modules: what is shared is where the root is.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::core::Result;

/// Folder of the SQLite main database and its WAL / SHM sidecars, under [`app_data_dir`].
const DB_DIR: &str = "db";
/// Parent folder of resource files (images, app icons), under [`app_data_dir`].
const RESOURCES_DIR: &str = "resources";
/// User settings folder, under [`app_data_dir`].
const CONFIG_DIR: &str = "config";
/// Local runtime state folder, under [`app_data_dir`].
const STATE_DIR: &str = "state";
/// File name of the bootstrap manifest that always stays in `<app_local_data>/<env>`.
pub(crate) const STORAGE_MANIFEST_FILENAME: &str = "storage.json";
/// File name of the identity manifest written in the real data root. Inherited from EcoPaste and
/// kept: existing data folders are recognized by it.
const STORAGE_IDENTITY_FILENAME: &str = ".ecopaste-storage.json";
/// Data container created inside the parent folder the user picks.
pub(crate) const CUSTOM_DATA_DIR_NAME: &str = "PlicoData";
/// Container name custom data dirs got before the rename; such dirs keep working.
pub(crate) const LEGACY_CUSTOM_DATA_DIR_NAME: &str = "EcoPasteData";
/// Storage manifest format version.
const STORAGE_MANIFEST_VERSION: u16 = 1;

/// Data subfolder of the dev environment (`tauri dev`).
const DEV_ENV_DIR: &str = "dev";
/// Data subfolder of the prod environment (`tauri build`).
const PROD_ENV_DIR: &str = "prod";

/// Data subfolder of the current environment: dev builds use `dev/`, release builds `prod/`.
/// `cfg!(dev)` is set by Tauri during `tauri dev`.
pub(crate) const fn env_dir() -> &'static str {
    if cfg!(dev) {
        DEV_ENV_DIR
    } else {
        PROD_ENV_DIR
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageLocation {
    pub current_path: String,
    pub default_path: String,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageManifest {
    version: u16,
    environment: String,
    data_dir: PathBuf,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StorageIdentity {
    version: u16,
    environment: String,
    created_at: DateTime<Utc>,
}

/// `<app_local_data>/<env>`: the fixed startup anchor. With a custom data folder it still holds
/// `storage.json`, which says where the real data root is.
pub fn bootstrap_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_local_data_dir()
        .context("failed to resolve app local data dir")?;
    Ok(dir.join(env_dir()))
}

/// Default data root. Without a custom data folder the data stays in `<app_local_data>/<env>`.
pub fn default_data_dir(app: &AppHandle) -> Result<PathBuf> {
    bootstrap_dir(app)
}

/// Plico's own data folder inside the parent folder the user picked.
pub fn custom_data_dir(parent: &Path) -> PathBuf {
    parent.join(CUSTOM_DATA_DIR_NAME).join(env_dir())
}

/// The current data root, the default one, and whether a custom folder is in use.
pub fn storage_location(app: &AppHandle) -> Result<StorageLocation> {
    let current = app_data_dir(app)?;
    let default = default_data_dir(app)?;
    Ok(StorageLocation {
        is_custom: current != default,
        current_path: current.to_string_lossy().into_owned(),
        default_path: default.to_string_lossy().into_owned(),
    })
}

/// `<data_root>`: root of every persistent location of the current environment; under it db,
/// resources,
/// config and state. The bootstrap manifest decides where it is.
pub fn app_data_dir(app: &AppHandle) -> Result<PathBuf> {
    let bootstrap = bootstrap_dir(app)?;
    let default = default_data_dir(app)?;
    let manifest_path = storage_manifest_path(&bootstrap);

    fs::create_dir_all(&bootstrap)
        .with_context(|| format!("failed to create bootstrap dir at {bootstrap:?}"))?;

    let manifest = match read_storage_manifest(&manifest_path) {
        Ok(Some(manifest)) => manifest,
        Ok(None) => {
            let manifest = storage_manifest(default.clone());
            write_storage_manifest(&manifest_path, &manifest)?;
            manifest
        }
        Err(err) => {
            log::warn!("storage manifest unreadable, using default data dir: {err}");
            let manifest = storage_manifest(default.clone());
            write_storage_manifest(&manifest_path, &manifest)?;
            manifest
        }
    };

    if manifest.environment != env_dir() || manifest.version != STORAGE_MANIFEST_VERSION {
        log::warn!("storage manifest metadata mismatch, using default data dir");
        let manifest = storage_manifest(default.clone());
        write_storage_manifest(&manifest_path, &manifest)?;
        return Ok(default);
    }

    if !manifest.data_dir.exists() {
        log::warn!(
            "storage data dir {:?} is missing, falling back to default data dir",
            manifest.data_dir
        );
        let manifest = storage_manifest(default.clone());
        write_storage_manifest(&manifest_path, &manifest)?;
        return Ok(default);
    }

    if manifest.data_dir != default {
        match has_valid_storage_identity(&manifest.data_dir) {
            Ok(true) => {}
            Ok(false) => {
                log::warn!(
                    "storage data dir {:?} identity mismatch, falling back to default data dir",
                    manifest.data_dir
                );
                let manifest = storage_manifest(default.clone());
                write_storage_manifest(&manifest_path, &manifest)?;
                return Ok(default);
            }
            Err(err) => {
                log::warn!(
                    "storage data dir {:?} identity unreadable, falling back to default data dir: {err}",
                    manifest.data_dir
                );
                let manifest = storage_manifest(default.clone());
                write_storage_manifest(&manifest_path, &manifest)?;
                return Ok(default);
            }
        }
    }

    Ok(manifest.data_dir)
}

/// Switches the current data root to `data_dir`. The caller moves the data before.
pub fn set_app_data_dir(app: &AppHandle, data_dir: PathBuf) -> Result<()> {
    let bootstrap = bootstrap_dir(app)?;
    fs::create_dir_all(&bootstrap)
        .with_context(|| format!("failed to create bootstrap dir at {bootstrap:?}"))?;

    write_storage_identity(&data_dir)?;
    write_storage_manifest(
        &storage_manifest_path(&bootstrap),
        &storage_manifest(data_dir),
    )?;

    allow_asset_scope(app)
}

/// Writes the identity manifest in the real data root, used to check move targets.
pub fn write_storage_identity(data_dir: &Path) -> Result<()> {
    fs::create_dir_all(data_dir)
        .with_context(|| format!("failed to create storage dir at {data_dir:?}"))?;
    let identity = StorageIdentity {
        version: STORAGE_MANIFEST_VERSION,
        environment: env_dir().to_owned(),
        created_at: Utc::now(),
    };
    let path = data_dir.join(STORAGE_IDENTITY_FILENAME);
    let json =
        serde_json::to_string_pretty(&identity).context("failed to serialize storage identity")?;

    fs::write(&path, json).with_context(|| format!("failed to write storage identity {path:?}"))?;
    Ok(())
}

/// Whether a folder can be a Plico data root: an empty folder is fine; with an identity it must
/// match.
pub fn validate_storage_target(data_dir: &Path) -> Result<()> {
    let identity_path = data_dir.join(STORAGE_IDENTITY_FILENAME);
    if identity_path.exists() {
        let content = fs::read_to_string(&identity_path)
            .with_context(|| format!("failed to read storage identity {identity_path:?}"))?;
        let identity: StorageIdentity =
            serde_json::from_str(&content).context("failed to parse storage identity")?;
        if identity.version == STORAGE_MANIFEST_VERSION && identity.environment == env_dir() {
            return Ok(());
        }

        return Err(anyhow::anyhow!(crate::i18n::text(
            crate::i18n::commands::Key::StorageTargetForeign
        ))
        .into());
    }

    if data_dir.exists()
        && fs::read_dir(data_dir)
            .with_context(|| format!("failed to read storage target {data_dir:?}"))?
            .next()
            .is_some()
    {
        return Err(anyhow::anyhow!(crate::i18n::text(
            crate::i18n::commands::Key::StorageTargetNotEmpty
        ))
        .into());
    }

    Ok(())
}

/// `<app_data_dir>/db`: folder of the SQLite main database and its sidecars.
pub fn db_dir(app: &AppHandle) -> Result<PathBuf> {
    Ok(app_data_dir(app)?.join(DB_DIR))
}

/// `<app_data_dir>/resources`: parent folder of images, app icons and other resource files.
pub fn resources_dir(app: &AppHandle) -> Result<PathBuf> {
    Ok(app_data_dir(app)?.join(RESOURCES_DIR))
}

/// `<app_data_dir>/edits`: working copies for external image editors, outside the asset scope.
pub(crate) fn edits_dir(app: &AppHandle) -> Result<PathBuf> {
    Ok(app_data_dir(app)?.join("edits"))
}

/// Lets the `asset:` protocol serve files from the resources directory only (images, app and file
/// icons). The static scope in `tauri.conf.json` is empty because the data directory is
/// user-chosen; call again after the data directory changes.
pub fn allow_asset_scope(app: &AppHandle) -> Result<()> {
    let resources = resources_dir(app)?;
    app.asset_protocol_scope()
        .allow_directory(&resources, true)
        .with_context(|| format!("failed to allow asset scope for {resources:?}"))?;

    Ok(())
}

/// `<app_data_dir>/config`: user settings folder.
pub fn config_dir(app: &AppHandle) -> Result<PathBuf> {
    Ok(app_data_dir(app)?.join(CONFIG_DIR))
}

/// `<app_data_dir>/state`: local runtime state such as window positions.
pub fn state_dir(app: &AppHandle) -> Result<PathBuf> {
    Ok(app_data_dir(app)?.join(STATE_DIR))
}

/// Points the bootstrap manifest at `to` when it currently points at `from`.
/// Used when a data root is copied to a new place: a manifest that names a custom data dir is
/// left alone here (the legacy migration copies that dir itself). Missing manifest is not an error.
pub(crate) fn rebase_storage_manifest(manifest_path: &Path, from: &Path, to: &Path) -> Result<()> {
    let Some(mut manifest) = read_storage_manifest(manifest_path)? else {
        return Ok(());
    };
    if manifest.data_dir != from {
        return Ok(());
    }

    manifest.data_dir = to.to_path_buf();
    manifest.updated_at = Utc::now();
    write_storage_manifest(manifest_path, &manifest)
}

/// Data dir a bootstrap manifest points at; `None` without a manifest.
pub(crate) fn storage_manifest_data_dir(manifest_path: &Path) -> Result<Option<PathBuf>> {
    Ok(read_storage_manifest(manifest_path)?.map(|manifest| manifest.data_dir))
}

/// Points an existing bootstrap manifest at `to`. Missing manifest is not an error.
pub(crate) fn point_storage_manifest(manifest_path: &Path, to: &Path) -> Result<()> {
    let Some(mut manifest) = read_storage_manifest(manifest_path)? else {
        return Ok(());
    };

    manifest.data_dir = to.to_path_buf();
    manifest.updated_at = Utc::now();
    write_storage_manifest(manifest_path, &manifest)
}

fn storage_manifest_path(bootstrap: &Path) -> PathBuf {
    bootstrap.join(STORAGE_MANIFEST_FILENAME)
}

fn storage_manifest(data_dir: PathBuf) -> StorageManifest {
    StorageManifest {
        version: STORAGE_MANIFEST_VERSION,
        environment: env_dir().to_owned(),
        data_dir,
        updated_at: Utc::now(),
    }
}

fn read_storage_manifest(path: &Path) -> Result<Option<StorageManifest>> {
    if !path.exists() {
        return Ok(None);
    }

    let content = fs::read_to_string(path).with_context(|| format!("failed to read {path:?}"))?;
    Ok(Some(
        serde_json::from_str(&content).with_context(|| format!("failed to parse {path:?}"))?,
    ))
}

fn write_storage_manifest(path: &Path, manifest: &StorageManifest) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create manifest dir at {parent:?}"))?;
    }

    let json =
        serde_json::to_string_pretty(manifest).context("failed to serialize storage manifest")?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).with_context(|| format!("failed to write {tmp:?}"))?;
    fs::rename(&tmp, path).with_context(|| format!("failed to promote {tmp:?} to {path:?}"))?;
    Ok(())
}

pub(crate) fn has_valid_storage_identity(data_dir: &Path) -> Result<bool> {
    let identity_path = data_dir.join(STORAGE_IDENTITY_FILENAME);
    if !identity_path.exists() {
        return Ok(false);
    }

    let content = fs::read_to_string(&identity_path)
        .with_context(|| format!("failed to read storage identity {identity_path:?}"))?;
    let identity: StorageIdentity =
        serde_json::from_str(&content).context("failed to parse storage identity")?;
    Ok(identity.version == STORAGE_MANIFEST_VERSION && identity.environment == env_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("plico-storage-paths-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&path).unwrap();

            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn empty_storage_target_is_allowed() {
        let temp = TempDir::new();

        validate_storage_target(temp.path()).unwrap();
    }

    #[test]
    fn custom_data_dir_uses_named_data_container() {
        let temp = TempDir::new();

        assert_eq!(
            custom_data_dir(temp.path()),
            temp.path().join("PlicoData").join(env_dir())
        );
    }

    #[test]
    fn storage_target_with_matching_identity_is_allowed() {
        let temp = TempDir::new();

        write_storage_identity(temp.path()).unwrap();

        validate_storage_target(temp.path()).unwrap();
    }

    #[test]
    fn storage_target_with_mismatched_identity_is_rejected() {
        let temp = TempDir::new();
        let identity = StorageIdentity {
            version: STORAGE_MANIFEST_VERSION,
            environment: "other".to_owned(),
            created_at: Utc::now(),
        };
        fs::write(
            temp.path().join(STORAGE_IDENTITY_FILENAME),
            serde_json::to_string_pretty(&identity).unwrap(),
        )
        .unwrap();

        assert!(validate_storage_target(temp.path()).is_err());
    }

    #[test]
    fn non_empty_storage_target_without_identity_is_rejected() {
        let temp = TempDir::new();
        fs::write(temp.path().join("random.txt"), "not Plico").unwrap();

        assert!(validate_storage_target(temp.path()).is_err());
    }
}
