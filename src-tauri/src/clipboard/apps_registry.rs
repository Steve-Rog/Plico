//! App registry: turns "running apps", "foreground apps captured while watching" and "apps the
//! user added by hand" into displayable app records, and keeps an id → app cache in memory.
//! Running apps only go into the cache; apps from captures, added by hand or excluded by default
//! are written to the `clipboard_apps` table.
//!
//! On Windows the name and the icon of an app are read once per run, the first time it is copied
//! from or listed, and given to the rows of its older versions too.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

#[cfg(target_os = "macos")]
use anyhow::anyhow;
#[cfg(target_os = "macos")]
use chrono::Utc;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::app_store::AppIconStore;
use crate::core::sync::RwLockExt;
use crate::core::{AppError, Result};
use crate::db::apps;
use crate::db::models::{ClipboardApp, Platform};
use crate::db::pinboard_rules::app_match_key;

/// The apps known in this run, by id.
#[derive(Default)]
struct AppCache {
    apps: HashMap<String, ClipboardApp>,
    /// Match keys of the apps whose name and icon were read in this run. The cache alone cannot
    /// tell: it starts with the rows of the database.
    #[cfg(any(target_os = "windows", test))]
    described: HashSet<String>,
}

impl AppCache {
    fn replace_all(&mut self, apps: Vec<ClipboardApp>) {
        *self = Self::default();
        for app in apps {
            self.apps.insert(app.id.clone(), app);
        }
    }
}

#[cfg(any(target_os = "windows", test))]
impl AppCache {
    /// The app, if its name and icon were already read in this run. A new version of a described
    /// app has a new id and is described again.
    fn described(&self, platform: Platform, id: &str) -> Option<ClipboardApp> {
        if !self.described.contains(&app_match_key(platform, id)) {
            return None;
        }

        self.apps.get(id).cloned()
    }

    /// The icon to keep when reading a new one fails: the app's own, else another version's.
    fn known_icon(&self, platform: Platform, id: &str) -> Option<String> {
        if let Some(icon) = self.apps.get(id).and_then(|app| app.icon_file.clone()) {
            return Some(icon);
        }
        let key = app_match_key(platform, id);

        self.apps
            .values()
            .filter(|app| app.platform == platform && app_match_key(platform, &app.id) == key)
            .find_map(|app| app.icon_file.clone())
    }

    /// Stands in for a description that could not be read: the app's own row, else the name and icon
    /// of another version. It is kept for this run, so later copies do not wait again, but nothing is
    /// passed on to other rows. `None` when the app was never seen.
    fn use_known(&mut self, platform: Platform, id: &str) -> Option<ClipboardApp> {
        let key = app_match_key(platform, id);
        let known = self.apps.get(id).or_else(|| {
            self.apps
                .values()
                .filter(|app| app.platform == platform && app_match_key(platform, &app.id) == key)
                .max_by_key(|app| app.updated_at)
        })?;
        let app = ClipboardApp {
            id: id.to_owned(),
            ..known.clone()
        };
        self.use_fallback(app.clone());

        Some(app)
    }

    /// See [`Self::use_known`].
    fn use_fallback(&mut self, app: ClipboardApp) {
        self.described.insert(app_match_key(app.platform, &app.id));
        self.apps.insert(app.id.clone(), app);
    }

    /// Records an app just described, and gives its name and icon to its other versions.
    fn set_described(&mut self, app: &ClipboardApp) {
        let key = app_match_key(app.platform, &app.id);
        for other in self.apps.values_mut() {
            if other.platform != app.platform || app_match_key(other.platform, &other.id) != key {
                continue;
            }
            other.name = app.name.clone();
            if app.icon_file.is_some() {
                other.icon_file = app.icon_file.clone();
            }
        }
        self.apps.insert(app.id.clone(), app.clone());
        self.described.insert(key);
    }
}

#[derive(Clone)]
pub struct AppsRegistry {
    app: AppHandle,
    icon_store: AppIconStore,
    cache: Arc<RwLock<AppCache>>,
    /// Held while a captured app is described, so copies are stored in the order they were made
    /// and one app is not described twice.
    #[cfg(target_os = "windows")]
    capture_turn: Arc<tokio::sync::Mutex<()>>,
}

impl AppsRegistry {
    /// Creates the source-app registry, sharing the app handle, icon store and memory cache.
    pub fn new(app: AppHandle, icon_store: AppIconStore) -> Self {
        Self {
            app,
            icon_store,
            cache: Arc::default(),
            #[cfg(target_os = "windows")]
            capture_turn: Arc::default(),
        }
    }

    /// The current database pool (it can be swapped at runtime).
    async fn pool(&self) -> SqlitePool {
        self.app.state::<crate::db::DatabaseState>().pool().await
    }

    /// Loads every app in the DB into the cache. Called once at startup; replaces any old content.
    pub async fn load_from_db(&self) -> Result<()> {
        let pool = self.pool().await;
        let all = apps::list_all_apps(&pool).await?;
        self.cache.write_or_recover().replace_all(all);
        Ok(())
    }

