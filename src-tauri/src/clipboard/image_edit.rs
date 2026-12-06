use std::collections::{HashMap, HashSet};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use image::codecs::png::PngDecoder;
use image::{ImageDecoder, Limits};
use tauri::{AppHandle, Manager};
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::{sleep, Instant};

use super::{
    build_item_with_settings, persist_and_notify, ClipboardPayload, ImagePayload, ImageStore,
};
use crate::core::{paths, AppError, Result};
use crate::db::{items::find_item_by_id, models::ClipboardKind, DatabaseState};
use crate::i18n::{commands::Key, text};
use crate::settings::{Settings, SettingsStore};

#[cfg(target_os = "windows")]
mod windows;

const COMMAND: &str = stringify!(edit_clipboard_image);
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const SETTLE_TIME: Duration = Duration::from_millis(500);
const SESSION_TTL: Duration = Duration::from_secs(2 * 60 * 60);
const COPY_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DECODED_BYTES: u64 = 256 * 1024 * 1024;

type Sessions = HashMap<String, PathBuf>;

#[derive(Default)]
pub(crate) struct ImageEdits {
    sessions: Mutex<Sessions>,
    stopping: AtomicBool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: SystemTime,
    size: u64,
}

impl FileStamp {
    fn from_metadata(metadata: &Metadata) -> io::Result<Self> {
        Ok(Self {
            modified: metadata.modified()?,
            size: metadata.len(),
        })
    }

    fn from_path(path: &Path) -> Option<Self> {
        let metadata = fs::symlink_metadata(path).ok()?;
        is_regular_file(&metadata)
            .then(|| Self::from_metadata(&metadata).ok())
            .flatten()
    }
}

struct SaveTracker {
    processed: FileStamp,
    pending: Option<FileStamp>,
}

impl SaveTracker {
    /// Requires two observations of the same changed file, separated by the settle delay.
    fn observe(&mut self, current: Option<FileStamp>) -> Option<FileStamp> {
        let pending = current.filter(|stamp| *stamp != self.processed);
        let previous = std::mem::replace(&mut self.pending, pending);
        pending.filter(|stamp| Some(*stamp) == previous)
    }

    fn next_poll(&self) -> Duration {
        if self.pending.is_some() {
            SETTLE_TIME
        } else {
            POLL_INTERVAL
        }
    }

    fn accept(&mut self, stamp: FileStamp) {
        self.processed = stamp;
        self.pending = None;
    }
}

struct WorkingCopy {
    path: PathBuf,
    stamp: FileStamp,
    digest: blake3::Hash,
}

/// Registers session state and sweeps old working copies without delaying app setup.
pub(crate) fn init(app: &AppHandle) {
    app.manage(ImageEdits::default());
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result =
            paths::edits_dir(&app).map(|dir| cleanup(&dir, SystemTime::now(), COPY_TTL, |_| true));
        if !matches!(result, Ok(Ok(()))) {
            log::warn!("image edit: could not clean up expired working copies");
        }
    });
}

/// Prevents polling or starting another import once the app begins to exit.
pub(crate) fn stop(app: &AppHandle) {
    if let Some(edits) = app.try_state::<ImageEdits>() {
        edits.stopping.store(true, Ordering::Release);
    }
}

/// Serializes a history change with opening working copies and importing saves.
pub(crate) async fn lock_sessions(app: &AppHandle) -> Option<MutexGuard<'_, Sessions>> {
    let edits = app.try_state::<ImageEdits>()?.inner();
    Some(edits.sessions.lock().await)
}

/// Invalidates open editors before replacing the history or moving its data root.
pub(crate) async fn suspend(app: &AppHandle) -> Option<MutexGuard<'_, Sessions>> {
    let mut sessions = lock_sessions(app).await?;
    sessions.clear();
    Some(sessions)
}

/// Removes working copies belonging to the deleted image cards only.
pub(crate) async fn clear_copies(app: &AppHandle, removed: HashSet<String>) {
    if removed.is_empty() {
        return;
    }

    let keys: HashSet<_> = removed.iter().map(|id| copy_key(id)).collect();
    let app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        paths::edits_dir(&app).map(|dir| {
            cleanup(&dir, SystemTime::now(), Duration::ZERO, |id| {
                keys.contains(id)
            })
        })
    })
    .await;
    if !matches!(result, Ok(Ok(Ok(())))) {
        log::warn!("image edit: could not remove working copies after clearing history");
    }
}

