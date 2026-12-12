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
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use chrono::{Duration as ChronoDuration, Utc};
use serde_json::json;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Semaphore;
use url::Url;

use crate::core::fs::PinnedDir;
use crate::core::sync::LockExt;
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

/// Whether `name` has the shape [`fetch_and_store`] writes: `<url hash>.<ext>` for the page image,
/// `<url hash>-icon.<ext>` for its icon. Names come from the database, so anything else (a path,
/// `..`, another folder) is refused before it is joined to the previews folder.
fn is_preview_file_name(name: &str) -> bool {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return false;
    };
    let hash = stem.strip_suffix("-icon").unwrap_or(stem);

    sniff::EXTENSIONS.contains(&extension) && super::blob::is_hash_stem(hash)
}

/// Absolute path of a stored preview file, or `None` for a name that is not a preview file name.
fn preview_file_path(dir: &Path, name: &str) -> Option<String> {
    if !is_preview_file_name(name) {
        // `debug`: a tampered database would log this for every row on every list render.
        log::debug!("invalid link preview file name ({} bytes)", name.len());
        return None;
    }

    Some(dir.join(name).to_string_lossy().into_owned())
}

/// Only locally captured, non-sensitive plain links may get a preview.
fn wants_preview(item: &ClipboardItem) -> bool {
    item.kind == ClipboardKind::Text
        && item.sub_kind == Some(ClipboardSubKind::Url)
        && !item.is_sensitive
        && item.source_device_id.is_none()
        && item.source_device_name.is_none()
}

fn previews_enabled(app: &AppHandle) -> bool {
    app.try_state::<SettingsStore>()
        .is_some_and(|store| store.snapshot().clipboard.link_preview.enabled)
}