    /// Reads a source-app record from the memory cache by id.
    pub fn get(&self, id: &str) -> Option<ClipboardApp> {
        self.cache.read_or_recover().apps.get(id).cloned()
    }

    /// Inserts or replaces a source-app record in the memory cache.
    pub fn insert_into_cache(&self, app: ClipboardApp) {
        self.cache
            .write_or_recover()
            .apps
            .insert(app.id.clone(), app);
    }

    /// Removes a source-app record from the memory cache.
    pub fn remove_from_cache(&self, id: &str) {
        self.cache.write_or_recover().apps.remove(id);
    }

    /// Stores icon bytes; a failed write is only logged.
    pub(super) fn store_icon(&self, id: &str, png: &[u8]) -> Option<String> {
        match self.icon_store.store(png) {
            Ok(name) => Some(name),
            Err(err) => {
                log::warn!("app icon store failed for {id}: {err}");
                None
            }
        }
    }
}

/// The apps to choose from in Preferences, sorted by name: the known ones, the running ones and
/// every excluded one, one row per app (see [`pick_rows`]).
pub async fn list_picker_apps(
    registry: AppsRegistry,
    excluded_ids: &[String],
) -> Result<Vec<ClipboardApp>> {
    #[cfg(target_os = "macos")]
    let running = running_apps(&registry).await?;
    #[cfg(target_os = "windows")]
    let running = windows::running_apps(&registry).await?;
    let running_ids: HashSet<String> = running.iter().map(|app| app.id.clone()).collect();

    let known = apps::list_all_apps(&registry.pool().await).await?;
    let rows = merge_apps(known, running);
    #[cfg(target_os = "windows")]
    let rows = windows::with_unknown_exclusions(&registry, rows, excluded_ids).await?;

    let mut rows = pick_rows(rows, &running_ids, excluded_ids);
    rows.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });

    Ok(rows)
}

/// Merges the apps known to the DB with the running ones; for the same id the DB row wins.
fn merge_apps(known: Vec<ClipboardApp>, running: Vec<ClipboardApp>) -> Vec<ClipboardApp> {
    let mut merged: HashMap<String, ClipboardApp> = running
        .into_iter()
        .map(|app| (app.id.clone(), app))
        .collect();

    for mut app in known {
        if app.icon_file.is_none() {
            app.icon_file = merged
                .get(&app.id)
                .and_then(|running| running.icon_file.clone());
        }
        merged.insert(app.id.clone(), app);
    }

    merged.into_values().collect()
}

/// One row per app, where a Store or Squirrel app can have a row per version.
///
/// An excluded app shows the ids in the settings, all of them and only those: an exclusion is never
/// hidden, and removing what is shown removes it for good. An id that no row has exactly (another
/// case, a version never seen) gets a copy of the app's row. Any other app shows the running
/// version, else the one used last.
fn pick_rows(
    rows: Vec<ClipboardApp>,
    running_ids: &HashSet<String>,
    excluded_ids: &[String],
) -> Vec<ClipboardApp> {
    let mut groups: HashMap<(bool, String), Vec<ClipboardApp>> = HashMap::new();
    for app in rows {
        let key = app_match_key(app.platform, &app.id);
        groups
            .entry((app.platform == Platform::Windows, key))
            .or_default()
            .push(app);
    }

    let mut picked = Vec::with_capacity(groups.len());
    for ((_, key), group) in groups {
        let Some(best) = group
            .iter()
            .max_by_key(|app| (running_ids.contains(&app.id), app.updated_at, &app.id))
        else {
            continue;
        };
        let excluded: Vec<ClipboardApp> = excluded_ids
            .iter()
            .filter(|id| app_match_key(best.platform, id) == key)
            .map(|id| {
                let row = group.iter().find(|app| app.id == **id).unwrap_or(best);

                ClipboardApp {
                    id: id.clone(),
                    ..row.clone()
                }
            })
            .collect();

        if excluded.is_empty() {
            picked.push(best.clone());
        } else {
            picked.extend(excluded);
        }
    }

    picked
}

/// Builds a source app from a path the user picked and writes it to the registry.
pub async fn add_app_from_path(registry: AppsRegistry, path: String) -> Result<ClipboardApp> {
    #[cfg(target_os = "macos")]
    {
        let meta = tauri::async_runtime::spawn_blocking(move || {
            macos::app_meta_from_path(&PathBuf::from(path))
        })
        .await
        .map_err(|err| AppError::Other(anyhow!("app add task join failed: {err}")))??;
        let mut apps = upsert_metas(&registry, vec![meta]).await?;

        apps.pop()
            .ok_or_else(|| AppError::Clipboard("app metadata is empty".to_owned()))
    }
    #[cfg(target_os = "windows")]
    {
        windows::add_app_from_path(registry, PathBuf::from(path)).await
    }
}

/// Deletes source apps no history item refers to, and drops them from the registry cache.
pub async fn delete_unreferenced_apps(
    registry: AppsRegistry,
    ids: Vec<String>,
) -> Result<Vec<String>> {
    let pool = registry.pool().await;
    let deleted = apps::delete_unreferenced_apps(&pool, &ids).await?;

    for id in &deleted {
        registry.remove_from_cache(id);
    }

    Ok(deleted)
}