/// Creates a private working copy, hides the shelf, and opens the file with the system association.
pub(crate) async fn open(app: AppHandle, id: String) -> Result<()> {
    let edits = app.state::<ImageEdits>();
    let mut sessions = edits.sessions.lock().await;

    let pool = app.state::<DatabaseState>().pool().await;
    let item = find_item_by_id(&pool, &id)
        .await?
        .filter(|item| item.kind == ClipboardKind::Image)
        .ok_or_else(|| AppError::Clipboard(text(Key::EditImageMissing).to_owned()))?;
    let source = app
        .state::<ImageStore>()
        .origin_path(&item.content)
        .map_err(|_| AppError::Clipboard(text(Key::EditImageMissing).to_owned()))?;
    let working_app = app.clone();
    let copy_id = id.clone();
    let copy = tauri::async_runtime::spawn_blocking(move || {
        let dir = paths::edits_dir(&working_app)
            .map_err(|_| AppError::Clipboard(text(Key::EditImagePrepareFailed).to_owned()))?;
        prepare(&dir, &source, &copy_id)
    })
    .await
    .map_err(|_| AppError::Clipboard(text(Key::EditImagePrepareFailed).to_owned()))??;

    let shelf = crate::window::CLIPBOARD_WINDOW_LABEL;
    let was_visible = app
        .get_webview_window(shelf)
        .is_some_and(|window| window.is_visible().unwrap_or_default());
    let hidden = crate::window::hide_window(&app, shelf).is_ok();
    let launched = if hidden {
        let launch_path = copy.path.clone();
        let launch_app = app.clone();
        tauri::async_runtime::spawn_blocking(move || launch_editor(&launch_app, &launch_path))
            .await
            .is_ok_and(|result| result.is_ok())
    } else {
        false
    };

    if !launched {
        let path = copy.path;
        tauri::async_runtime::spawn_blocking(move || {
            if let Some(_dir) = path.parent().and_then(|dir| open_edits_dir(dir).ok()) {
                let _ = fs::remove_file(path);
            }
        });
        if hidden && was_visible {
            let _ = crate::window::show_window(&app, shelf);
        }
        log::warn!("{COMMAND}: could not launch the image editor");
        return Err(AppError::Clipboard(
            text(Key::EditImageLaunchFailed).to_owned(),
        ));
    }

    sessions.insert(id.clone(), copy.path.clone());
    drop(sessions);

    tauri::async_runtime::spawn(watch(app, id, copy));
    Ok(())
}

#[cfg(target_os = "macos")]
fn launch_editor(_: &AppHandle, path: &Path) -> std::result::Result<(), ()> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSString, NSURL};

    let path = NSString::from_str(path.to_str().ok_or(())?);
    let url = NSURL::fileURLWithPath(&path);
    NSWorkspace::sharedWorkspace()
        .openURL(&url)
        .then_some(())
        .ok_or(())
}

#[cfg(target_os = "windows")]
fn launch_editor(_: &AppHandle, path: &Path) -> std::result::Result<(), ()> {
    windows::launch(path)
}

fn copy_name(id: &str, timestamp: i64) -> String {
    format!("{}-{timestamp}.png", copy_key(id))
}

/// IDs read from old backups can be arbitrary strings. Only use safe filename components.
fn copy_key(id: &str) -> String {
    if id.len() <= 80 && !id.is_empty() && id.bytes().all(is_id_char) {
        id.to_owned()
    } else {
        blake3::hash(id.as_bytes()).to_hex().to_string()
    }
}

fn is_id_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// Copies the original through exclusive creation so a timestamp collision cannot overwrite an edit.
fn prepare(dir: &Path, source: &Path, id: &str) -> Result<WorkingCopy> {
    let unavailable = |_| AppError::Clipboard(text(Key::EditImageMissing).to_owned());
    let mut source = open_regular_file(source).map_err(unavailable)?;
    let prepare_error = |_| AppError::Clipboard(text(Key::EditImagePrepareFailed).to_owned());
    create_edits_dir(dir).map_err(prepare_error)?;
    let _directory = open_edits_dir(dir).map_err(prepare_error)?;
    let timestamp = chrono::Utc::now().timestamp_millis();
    for timestamp in timestamp..timestamp + 1000 {
        let path = dir.join(copy_name(id, timestamp));
        let mut target = match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(prepare_error(err)),
        };

        // Hash the exact original bytes so a no-op save cannot refresh the original card.
        let result = (|| {
            io::copy(&mut source, &mut target)?;
            let stamp = FileStamp::from_metadata(&target.metadata()?)?;
            io::Seek::rewind(&mut target)?;
            let digest = blake3::Hasher::new().update_reader(&mut target)?.finalize();
            Ok((stamp, digest))
        })();
        drop(target);

        match result {
            Ok((stamp, digest)) => {
                return Ok(WorkingCopy {
                    path,
                    stamp,
                    digest,
                })
            }
            Err(err) => {
                let _ = fs::remove_file(&path);
                return Err(prepare_error(err));
            }
        }
    }
    Err(AppError::Clipboard(
        text(Key::EditImagePrepareFailed).to_owned(),
    ))
}

