//! Rich previews for copied links: title, image and icon of the page, like Paste.
//!
//! A preview is requested when a link is captured and when a link card without one is shown. The
//! fetch runs in the background (see `fetch` and `policy` for what may be contacted); results are
//! stored once per URL in `link_previews`, files under `resources/link-previews`, and the shelf is
//! told with `link-preview://updated` so it reloads the card.

pub mod fetch;
pub mod html;
pub mod policy;
pub mod sniff;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{Duration as ChronoDuration, Utc};
use serde_json::json;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Semaphore;
use url::Url;

use crate::db::link_previews::{self, NewPreview};
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind, LinkPreviewView};
use crate::settings::SettingsStore;

pub const LINK_PREVIEW_UPDATED_EVENT: &str = "link-preview://updated";

const PREVIEWS_DIR: &str = "link-previews";
/// A failed URL is not retried before this.
const RETRY_AFTER_HOURS: i64 = 24;
/// At most this many pages are fetched at the same time.
const MAX_PARALLEL_FETCHES: usize = 2;

fn in_flight() -> &'static Mutex<HashSet<String>> {
    static IN_FLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    IN_FLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
}

fn permits() -> &'static Arc<Semaphore> {
    static PERMITS: OnceLock<Arc<Semaphore>> = OnceLock::new();
    PERMITS.get_or_init(|| Arc::new(Semaphore::new(MAX_PARALLEL_FETCHES)))
}

/// Directory of preview files under the current data root.
pub fn previews_dir(app: &AppHandle) -> crate::core::Result<PathBuf> {
    Ok(crate::core::paths::resources_dir(app)?.join(PREVIEWS_DIR))
}

/// Link items that may get a preview: plain links, not sensitive.
fn wants_preview(item: &ClipboardItem) -> bool {
    item.kind == ClipboardKind::Text
        && item.sub_kind == Some(ClipboardSubKind::Url)
        && !item.is_sensitive
}

fn previews_enabled(app: &AppHandle) -> bool {
    app.try_state::<SettingsStore>()
        .is_some_and(|store| store.snapshot().clipboard.link_preview.enabled)
}

/// Attaches the stored preview to a link item; when there is none (or an old failure), queues a
/// fetch. Never fails the caller: problems are logged.
pub async fn attach(app: &AppHandle, pool: &SqlitePool, item: &mut ClipboardItem) {
    if !wants_preview(item) {
        return;
    }

    let hash = link_previews::url_hash(&item.content);
    let row = match link_previews::find_preview(pool, &hash).await {
        Ok(row) => row,
        Err(err) => {
            log::warn!("read link preview failed: {err}");
            return;
        }
    };

    match row {
        Some(row) if row.status == "ok" => {
            let dir = previews_dir(app).ok();
            let path = |file: &Option<String>| {
                file.as_ref()
                    .zip(dir.as_ref())
                    .map(|(file, dir)| dir.join(file).to_string_lossy().into_owned())
            };
            item.link_preview = Some(LinkPreviewView {
                title: row.title.clone(),
                site_name: row.site_name.clone(),
                image_path: path(&row.image_file),
                icon_path: path(&row.icon_file),
            });
        }
        Some(row) if Utc::now() - row.fetched_at < ChronoDuration::hours(RETRY_AFTER_HOURS) => {}
        _ => request(app, item),
    }
}

/// Queues a background fetch for a link item, unless previews are off, the item is not eligible,
/// the address is local, or the same URL is already being fetched.
pub fn request(app: &AppHandle, item: &ClipboardItem) {
    if !wants_preview(item) || !previews_enabled(app) {
        return;
    }
    let Ok(url) = Url::parse(item.content.trim()) else {
        return;
    };
    if !policy::is_url_allowed(&url) {
        return;
    }

    let hash = link_previews::url_hash(url.as_str());
    if !in_flight()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(hash.clone())
    {
        return;
    }

    let app = app.clone();
    let raw_url = item.content.trim().to_owned();
    tauri::async_runtime::spawn(async move {
        let _permit = permits().acquire().await;
        if let Err(err) = fetch_and_store(&app, &raw_url, &url).await {
            log::debug!("link preview failed: {err}");
        }
        in_flight()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&hash);
    });
}