/// Refreshes the running user apps and returns the apps found this time.
#[cfg(target_os = "macos")]
async fn running_apps(registry: &AppsRegistry) -> Result<Vec<ClipboardApp>> {
    let metas = tauri::async_runtime::spawn_blocking(macos::running_app_metas)
        .await
        .map_err(|err| AppError::Other(anyhow!("running app refresh task join failed: {err}")))?;

    Ok(materialize_metas(registry, metas))
}

/// Fills in app info for a batch of app ids; returns the apps that could be materialized.
#[cfg(target_os = "macos")]
pub async fn add_apps_from_ids(
    registry: AppsRegistry,
    ids: Vec<String>,
) -> Result<Vec<ClipboardApp>> {
    let metas = tauri::async_runtime::spawn_blocking(move || {
        ids.into_iter()
            .filter_map(|id| macos::app_meta_from_id(&id))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|err| AppError::Other(anyhow!("app lookup task join failed: {err}")))?;

    upsert_metas(&registry, metas).await
}

/// Turns metadata into app records, writes them to the memory cache and extracts their icons.
#[cfg(target_os = "macos")]
fn materialize_metas(registry: &AppsRegistry, metas: Vec<ScannedAppMeta>) -> Vec<ClipboardApp> {
    let now = Utc::now();
    let mut apps_out = Vec::with_capacity(metas.len());

    for meta in metas {
        let existing_icon = registry.get(&meta.id).and_then(|app| app.icon_file);
        let icon_file = existing_icon.or_else(|| {
            let png = super::icon::icon_png(meta.path.as_deref()?, None)?;

            registry.store_icon(&meta.id, &png)
        });
        let app = ClipboardApp {
            id: meta.id,
            name: meta.name,
            icon_file,
            platform: Platform::Macos,
            created_at: now,
            updated_at: now,
        };
        registry.insert_into_cache(app.clone());
        apps_out.push(app);
    }

    apps_out
}

/// Writes metadata to the DB and the cache.
#[cfg(target_os = "macos")]
async fn upsert_metas(
    registry: &AppsRegistry,
    metas: Vec<ScannedAppMeta>,
) -> Result<Vec<ClipboardApp>> {
    let apps = materialize_metas(registry, metas);
    let pool = registry.pool().await;

    for app in &apps {
        apps::upsert_app(&pool, app).await?;
    }

    Ok(apps)
}

#[cfg(target_os = "macos")]
pub struct ScannedAppMeta {
    pub id: String,
    pub name: String,
    pub path: Option<PathBuf>,
}

fn validate_existing_path(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err(AppError::Clipboard("app path does not exist".to_owned()));
    }

    Ok(())
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{validate_existing_path, ScannedAppMeta};
    use crate::core::{AppError, Result};
    use objc2::msg_send;
    use objc2::rc::{autoreleasepool, Retained};
    use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
    use objc2_foundation::{NSString, NSURL};
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    pub fn running_app_metas() -> Vec<ScannedAppMeta> {
        autoreleasepool(|_| {
            let workspace = NSWorkspace::sharedWorkspace();
            let apps = workspace.runningApplications();
            let mut out = Vec::new();
            let mut seen = HashSet::new();

            for app in apps.iter() {
                if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
                    continue;
                }
                let Some(id) = app.bundleIdentifier().map(|s| s.to_string()) else {
                    continue;
                };
                if !seen.insert(id.clone()) {
                    continue;
                }
                let name = app
                    .localizedName()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| id.clone());
                let path = unsafe { bundle_path(&app) };

                out.push(ScannedAppMeta { id, name, path });
            }

            out
        })
    }

    pub fn app_meta_from_path(path: &Path) -> Result<ScannedAppMeta> {
        validate_existing_path(path)?;
        if path.extension().and_then(|s| s.to_str()) != Some("app") {
            return Err(AppError::Clipboard(
                "please choose a macOS app bundle".to_owned(),
            ));
        }

        scan_app_bundle(path)
            .ok_or_else(|| AppError::Clipboard("app bundle metadata is invalid".to_owned()))
    }

    pub fn app_meta_from_id(id: &str) -> Option<ScannedAppMeta> {
        for path in known_app_bundle_paths(id) {
            if let Some(meta) = scan_app_bundle(&path) {
                return Some(meta);
            }
        }

        None
    }

    fn scan_app_bundle(path: &Path) -> Option<ScannedAppMeta> {
        let info_path = path.join("Contents/Info.plist");
        let info = match plist::Value::from_file(&info_path) {
            Ok(value) => value,
            Err(err) => {
                log::debug!("app meta: parse {} failed: {err}", info_path.display());
                return None;
            }
        };
        let dict = info.as_dictionary()?;
        let id = dict.get("CFBundleIdentifier")?.as_string()?.to_owned();

        let fallback_name = dict
            .get("CFBundleDisplayName")
            .and_then(|v| v.as_string())
            .or_else(|| dict.get("CFBundleName").and_then(|v| v.as_string()))
            .map(str::to_owned)
            .unwrap_or_else(|| {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&id)
                    .to_owned()
            });
        let name = localized_bundle_name(path).unwrap_or(fallback_name);

        Some(ScannedAppMeta {
            id,
            name,
            path: Some(path.to_path_buf()),
        })
    }

    /// Gets the .app path through NSRunningApplication.bundleURL.
    unsafe fn bundle_path(app: &NSRunningApplication) -> Option<PathBuf> {
        let url: Option<Retained<NSURL>> = msg_send![app, bundleURL];
        let url = url?;
        let path: Option<Retained<NSString>> = msg_send![&*url, path];
        Some(PathBuf::from(path?.to_string()))
    }

    /// The localized name Finder shows, or None when it is not available.
    fn localized_bundle_name(path: &Path) -> Option<String> {
        let output = std::process::Command::new("/usr/bin/mdls")
            .args(["-name", "kMDItemDisplayName", "-raw"])
            .arg(path)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let raw = String::from_utf8_lossy(&output.stdout);
        let text = raw.trim().trim_end_matches('\0').trim();
        if text.is_empty() || text == "(null)" {
            return None;
        }
        let cleaned = text.strip_suffix(".app").unwrap_or(text);
        if cleaned.is_empty() {
            None
        } else {
            Some(cleaned.to_owned())
        }
    }

    fn known_app_bundle_paths(id: &str) -> Vec<PathBuf> {
        if let Some(path) = path_from_spotlight(id) {
            return vec![path];
        }

        match id {
            "com.apple.keychainaccess" => {
                vec![PathBuf::from(
                    "/System/Library/CoreServices/Applications/Keychain Access.app",
                )]
            }
            "com.apple.Passwords" => vec![PathBuf::from("/System/Applications/Passwords.app")],
            _ => Vec::new(),
        }
    }

    fn path_from_spotlight(id: &str) -> Option<PathBuf> {
        let query = format!("kMDItemCFBundleIdentifier == \"{id}\"");
        let output = std::process::Command::new("/usr/bin/mdfind")
            .arg(query)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }

        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(PathBuf::from)
            .find(|path| path.extension().and_then(|s| s.to_str()) == Some("app"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn passwords_app_uses_localized_name() {
            let path = std::path::PathBuf::from("/System/Applications/Passwords.app");
            if !path.exists() {
                eprintln!("skip: Passwords.app not present");
                return;
            }
            let localized = localized_bundle_name(&path);
            println!("Passwords localized: {localized:?}");
            assert!(localized.is_some());
        }

        #[test]
        fn keychain_access_can_be_found_by_bundle_id() {
            let Some(meta) = app_meta_from_id("com.apple.keychainaccess") else {
                eprintln!("skip: Keychain Access.app not indexed");
                return;
            };
            let Some(path) = meta.path else {
                panic!("expected Keychain Access path");
            };

            let png = crate::clipboard::icon_png(&path, None).expect("expected app icon");

            assert_eq!(meta.id, "com.apple.keychainaccess");
            assert!(png.len() > 100);
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use anyhow::anyhow;
    use chrono::Utc;
    use tokio::time::timeout;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, TRUE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, IsWindowVisible,
    };

    use super::{validate_existing_path, AppsRegistry};
    use crate::clipboard::app_identity::{self, AppIdentity};
    use crate::core::sync::RwLockExt;
    use crate::core::{AppError, Result};
    use crate::db::apps;
    use crate::db::models::{ClipboardApp, Platform};
    use crate::db::pinboard_rules::app_match_key;
    use crate::i18n::commands::Key;

    /// The updater Squirrel puts at the root of an app, next to its version folders.
    const SQUIRREL_UPDATER: &str = "Update.exe";

    /// How long a copy waits for the name and the icon of its app. The shell can hang, for example
    /// on an exe in a network folder that is gone; the copy must be stored anyway.
    const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(3);

    impl AppsRegistry {
        /// The app a copy came from, ready to store. The first copy of each app in a run reads its
        /// name and icon; the others use the cached row.
        pub(in crate::clipboard) async fn source_app(
            &self,
            id: String,
            aumid: Option<String>,
        ) -> ClipboardApp {
            let _turn = self.capture_turn.lock().await;
            if let Some(app) = self.described(&id) {
                return app;
            }

            // Its own task: past the timeout it goes on, and its result still replaces the fallback.
            let registry = self.clone();
            let app_id = id.clone();
            let reading = tauri::async_runtime::spawn(async move {
                let reader = registry.clone();
                let app = tauri::async_runtime::spawn_blocking(move || {
                    reader.describe(&app_id, aumid.as_deref())
                })
                .await
                .ok()?;
                registry.settle(&app).await;

                Some(app)
            });
            if let Ok(Ok(Some(app))) = timeout(DESCRIBE_TIMEOUT, reading).await {
                return app;
            }

            log::warn!("source app: name and icon could not be read in time");
            let mut cache = self.cache.write_or_recover();
            // It may have been read just after the timeout.
            if let Some(app) = cache
                .described(Platform::Windows, &id)
                .or_else(|| cache.use_known(Platform::Windows, &id))
            {
                return app;
            }
            let app = app_row(&id, app_identity::exe_name(&id), None);
            cache.use_fallback(app.clone());

            app
        }

        fn described(&self, id: &str) -> Option<ClipboardApp> {
            self.cache
                .read_or_recover()
                .described(Platform::Windows, id)
        }

        /// Reads the name and the icon of an app; a failed icon keeps the known one. Blocks.
        fn describe(&self, id: &str, aumid: Option<&str>) -> ClipboardApp {
            let description = app_identity::describe(id, aumid);
            let icon_file = description
                .icon_png
                .and_then(|png| self.store_icon(id, &png))
                .or_else(|| {
                    self.cache
                        .read_or_recover()
                        .known_icon(Platform::Windows, id)
                });

            app_row(id, description.name, icon_file)
        }

        /// Keeps a description for the rest of the run and passes it on to the stored rows of the
        /// same app.
        async fn settle(&self, app: &ClipboardApp) {
            self.cache.write_or_recover().set_described(app);
            if let Err(err) = apps::refresh_same_app(&self.pool().await, app).await {
                log::warn!("source app: refreshing its stored rows failed: {err}");
            }
        }
    }

    fn app_row(id: &str, name: String, icon_file: Option<String>) -> ClipboardApp {
        let now = Utc::now();

        ClipboardApp {
            id: id.to_owned(),
            name,
            icon_file,
            platform: Platform::Windows,
            created_at: now,
            updated_at: now,
        }
    }

    /// The apps with a visible titled window. They go into the cache, not into the database.
    pub(super) async fn running_apps(registry: &AppsRegistry) -> Result<Vec<ClipboardApp>> {
        let reader = registry.clone();
        let (known, read) = tauri::async_runtime::spawn_blocking(move || {
            let (mut known, mut read) = (Vec::new(), Vec::new());
            for app in running_identities() {
                match reader.described(&app.id) {
                    Some(app) => known.push(app),
                    None => read.push(reader.describe(&app.id, app.aumid.as_deref())),
                }
            }

            (known, read)
        })
        .await
        .map_err(|err| AppError::Other(anyhow!("running app refresh task join failed: {err}")))?;

        for app in &read {
            registry.settle(app).await;
        }

        Ok(known.into_iter().chain(read).collect())
    }

    /// Adds a row for each excluded app that no row stands for: one excluded before its first copy
    /// is stored nowhere else, and would be missing from the list while it is not running.
    ///
    /// Only an exe on a drive is read for its name and icon. A network path can come from an
    /// imported backup, and opening it would contact that server.
    pub(super) async fn with_unknown_exclusions(
        registry: &AppsRegistry,
        mut rows: Vec<ClipboardApp>,
        excluded_ids: &[String],
    ) -> Result<Vec<ClipboardApp>> {
        let keys: HashSet<String> = rows
            .iter()
            .filter(|app| app.platform == Platform::Windows)
            .map(|app| app_match_key(Platform::Windows, &app.id))
            .collect();
        let unknown: Vec<String> = excluded_ids
            .iter()
            .filter(|id| id.contains('\\'))
            .filter(|id| !keys.contains(&app_match_key(Platform::Windows, id)))
            .cloned()
            .collect();
        if unknown.is_empty() {
            return Ok(rows);
        }

        let registry = registry.clone();
        let added = tauri::async_runtime::spawn_blocking(move || {
            unknown
                .into_iter()
                .map(|id| {
                    if let Some(app) = registry.get(&id) {
                        return app;
                    }
                    if !is_drive_path(&id) {
                        return app_row(&id, app_identity::exe_name(&id), None);
                    }
                    let app = registry.describe(&id, None);
                    registry.insert_into_cache(app.clone());

                    app
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|err| AppError::Other(anyhow!("excluded app task join failed: {err}")))?;
        rows.extend(added);

        Ok(rows)
    }

    fn is_drive_path(id: &str) -> bool {
        matches!(id.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic())
    }

    /// Stores an exe the user picked. Without its process the AUMID is unknown, so it is not marked
    /// as described: the first copy from it reads the name again.
    pub(super) async fn add_app_from_path(
        registry: AppsRegistry,
        path: PathBuf,
    ) -> Result<ClipboardApp> {
        let reader = registry.clone();
        let app = tauri::async_runtime::spawn_blocking(move || {
            let id = exe_id(&path)?;

            Ok::<_, AppError>(
                reader
                    .described(&id)
                    .unwrap_or_else(|| reader.describe(&id, None)),
            )
        })
        .await
        .map_err(|err| AppError::Other(anyhow!("app add task join failed: {err}")))??;

        registry.insert_into_cache(app.clone());
        apps::upsert_app(&registry.pool().await, &app).await?;

        Ok(app)
    }

    /// Checks that a path is an exe and returns its id, the resolved absolute path. A Squirrel
    /// launcher gives the id of the exe it starts ([`squirrel_app_exe`]).
    fn exe_id(path: &Path) -> Result<String> {
        validate_existing_path(path)?;
        let is_exe = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
        if !is_exe {
            return Err(AppError::Clipboard(
                "please choose a Windows executable".to_owned(),
            ));
        }

        let path = canonical(path)?;
        let path = squirrel_app_exe(&path)?.unwrap_or(path);

        Ok(without_verbatim_prefix(&path.to_string_lossy()))
    }

    fn canonical(path: &Path) -> Result<PathBuf> {
        path.canonicalize()
            .map_err(|_| AppError::Clipboard("app path cannot be resolved".to_owned()))
    }

    /// The exe that really runs when the canonical `exe` is a launcher of an app installed by
    /// Squirrel, canonical too; `None` keeps `exe` as it is. A launcher never owns a window, so an
    /// exclusion or a rule on it would never apply.
    ///
    /// A folder with `Update.exe` and `app-<version>` folders is the root of such an app. Another
    /// exe at the root is a stub that starts the same file in the newest version folder, so it
    /// becomes that file. Which version is picked changes only the name and icon read: every
    /// version folder gives the same comparison key. `Update.exe` starts the exe its shortcut
    /// names, which the file alone does not tell; it is refused, like a root exe that no version
    /// folder has or one that leads out of the root through a link.
    fn squirrel_app_exe(exe: &Path) -> Result<Option<PathBuf>> {
        let (Some(root), Some(file)) = (exe.parent(), exe.file_name()) else {
            return Ok(None);
        };
        if !root.join(SQUIRREL_UPDATER).is_file() {
            return Ok(None);
        }
        let versions = squirrel_version_folders(root)?;
        if versions.is_empty() {
            return Ok(None);
        }
        let refused = || AppError::user(Key::AppPickedLauncher);
        if file.eq_ignore_ascii_case(SQUIRREL_UPDATER) {
            return Err(refused());
        }

        let (_, folder) = versions
            .iter()
            .filter(|(_, folder)| folder.join(file).is_file())
            .max_by(|(a, _), (b, _)| {
                (app_identity::squirrel_version(a), a).cmp(&(app_identity::squirrel_version(b), b))
            })
            .ok_or_else(refused)?;
        let app_exe = canonical(&folder.join(file))?;
        if !app_exe.starts_with(root) {
            return Err(refused());
        }

        Ok(Some(app_exe))
    }

    /// The `app-<version>` folders in `root`, with their names. A folder that cannot be listed is
    /// an error: going on would store the launcher, which silently never applies.
    fn squirrel_version_folders(root: &Path) -> Result<Vec<(String, PathBuf)>> {
        let mut folders = Vec::new();
        for entry in std::fs::read_dir(root).map_err(AppError::clipboard)? {
            let entry = entry.map_err(AppError::clipboard)?;
            // Version folder names are ASCII: a name that is not UTF-8 is not one.
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let folder = entry.path();
            if app_identity::squirrel_version(&name).is_some() && folder.is_dir() {
                folders.push((name, folder));
            }
        }

        Ok(folders)
    }

    /// Converts Windows verbatim paths back to paths accepted by Shell icon APIs.
    fn without_verbatim_prefix(path: &str) -> String {
        if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{rest}");
        }

        path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
    }

    /// The apps of the visible windows with a title, each once.
    fn running_identities() -> Vec<AppIdentity> {
        unsafe extern "system" fn visit(hwnd: HWND, windows: LPARAM) -> BOOL {
            // SAFETY: `running_identities` passes its own vector, alive during the enumeration.
            let windows = unsafe { &mut *(windows.0 as *mut Vec<HWND>) };
            // SAFETY: both calls accept any window handle.
            if unsafe { IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 } {
                windows.push(hwnd);
            }

            TRUE
        }

        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: the callback runs only during this call, on this thread.
        let listed =
            unsafe { EnumWindows(Some(visit), LPARAM(&mut windows as *mut Vec<HWND> as isize)) };
        if let Err(err) = listed {
            log::warn!("running apps: listing the windows failed: {err}");
        }

        let mut seen = HashSet::new();
        windows
            .into_iter()
            .filter_map(app_identity::from_window)
            .filter(|app| seen.insert(app.id.clone()))
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_drive_paths_are_opened() {
            assert!(is_drive_path(r"C:\Tools\app.exe"));
            assert!(!is_drive_path(r"\\server\share\app.exe"));
            assert!(!is_drive_path(r"\\?\UNC\server\share\app.exe"));
            assert!(!is_drive_path("app.exe"));
        }

        #[test]
        fn a_picked_exe_gets_a_plain_absolute_id() {
            let id = exe_id(Path::new(r"c:\windows\EXPLORER.exe")).unwrap();

            assert!(id.eq_ignore_ascii_case(r"C:\Windows\explorer.exe"), "{id}");
            assert!(exe_id(Path::new(r"C:\Windows\win.ini")).is_err());
            assert!(exe_id(Path::new(r"C:\no\such.exe")).is_err());
        }

        /// A new temporary folder holding `entries`: empty files, or folders when they end in `\`.
        fn layout(entries: &[&str]) -> tempfile::TempDir {
            let root = tempfile::tempdir().unwrap();
            for entry in entries {
                let path = root.path().join(entry.trim_end_matches('\\'));
                if entry.ends_with('\\') {
                    std::fs::create_dir_all(&path).unwrap();
                } else {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(&path, b"").unwrap();
                }
            }

            root
        }

        /// The id of `entry` under `root` as it is, without any launcher resolution.
        fn plain_id(root: &tempfile::TempDir, entry: &str) -> String {
            let path = root.path().join(entry).canonicalize().unwrap();
            without_verbatim_prefix(&path.to_string_lossy())
        }

        fn is_launcher_error(result: Result<String>) -> bool {
            let launcher = crate::i18n::text(crate::i18n::commands::Key::AppPickedLauncher);
            matches!(result, Err(AppError::Clipboard(message)) if message == launcher)
        }

        #[test]
        fn a_squirrel_launcher_gets_the_newest_version_of_its_exe() {
            let root = layout(&[
                r"Figma\Figma.exe",
                r"Figma\Update.exe",
                r"Figma\packages\",
                r"Figma\app-1.9.0\Figma.exe",
                r"Figma\app-1.10.0\Figma.exe",
                r"Figma\app-1.10.0-beta1\Figma.exe",
                r"Figma\app-1.11.0\squirrel.exe",
                r"Figma\app-2\Figma.exe",
            ]);

            let id = exe_id(&root.path().join(r"Figma\Figma.exe")).unwrap();

            assert_eq!(id, plain_id(&root, r"Figma\app-1.10.0\Figma.exe"));
        }

        #[test]
        fn a_squirrel_launcher_resolves_whatever_the_case_of_its_name() {
            let root = layout(&[
                r"Slack\SLACK.exe",
                r"Slack\update.EXE",
                r"Slack\APP-4.41.105\slack.exe",
            ]);

            let id = exe_id(&root.path().join(r"Slack\SLACK.exe")).unwrap();

            assert_eq!(id, plain_id(&root, r"Slack\APP-4.41.105\slack.exe"));
        }

        #[test]
        fn a_version_folder_that_leads_out_of_the_app_is_refused() {
            let root = layout(&[r"Draw\Draw.exe", r"Draw\Update.exe", r"Elsewhere\Draw.exe"]);
            let junction = root.path().join(r"Draw\app-1.0.0");
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&junction)
                .arg(root.path().join("Elsewhere"))
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");

            assert!(is_launcher_error(exe_id(
                &root.path().join(r"Draw\Draw.exe")
            )));
        }

        #[test]
        fn the_squirrel_updater_and_a_launcher_without_its_exe_are_refused() {
            let root = layout(&[
                r"Discord\Discord.exe",
                r"Discord\Update.exe",
                r"Discord\Helper.exe",
                r"Discord\app-1.0.9265\Discord.exe",
            ]);

            assert!(is_launcher_error(exe_id(
                &root.path().join(r"Discord\Update.exe")
            )));
            assert!(is_launcher_error(exe_id(
                &root.path().join(r"Discord\Helper.exe")
            )));
        }

        #[test]
        fn an_exe_next_to_folders_that_are_not_squirrel_versions_keeps_its_path() {
            let root = layout(&[
                r"Tools\tool.exe",
                r"Tools\app-1.2.3\tool.exe",
                r"Kit\tool.exe",
                r"Kit\Update.exe",
                r"Kit\app\tool.exe",
                r"Kit\app-2\tool.exe",
                r"Kit\apps-1.2\tool.exe",
                r"Kit\app-1.2.3.exe",
            ]);

            for entry in [r"Tools\tool.exe", r"Kit\tool.exe", r"Kit\Update.exe"] {
                let id = exe_id(&root.path().join(entry)).unwrap();
                assert_eq!(id, plain_id(&root, entry), "{entry}");
            }
        }

        #[test]
        fn an_app_with_an_updater_and_no_version_folder_keeps_its_path() {
            let root = layout(&[
                r"App\App.exe",
                r"App\Update.exe",
                r"App\packages\",
                r"App\app-1.2.3",
            ]);

            for entry in [r"App\App.exe", r"App\Update.exe"] {
                let id = exe_id(&root.path().join(entry)).unwrap();
                assert_eq!(id, plain_id(&root, entry), "{entry}");
            }
        }

        #[test]
        fn an_exe_inside_a_version_folder_keeps_its_path() {
            let root = layout(&[
                r"Discord\Discord.exe",
                r"Discord\Update.exe",
                r"Discord\app-1.0.9265\Discord.exe",
            ]);
            let entry = r"Discord\app-1.0.9265\Discord.exe";

            let id = exe_id(&root.path().join(entry)).unwrap();

            assert_eq!(id, plain_id(&root, entry));
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;

    use super::*;

    const V1: &str = r"C:\Program Files\WindowsApps\Teams_1.0.0.0_x64__8wekyb3d8bbwe\teams.exe";
    const V2: &str = r"C:\Program Files\WindowsApps\Teams_2.0.0.0_x64__8wekyb3d8bbwe\teams.exe";
    const V3: &str = r"C:\Program Files\WindowsApps\Teams_3.0.0.0_x64__8wekyb3d8bbwe\teams.exe";
    const OTHER: &str = r"C:\Tools\other.exe";

    fn row(id: &str, used: i64) -> ClipboardApp {
        let at = DateTime::from_timestamp(1_700_000_000 + used, 0).unwrap();

        ClipboardApp {
            id: id.to_owned(),
            name: "teams".to_owned(),
            icon_file: Some("old.png".to_owned()),
            platform: Platform::Windows,
            created_at: at,
            updated_at: at,
        }
    }

    fn picked(running: &[&str], excluded: &[&str]) -> Vec<String> {
        let running = running.iter().map(|id| id.to_string()).collect();
        let excluded: Vec<String> = excluded.iter().map(|id| id.to_string()).collect();
        let rows = vec![row(V1, 1), row(V2, 2), row(OTHER, 0)];
        let mut ids: Vec<String> = pick_rows(rows, &running, &excluded)
            .into_iter()
            .map(|app| app.id)
            .collect();
        ids.sort();

        ids
    }

    #[test]
    fn the_picker_shows_one_version_unless_some_are_excluded() {
        assert_eq!(picked(&[], &[]), [V2, OTHER]);
        assert_eq!(picked(&[V1], &[]), [V1, OTHER]);
        assert_eq!(picked(&[V2], &[V1]), [V1, OTHER]);
        assert_eq!(picked(&[V2], &[V1, V2]), [V1, V2, OTHER]);
    }

    #[test]
    fn the_picker_groups_the_version_folders_of_a_squirrel_app() {
        let old = r"C:\Users\test\AppData\Local\Draw\app-1.9.0\Draw.exe";
        let new = r"C:\Users\test\AppData\Local\Draw\app-1.10.0\Draw.exe";
        let other = r"C:\Users\test\AppData\Local\Paint\app-1.9.0\Draw.exe";
        let picked = |excluded: &[String]| {
            let rows = vec![row(old, 1), row(new, 2), row(other, 0)];
            let mut ids: Vec<String> = pick_rows(rows, &HashSet::new(), excluded)
                .into_iter()
                .map(|app| app.id)
                .collect();
            ids.sort();

            ids
        };

        assert_eq!(picked(&[]), [new, other]);
        assert_eq!(picked(&[old.to_owned()]), [old, other]);
    }

    #[test]
    fn the_picker_shows_an_excluded_id_that_has_no_row_of_its_own() {
        assert_eq!(picked(&[V2], &[V3]), [V3, OTHER]);
        let lowercase = OTHER.to_lowercase();
        assert_eq!(picked(&[], &[&lowercase]), [V2, lowercase.as_str()]);
    }

    #[test]
    fn an_app_is_described_once_per_run_and_again_after_an_update() {
        let mut cache = AppCache::default();
        cache.replace_all(vec![row(V1, 1), row(OTHER, 0)]);
        // A row loaded from the database is not a description of this run.
        assert!(cache.described(Platform::Windows, V1).is_none());

        let mut described = row(V1, 2);
        described.name = "Microsoft Teams".to_owned();
        cache.set_described(&described);
        assert_eq!(
            cache.described(Platform::Windows, V1).unwrap().name,
            "Microsoft Teams"
        );
        assert!(cache.described(Platform::Windows, V2).is_none());
        assert!(cache.described(Platform::Windows, OTHER).is_none());

        cache.replace_all(vec![row(V1, 1)]);
        assert!(cache.described(Platform::Windows, V1).is_none());
    }

    #[test]
    fn older_versions_take_the_name_and_keep_the_icon_when_the_new_one_fails() {
        let mut cache = AppCache::default();
        cache.replace_all(vec![row(V1, 1), row(OTHER, 0)]);
        assert_eq!(
            cache.known_icon(Platform::Windows, V2).as_deref(),
            Some("old.png")
        );

        let mut new = row(V2, 2);
        new.name = "Microsoft Teams".to_owned();
        new.icon_file = None;
        cache.set_described(&new);
        assert_eq!(cache.apps[V1].name, "Microsoft Teams");
        assert_eq!(cache.apps[V1].icon_file.as_deref(), Some("old.png"));
        assert_eq!(cache.apps[OTHER].name, "teams");
    }

    #[test]
    fn a_failed_reading_borrows_the_known_name_and_changes_no_other_row() {
        let mut cache = AppCache::default();
        let mut known = row(V1, 1);
        known.name = "Microsoft Teams".to_owned();
        cache.replace_all(vec![known.clone()]);

        let fallback = cache.use_known(Platform::Windows, V2).unwrap();
        assert_eq!(fallback.id, V2);
        assert_eq!(fallback.name, "Microsoft Teams");
        assert_eq!(cache.apps[V1].name, known.name);
        // Not read again at every copy.
        assert!(cache.described(Platform::Windows, V2).is_some());

        assert!(cache.use_known(Platform::Windows, OTHER).is_none());
        cache.use_fallback(row(OTHER, 0));
        assert!(cache.described(Platform::Windows, OTHER).is_some());
    }
}