/// Creates the working directory on demand and refuses symbolic links and Windows junctions.
fn create_edits_dir(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(dir) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            if is_real_directory(&fs::symlink_metadata(dir)?) {
                return Ok(());
            }
            Err(err)
        }
        Err(err) => Err(err),
    }
}

/// Verifies the directory and keeps its handle alive while resolving the working filename.
fn open_edits_dir(dir: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "windows")]
    {
        use ::windows::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
            FILE_SHARE_WRITE,
        };
        use std::os::windows::fs::OpenOptionsExt;

        // Without delete sharing, Windows cannot rename this directory during the operation.
        options
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0);
    }
    let handle = options.open(dir)?;
    if !is_real_directory(&fs::symlink_metadata(dir)?) || !is_real_directory(&handle.metadata()?) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid image edit directory",
        ));
    }

    Ok(handle)
}

#[cfg(target_os = "windows")]
fn is_reparse_point(metadata: &Metadata) -> bool {
    use ::windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    use std::os::windows::fs::MetadataExt;

    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
}

#[cfg(target_os = "macos")]
fn is_reparse_point(metadata: &Metadata) -> bool {
    metadata.file_type().is_symlink()
}

fn is_real_directory(metadata: &Metadata) -> bool {
    metadata.is_dir() && !is_reparse_point(metadata)
}

fn is_regular_file(metadata: &Metadata) -> bool {
    metadata.is_file() && !is_reparse_point(metadata)
}

/// Sweeps only regular files with Plico's working-copy names, leaving other entries untouched.
fn cleanup(
    dir: &Path,
    now: SystemTime,
    minimum_age: Duration,
    remove_for: impl Fn(&str) -> bool,
) -> io::Result<()> {
    let _directory = match open_edits_dir(dir) {
        Ok(directory) => directory,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };

    let mut failure = None;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        let is_copy = name
            .to_str()
            .and_then(|name| name.strip_suffix(".png"))
            .and_then(|stem| stem.rsplit_once('-'))
            .is_some_and(|(id, timestamp)| {
                !id.is_empty()
                    && id.bytes().all(is_id_char)
                    && timestamp.parse::<u64>().is_ok()
                    && remove_for(id)
            });
        if !is_copy {
            continue;
        }

        let Some(stamp) = FileStamp::from_path(&path) else {
            continue;
        };
        if minimum_age.is_zero()
            || now
                .duration_since(stamp.modified)
                .is_ok_and(|age| age >= minimum_age)
        {
            if let Err(err) = fs::remove_file(path) {
                failure = Some(err);
            }
        }
    }
    failure.map_or(Ok(()), Err)
}