/// Attaches an eligible link's stored preview and calls `on_missing` for a miss or old failure.
/// Without `dir`, the card keeps its title but no image or icon. Never fails the caller:
/// problems are logged.
pub async fn attach(
    pool: &SqlitePool,
    dir: Option<&Path>,
    item: &mut ClipboardItem,
    on_missing: Option<impl FnOnce(&ClipboardItem)>,
) {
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
            let path = |file: &Option<String>| {
                file.as_deref()
                    .zip(dir)
                    .and_then(|(file, dir)| preview_file_path(dir, file))
            };
            item.link_preview = Some(LinkPreviewView {
                title: row.title.clone(),
                site_name: row.site_name.clone(),
                image_path: path(&row.image_file),
                icon_path: path(&row.icon_file),
            });
        }
        Some(row) if Utc::now() - row.fetched_at < ChronoDuration::hours(RETRY_AFTER_HOURS) => {}
        _ => {
            if let Some(request) = on_missing {
                request(item);
            }
        }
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
    if !in_flight().lock_or_recover().insert(hash.clone()) {
        return;
    }

    let app = app.clone();
    let raw_url = item.content.trim().to_owned();
    tauri::async_runtime::spawn(async move {
        let _permit = permits().acquire().await;
        if let Err(err) = fetch_and_store(&app, &raw_url, &url).await {
            log::debug!("link preview failed: {err}");
        }
        in_flight().lock_or_recover().remove(&hash);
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
        // Names come from the database: only the shapes `fetch_and_store` writes.
        if !is_preview_file_name(name) {
            log::warn!("skip invalid link preview file name ({} bytes)", name.len());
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
    let (data_root, dir) = match (crate::core::paths::app_data_dir(app), previews_dir(app)) {
        (Ok(data_root), Ok(dir)) => (data_root, dir),
        (Err(err), _) | (_, Err(err)) => {
            log::warn!("link preview sweep skipped: {err}");
            return;
        }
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

    match sweep_unreferenced(&data_root, &dir, &referenced, std::time::SystemTime::now()) {
        Ok(0) => {}
        Ok(removed) => log::info!("link preview sweep: removed {removed} files"),
        Err(err) => log::warn!("link preview sweep skipped: {err}"),
    }
}

/// Deletes the regular files in the previews folder `dir` that no row uses and that are older than
/// ten minutes (a younger one may belong to a fetch that has not saved its row yet). Returns how
/// many went; a missing folder is nothing to do.
///
/// `dir` must be a real folder under the data root `data_root` with no link on the way
/// ([`PinnedDir`]), and links inside are left alone, so an elevated Plico never deletes files
/// outside the data folder.
fn sweep_unreferenced(
    data_root: &Path,
    dir: &Path,
    referenced: &HashSet<String>,
    now: std::time::SystemTime,
) -> std::io::Result<usize> {
    let Some(dir) = PinnedDir::open(data_root, dir)? else {
        return Ok(0);
    };

    let mut removed = 0usize;
    for entry in std::fs::read_dir(dir.path())?.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let recent = metadata
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_none_or(|age| age < std::time::Duration::from_secs(10 * 60));
        // `DirEntry::metadata` does not follow links: a link is not a regular file here.
        if !metadata.is_file() || recent || referenced.contains(&name) {
            continue;
        }
        if dir
            .remove_file(&entry.file_name())
            .is_ok_and(|deleted| deleted)
        {
            removed += 1;
        }
    }

    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn received_links_never_request_or_attach_a_preview() {
        let mut item = ClipboardItem {
            sub_kind: Some(ClipboardSubKind::Url),
            ..ClipboardItem::fixture("link")
                .with_content(ClipboardKind::Text, "https://example.test")
        };
        assert!(wants_preview(&item));
        item.source_device_id = Some("example-device-id".into());
        assert!(!wants_preview(&item));
    }

    #[tokio::test]
    async fn cache_only_refresh_attaches_saved_previews_to_existing_local_links() {
        let pool = crate::db::test_support::memory_pool().await;
        let mut item = ClipboardItem {
            sub_kind: Some(ClipboardSubKind::Url),
            ..ClipboardItem::fixture("local-link")
                .with_content(ClipboardKind::Text, "https://example.test/article")
        };

        attach(&pool, None, &mut item, None::<fn(&ClipboardItem)>).await;
        assert!(item.link_preview.is_none());
        let mut retried = false;
        attach(
            &pool,
            None,
            &mut item,
            Some(|_: &ClipboardItem| retried = true),
        )
        .await;
        assert!(retried);

        link_previews::save_preview(
            &pool,
            &NewPreview {
                url: &item.content,
                title: Some("Cached title".into()),
                description: None,
                site_name: None,
                image_file: None,
                icon_file: None,
            },
            Utc::now(),
        )
        .await
        .unwrap();

        attach(&pool, None, &mut item, None::<fn(&ClipboardItem)>).await;
        assert_eq!(
            item.link_preview.unwrap().title.as_deref(),
            Some("Cached title")
        );
    }

    /// Only old, unreferenced, regular files go; a junction as the previews folder stops the sweep
    /// and a junction inside is left alone, so neither deletes what it points at.
    #[test]
    fn sweep_deletes_only_unreferenced_files_in_the_real_folder() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("victim.dll"), b"x").unwrap();
        let dir = root.path().join("resources").join("link-previews");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kept.png"), b"x").unwrap();
        std::fs::write(dir.join("orphan.png"), b"x").unwrap();
        crate::core::fs::link_dir(outside.path(), &dir.join("linked"));
        let referenced = HashSet::from(["kept.png".to_owned()]);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);

        assert_eq!(
            sweep_unreferenced(root.path(), &dir, &referenced, std::time::SystemTime::now())
                .unwrap(),
            0
        );
        assert_eq!(
            sweep_unreferenced(root.path(), &dir, &referenced, later).unwrap(),
            1
        );
        assert!(dir.join("kept.png").exists());
        assert!(!dir.join("orphan.png").exists());

        let linked = root.path().join("resources").join("other");
        crate::core::fs::link_dir(outside.path(), &linked);
        assert!(sweep_unreferenced(root.path(), &linked, &referenced, later).is_err());
        assert!(outside.path().join("victim.dll").exists());
    }

    #[test]
    fn preview_file_names_match_what_fetch_writes() {
        let hash = link_previews::url_hash("https://example.com/");
        for extension in sniff::EXTENSIONS {
            assert!(is_preview_file_name(&format!("{hash}.{extension}")));
            assert!(is_preview_file_name(&format!("{hash}-icon.{extension}")));
        }

        for bad in crate::clipboard::blob::INVALID_PNG_NAMES {
            assert!(!is_preview_file_name(bad), "{bad:?}");
        }
        for bad in [
            format!("{hash}.svg"),
            format!("{hash}-logo.png"),
            format!("{hash}-icon-icon.png"),
            format!("../{hash}.png"),
            format!("{hash}.png/x"),
            "-icon.png".to_owned(),
        ] {
            assert!(!is_preview_file_name(&bad), "{bad:?}");
        }
    }

    #[test]
    fn preview_file_path_joins_only_valid_names() {
        let dir = Path::new("previews");
        let name = format!("{}.jpg", link_previews::url_hash("https://example.com/"));

        assert_eq!(
            preview_file_path(dir, &name),
            Some(dir.join(&name).to_string_lossy().into_owned())
        );
        assert_eq!(preview_file_path(dir, "/etc/passwd"), None);
        assert_eq!(preview_file_path(dir, "../x.png"), None);
    }
}