async fn fetch_and_store(app: &AppHandle, raw_url: &str, url: &Url) -> anyhow::Result<()> {
    let Some(db) = app.try_state::<crate::db::DatabaseState>() else {
        return Ok(());
    };
    let pool = db.pool().await;
    let now = Utc::now();

    let fetched = match fetch::fetch(url).await {
        Ok(fetched) => fetched,
        Err(err) => {
            link_previews::mark_failed(&pool, raw_url, now).await?;
            return Err(err);
        }
    };

    let dir = previews_dir(app)?;
    std::fs::create_dir_all(&dir)?;
    let hash = link_previews::url_hash(raw_url);
    let save = |suffix: &str, file: Option<(Vec<u8>, &'static str)>| -> Option<String> {
        let (bytes, extension) = file?;
        let name = format!("{hash}{suffix}.{extension}");
        match std::fs::write(dir.join(&name), bytes) {
            Ok(()) => Some(name),
            Err(err) => {
                log::warn!("save link preview file failed: {err}");
                None
            }
        }
    };
    let image_file = save("", fetched.image);
    let icon_file = save("-icon", fetched.icon);

    let metadata = fetched.metadata;
    if metadata.title.is_none() && image_file.is_none() {
        link_previews::mark_failed(&pool, raw_url, now).await?;
        forget(app, &pool, raw_url).await;
        return Ok(());
    }

    link_previews::save_preview(
        &pool,
        &NewPreview {
            url: raw_url,
            title: metadata.title,
            description: metadata.description,
            site_name: metadata.site_name,
            image_file,
            icon_file,
        },
        now,
    )
    .await?;
    // The link may have been deleted while the page was loading: its preview must not outlive it.
    forget(app, &pool, raw_url).await;

    if let Err(err) = app.emit(LINK_PREVIEW_UPDATED_EVENT, json!({ "urlHash": hash })) {
        log::warn!("emit {LINK_PREVIEW_UPDATED_EVENT} failed: {err}");
    }
    Ok(())
}

/// Drops the preview of a deleted link and its files, unless another item still has the link.
pub async fn forget(app: &AppHandle, pool: &SqlitePool, url: &str) {
    match link_previews::delete_if_unused(pool, url).await {
        Ok(files) => remove_files(app, &files),
        Err(err) => log::warn!("drop link preview failed: {err}"),
    }
}

/// Drops the previews of every link no longer in the history and their files; run after bulk
/// deletes (history cleanup, clear) so their previews do not wait for the next launch.
pub async fn prune(app: &AppHandle, pool: &SqlitePool) -> bool {
    match link_previews::delete_unused(pool).await {
        Ok(files) => {
            remove_files(app, &files);
            true
        }
        Err(err) => {
            log::warn!("link preview prune failed: {err}");
            false
        }
    }
}

fn remove_files(app: &AppHandle, files: &[String]) {
    if files.is_empty() {
        return;
    }
    let dir = match previews_dir(app) {
        Ok(dir) => dir,
        Err(err) => {
            log::warn!("remove link preview files skipped: {err}");
            return;
        }
    };
    for name in files {
        // Names come from the database: only a plain file name inside the previews folder.
        if std::path::Path::new(name).file_name() != Some(std::ffi::OsStr::new(name)) {
            log::warn!("skip unexpected link preview file name {name:?}");
            continue;
        }
        match std::fs::remove_file(dir.join(name)) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => log::warn!("remove link preview file {name} failed: {err}"),
        }
    }
}

/// Startup cleanup: drops previews of links no longer in the history and files no row uses.
pub async fn sweep(app: &AppHandle, pool: &SqlitePool) {
    let dir = match previews_dir(app) {
        Ok(dir) => dir,
        Err(_) => return,
    };

    if !prune(app, pool).await {
        return;
    }
    let referenced = match link_previews::referenced_files(pool).await {
        Ok(files) => files,
        Err(err) => {
            log::warn!("link preview sweep failed: {err}");
            return;
        }
    };

    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // A file younger than this may belong to a fetch that has not saved its row yet.
        let recent = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_none_or(|age| age < std::time::Duration::from_secs(10 * 60));
        if !recent && !referenced.contains(&name) && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    if removed > 0 {
        log::info!("link preview sweep: removed {removed} files");
    }
}