/// Checks the copy until it expires or a newer session takes over. A changed stamp is read only
/// after it settles. A read interrupted by a write or an atomic rename is retried.
async fn watch(app: AppHandle, id: String, copy: WorkingCopy) {
    let edits = app.state::<ImageEdits>();
    let deadline = Instant::now() + SESSION_TTL;
    let mut tracker = SaveTracker {
        processed: copy.stamp,
        pending: None,
    };
    let mut previous_digest = copy.digest;
    let mut failed_stamp = None;

    while Instant::now() < deadline {
        sleep(
            tracker
                .next_poll()
                .min(deadline.saturating_duration_since(Instant::now())),
        )
        .await;
        let sessions = edits.sessions.lock().await;
        if edits.stopping.load(Ordering::Acquire)
            || Instant::now() >= deadline
            || sessions.get(&id) != Some(&copy.path)
        {
            break;
        }

        let settings = app.state::<SettingsStore>().snapshot();
        let limit = settings
            .clipboard
            .capture
            .max_image_bytes()
            .unwrap_or(MAX_FILE_BYTES)
            .min(MAX_FILE_BYTES);
        let path = copy.path.clone();
        let observation = tauri::async_runtime::spawn_blocking(move || {
            let directory = path.parent().and_then(|dir| open_edits_dir(dir).ok());
            let stamp =
                tracker.observe(directory.as_ref().and_then(|_| FileStamp::from_path(&path)));
            let saved = stamp.and_then(|stamp| read_save(&path, stamp, limit, previous_digest));
            (tracker, stamp, saved)
        })
        .await;
        let Ok((next_tracker, stamp, saved)) = observation else {
            break;
        };
        tracker = next_tracker;
        let (Some(stamp), Some(saved)) = (stamp, saved) else {
            continue;
        };

        if let SavedCopy::Image(image, digest) = saved {
            if edits.stopping.load(Ordering::Acquire) || Instant::now() >= deadline {
                break;
            }
            match ingest_save(&app, &id, settings, image).await {
                Ok(true) => {}
                Ok(false) => break,
                Err(_) => {
                    if failed_stamp != Some(stamp) {
                        failed_stamp = Some(stamp);
                        log::warn!(
                            "image edit: could not save the edited copy to history; retrying"
                        );
                    }
                    drop(sessions);
                    sleep(POLL_INTERVAL).await;
                    continue;
                }
            }
            previous_digest = digest;
        }
        tracker.accept(stamp);
    }

    let mut sessions = edits.sessions.lock().await;
    if sessions.get(&id) == Some(&copy.path) {
        sessions.remove(&id);
    }
}

enum SavedCopy {
    Image(ImagePayload, blake3::Hash),
    Ignored,
}

/// Opens a regular file. On Windows, open the leaf itself before checking for reparse points.
fn open_regular_file(path: &Path) -> io::Result<File> {
    let bad_file = || io::Error::new(io::ErrorKind::InvalidData, "expected a regular image file");
    if !is_regular_file(&fs::symlink_metadata(path)?) {
        return Err(bad_file());
    }

    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "windows")]
    {
        use ::windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    }
    let file = options.open(path)?;
    if !is_regular_file(&file.metadata()?) {
        return Err(bad_file());
    }

    Ok(file)
}

/// Reads a bounded snapshot and checks the same stamp again before accepting the PNG.
fn read_save(
    path: &Path,
    stamp: FileStamp,
    limit: u64,
    previous: blake3::Hash,
) -> Option<SavedCopy> {
    if stamp.size == 0 || stamp.size > limit {
        return Some(SavedCopy::Ignored);
    }

    let file = open_regular_file(path).ok()?;
    if FileStamp::from_metadata(&file.metadata().ok()?).ok()? != stamp {
        return None;
    }

    let mut bytes = Vec::new();
    (&file).take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != stamp.size || FileStamp::from_path(path) != Some(stamp) {
        return None;
    }

    let digest = blake3::hash(&bytes);
    if digest == previous {
        return Some(SavedCopy::Ignored);
    }

    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    let decoder = match PngDecoder::with_limits(Cursor::new(&bytes), limits) {
        Ok(decoder) if decoder.total_bytes() <= MAX_DECODED_BYTES => decoder,
        _ => return Some(SavedCopy::Ignored),
    };
    let (width, height) = decoder.dimensions();
    let mut decoded = vec![0; decoder.total_bytes() as usize];
    if decoder.read_image(&mut decoded).is_err() {
        return Some(SavedCopy::Ignored);
    }

    Some(SavedCopy::Image(
        ImagePayload {
            bytes,
            width,
            height,
        },
        digest,
    ))
}

/// Uses ordinary History persistence without clipboard writeback, source attribution or live filing.
async fn ingest_save(
    app: &AppHandle,
    source_id: &str,
    mut settings: Settings,
    image: ImagePayload,
) -> Result<bool> {
    let pool = app.state::<DatabaseState>().pool().await;
    let Some(source) = find_item_by_id(&pool, source_id)
        .await?
        .filter(|item| item.kind == ClipboardKind::Image)
    else {
        return Ok(false);
    };

    let store = app.state::<ImageStore>().inner().clone();
    let draft = tauri::async_runtime::spawn_blocking(move || {
        // This is an explicit edit, so the clipboard's automatic image capture toggle does not apply.
        settings.clipboard.capture.image = true;
        build_item_with_settings(
            &store,
            &ClipboardPayload::Image(image),
            &settings.clipboard.capture,
            &settings.clipboard.sensitive,
            settings.clipboard.content.copy_plain,
        )
    })
    .await
    .map_err(anyhow::Error::from)??;

    if let Some(mut item) = draft {
        item.is_sensitive |= source.is_sensitive;
        persist_and_notify(app, &pool, &item, None, item.created_at, None).await?;
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
    use std::time::UNIX_EPOCH;

    fn stamp(second: u64, size: u64) -> FileStamp {
        FileStamp {
            modified: UNIX_EPOCH + Duration::from_secs(second),
            size,
        }
    }

    fn png(pixel: [u8; 3]) -> Vec<u8> {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(&pixel, 1, 1, ExtendedColorType::Rgb8)
            .unwrap();
        bytes
    }

    #[test]
    fn only_a_stable_changed_file_is_a_save() {
        let original = stamp(1, 3);
        let writing = stamp(2, 4);
        let saved = stamp(2, 5);
        let mut tracker = SaveTracker {
            processed: original,
            pending: None,
        };

        assert!(tracker.observe(Some(original)).is_none());
        assert!(tracker.observe(Some(writing)).is_none());
        assert_eq!(tracker.next_poll(), SETTLE_TIME);
        assert!(tracker.observe(None).is_none());
        assert!(tracker.observe(Some(saved)).is_none());
        assert!(tracker.observe(Some(saved)) == Some(saved));

        tracker.accept(saved);
        assert!(tracker.observe(Some(saved)).is_none());
        assert_eq!(tracker.next_poll(), POLL_INTERVAL);
    }

    #[test]
    fn names_stay_inside_edits_and_sweep_only_removes_expired_copies() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        assert_eq!(copy_name("an-item", 1), "an-item-1.png");
        assert_eq!(
            Path::new(&copy_name("../elsewhere", 1))
                .components()
                .count(),
            1
        );

        let old = dir.join(copy_name("an-item", 1));
        let fresh = dir.join(copy_name("an-item", 2));
        let unrelated = dir.join("other-image.png");
        for path in [&old, &fresh, &unrelated] {
            File::create(path).unwrap();
        }
        let now = SystemTime::now();
        for path in [&old, &unrelated] {
            File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(now - COPY_TTL - Duration::from_secs(60))
                .unwrap();
        }

        cleanup(dir, now, COPY_TTL, |_| true).unwrap();

        assert!(!old.exists());
        assert!(fresh.exists());
        assert!(unrelated.exists());

        let retained = dir.join(copy_name("retained-item", 3));
        File::create(&retained).unwrap();
        cleanup(dir, now, Duration::ZERO, |id| id == "an-item").unwrap();
        assert!(!fresh.exists());
        assert!(retained.exists());
        assert!(unrelated.exists());
    }

    #[test]
    fn working_copy_leaves_original_untouched_and_accepts_only_changed_png_bytes() {
        let temp = tempfile::tempdir().unwrap();
        let origin = temp.path().join("source.png");
        let dir = temp.path().join("edits");
        let original = png([0, 0, 0]);
        fs::write(&origin, &original).unwrap();
        let first = prepare(&dir, &origin, "item").unwrap();
        let second = prepare(&dir, &origin, "item").unwrap();
        assert_ne!(first.path, second.path);
        assert_eq!(first.digest, blake3::hash(&original));

        assert!(matches!(
            read_save(&second.path, second.stamp, MAX_FILE_BYTES, second.digest),
            Some(SavedCopy::Ignored)
        ));

        let edited = png([200, 30, 30]);
        fs::write(&second.path, &edited).unwrap();
        let saved = FileStamp::from_path(&second.path).unwrap();
        let result = read_save(&second.path, saved, MAX_FILE_BYTES, second.digest);
        let Some(SavedCopy::Image(image, digest)) = result else {
            panic!("expected the stable edited PNG");
        };
        assert_eq!(image.bytes, edited);
        assert_eq!((image.width, image.height), (1, 1));
        assert_eq!(digest, blake3::hash(&edited));
        assert_eq!(fs::read(&origin).unwrap(), original);

        fs::write(&second.path, b"incomplete PNG").unwrap();
        let invalid = FileStamp::from_path(&second.path).unwrap();
        assert!(matches!(
            read_save(&second.path, invalid, MAX_FILE_BYTES, digest),
            Some(SavedCopy::Ignored)
        ));
    }
}
