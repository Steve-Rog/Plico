//! OS clipboard watcher: connects [`clipboard_rs`]'s watcher to "read → dedup and store → emit".
//!
//! [`clipboard_rs`] already implements the macOS (`NSPasteboard.changeCount` polling) and Windows
//! (`AddClipboardFormatListener` → `WM_CLIPBOARDUPDATE`) watchers; nothing is rebuilt here.
//!
//! Threads: `ClipboardWatcherContext::start_watch()` blocks, so the whole watcher runs on its own
//! `std::thread`. `ClipboardContext` and other platform handles are **built on that thread** and
//! never move, which sidesteps their `Send` bound; only `Send` data (`AppHandle`, `item`) is
//! posted to the Tauri async runtime for the sqlx insert and the event emit.
//!
//! A non-PNG image (TIFF on macOS, DIB on Windows) is only copied on the watcher thread; its PNG
//! conversion takes seconds for big images, so it goes to the `clipboard-image` worker thread,
//! which converts, stores and persists it while the watcher keeps capturing. The copy time is
//! taken when the clipboard is read, so the item sorts where it was copied even if a later copy is
//! stored first.

use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, SyncSender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use clipboard_rs::{ClipboardHandler, ClipboardWatcher, ClipboardWatcherContext};
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};

use super::app_store::AppIconStore;
use super::apps_registry::AppsRegistry;
use super::capture_boundary::WatcherPause;
use super::guard::WritebackGuard;
use super::ingest::build_item_with_settings;
use super::payload::ClipboardPayload;
use super::read::ClipboardReader;
use super::secrets::has_credential_link;
use super::sound;
use super::source::{self, FrontmostApp};
use super::storage::ImageStore;
use super::updated::ClipboardUpdated;
use crate::db::apps::upsert_app;
use crate::db::groups::item_group_ids;
use crate::db::items::{upsert_item, UpsertResult};
use crate::db::models::{ClipboardApp, ClipboardItem, ClipboardKind, Platform};
use crate::db::pinboard_rules::{app_match_key, file_capture};
use crate::settings::{Capture, Settings, SettingsStore};

/// A text item was edited in the editor window; the payload is the refreshed card, which the shelf
/// patches in place. Matches `TAURI_EVENT.CLIPBOARD_TEXT_EDITED` in `src/constants/events.ts`.
pub const CLIPBOARD_TEXT_EDITED_EVENT: &str = "clipboard://text-edited";

/// Raw images waiting for the image worker. When the queue is full the watcher waits for a free
/// slot: a burst of huge copies slows capture down instead of holding unbounded image buffers
/// (at most one converting, one queued and one waiting).
const IMAGE_QUEUE_LEN: usize = 1;

/// Interval of the macOS `changeCount` polling. Upstream clipboard-rs defaults to 500 ms, which
/// feels slow (images especially); our fork adds `new_with_interval` and uses 120 ms, responsive
/// with negligible CPU.
/// Windows is event-driven (`WM_CLIPBOARDUPDATE`) and ignores it.
const CLIPBOARD_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(120);

/// Another clipboard listener can briefly hold the Windows clipboard open. Retry those read
/// failures within a bounded window before dropping the update.
const CLIPBOARD_READ_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_millis(15),
    Duration::from_millis(35),
    Duration::from_millis(75),
];

/// How often the watcher looks again at a clipboard that a copy left empty (macOS), and how many
/// times: 30 × 100 ms = 3 s at most.
///
/// Chromium and Electron apps clear the macOS pasteboard, which bumps `changeCount` at once, and
/// write a big copied image only once it is encoded: a read in between finds an empty clipboard,
/// and no later change comes for the content that lands after it. A 100 ms tick still notices a
/// newer copy as soon as the 120 ms poll would.
#[cfg(any(target_os = "macos", test))]
const LATE_CONTENT_TICK: Duration = Duration::from_millis(100);
#[cfg(any(target_os = "macos", test))]
const LATE_CONTENT_TICKS: usize = 30;

/// Waits on the calling (watcher) thread, up to `ticks` × `tick`, for an empty clipboard to get
/// content: true once it has. False when `same_copy` says a newer copy or a pause ended the wait
/// (the watcher reports a newer copy itself), or when the time runs out.
#[cfg(any(target_os = "macos", test))]
fn wait_for_content(
    tick: Duration,
    ticks: usize,
    mut same_copy: impl FnMut() -> bool,
    mut is_empty: impl FnMut() -> bool,
) -> bool {
    for _ in 0..ticks {
        std::thread::sleep(tick);
        if !same_copy() {
            return false;
        }
        if !is_empty() {
            return true;
        }
    }

    false
}

fn read_with_retry<T, E>(
    retry_delays: &[Duration],
    mut read: impl FnMut() -> Result<Option<T>, E>,
) -> Result<Option<T>, E> {
    let mut result = read();
    for delay in retry_delays {
        if result.is_ok() {
            return result;
        }
        std::thread::sleep(*delay);
        result = read();
    }
    result
}

/// Stores the icon bytes of the [`FrontmostApp`] caught synchronously and builds the storable
/// [`ClipboardApp`].
/// A failed icon write does not block (the app name is kept), only a warning.
///
/// A `registry` cache hit is reused first, saving a hash + IO of the PNG bytes; on a miss the result
/// is written back to the cache, so the next copy from that app hits.
///
/// macOS only: on Windows `AppsRegistry::source_app` reads name and icon off this thread.
#[cfg(target_os = "macos")]
fn materialize_source(registry: &AppsRegistry, src: FrontmostApp) -> ClipboardApp {
    if let Some(cached) = registry.get(&src.id) {
        return cached;
    }

    let icon_file = src
        .icon_png
        .as_deref()
        .and_then(|png| registry.store_icon(&src.id, png));
    let now = Utc::now();
    let app = ClipboardApp {
        id: src.id,
        name: src.name,
        icon_file,
        platform: src.platform,
        created_at: now,
        updated_at: now,
    };
    registry.insert_into_cache(app.clone());
    app
}

/// Metadata available only on the watcher path. No generation means the copy can be stored
/// normally but is ineligible for automatic pinboard filing.
pub(crate) struct LiveCapture {
    generation: Option<u64>,
    /// See [`FrontmostApp::host_id`].
    host_id: Option<String>,
}

/// Dedup + store + emit the clipboard-updated event. Shared by the watcher callback and the
/// onboarding import so both store and notify the same way. Failures are only logged
/// (nobody receives a Result in the watcher).
///
/// With a `source_app`, the apps table is upserted before the item (FK constraint).
/// A failed app upsert does not block the item: source_app_id is cleared and the item stored, so
/// one flaky system call does not lose content. `used_at` is the time a dedup hit moves the
/// existing item to.
pub(crate) async fn persist_and_notify(
    app: &AppHandle,
    pool: &SqlitePool,
    item: &ClipboardItem,
    source_app: Option<&ClipboardApp>,
    used_at: DateTime<Utc>,
    live: Option<LiveCapture>,
) -> crate::core::Result<UpsertResult> {
    let (item_to_write, result) = upsert_capture_item(pool, item, source_app, used_at).await?;
    let host_id = live.as_ref().and_then(|copy| copy.host_id.as_deref());
    let filed = match (live.as_ref().and_then(|copy| copy.generation), source_app) {
        (Some(generation), Some(src))
            if item_to_write.source_app_id.as_deref() == Some(src.id.as_str()) =>
        {
            file_capture(
                pool,
                &result.id,
                &item_to_write,
                src.platform,
                &source_ids(&src.id, host_id),
                || {
                    item_to_write.kind != ClipboardKind::Text
                        || !item_to_write
                            .search_text
                            .as_deref()
                            .is_some_and(has_credential_link)
                },
                || {
                    app.state::<WatcherPause>().allows_filing(generation)
                        && app.try_state::<SettingsStore>().is_some_and(|settings| {
                            !is_source_excluded(
                                src.platform,
                                &src.id,
                                host_id,
                                &settings.snapshot().clipboard.filters.excluded_app_ids,
                            )
                        })
                },
            )
            .await
            .unwrap_or_else(|_| {
                log::warn!("automatic pinboard filing failed");
                false
            })
        }
        _ => false,
    };

    let group_ids = match live {
        Some(_) if filed || result.deduplicated => match item_group_ids(pool, &result.id).await {
            Ok(ids) => Some(ids),
            Err(_) => {
                log::warn!("could not read pinboards for clipboard refresh");
                None
            }
        },
        Some(_) => Some(Vec::new()),
        None => None,
    };

    sound::maybe_play_copy(app);
    super::link_preview::request(app, &item_to_write);
    if !result.deduplicated && item_to_write.kind != ClipboardKind::Text {
        super::ocr::wake(app);
    }
    super::updated::emit_updated(
        app,
        ClipboardUpdated::copied(
            &result.id,
            item_to_write.kind,
            result.deduplicated,
            group_ids,
        ),
    );
    Ok(result)
}

/// Persists the draft and keeps history usable even if its source app could not be saved.
async fn upsert_capture_item(
    pool: &SqlitePool,
    item: &ClipboardItem,
    source_app: Option<&ClipboardApp>,
    used_at: DateTime<Utc>,
) -> crate::core::Result<(ClipboardItem, UpsertResult)> {
    let mut item_to_write = item.clone();
    if let Some(src) = source_app {
        match upsert_app(pool, src).await {
            Ok(()) => {}
            Err(_) => {
                log::warn!("clipboard source app upsert failed");
                item_to_write.source_app_id = None;
            }
        }
    }
    let result = upsert_item(pool, &item_to_write, used_at).await?;
    Ok((item_to_write, result))
}

/// Starts watching: registers [`WritebackGuard`] / [`ImageStore`] / [`AppIconStore`] in Tauri
/// `State` (for writeback marks / images / source-app icons) and runs the OS watcher on its own
/// thread.
/// Call once in `setup`, after the pool is ready. A store that cannot be created is a fatal
/// configuration error and is returned.
pub fn init(app: &AppHandle) -> crate::core::Result<()> {
    let guard = Arc::new(WritebackGuard::new());
    app.manage(guard.clone());

    let store = ImageStore::new(app)?;
    app.manage(store.clone());

    let app_icon_store = AppIconStore::new(app)?;
    app.manage(app_icon_store.clone());

    let file_icon_store = super::FileIconStore::new(app)?;
    app.manage(file_icon_store);

    let registry = AppsRegistry::new(app.clone(), app_icon_store);
    app.manage(registry.clone());

    let pause = WatcherPause::default();
    app.manage(pause.clone());

    app.manage(super::DeletedItems::default());

    // At startup only the stored apps are cached; running apps are added when Preferences opens
    // or refreshes.
    {
        let registry = registry.clone();
        #[cfg(target_os = "macos")]
        let excluded_app_ids = app
            .try_state::<SettingsStore>()
            .map(|store| store.snapshot().clipboard.filters.excluded_app_ids)
            .unwrap_or_default();
        tauri::async_runtime::spawn(async move {
            if let Err(err) = registry.load_from_db().await {
                log::warn!("apps registry: initial DB load failed: {err}");
            }
            #[cfg(target_os = "macos")]
            if let Err(err) =
                super::apps_registry::add_apps_from_ids(registry.clone(), excluded_app_ids).await
            {
                log::warn!("apps registry: initial excluded app materialization failed: {err}");
            }
        });
    }

    super::cleanup::spawn(app.clone());
    super::ocr::init(app);
    spawn_watch_thread(app.clone(), guard, store, registry, pause);
    Ok(())
}

fn spawn_watch_thread(
    app: AppHandle,
    guard: Arc<WritebackGuard>,
    store: ImageStore,
    registry: AppsRegistry,
    pause: WatcherPause,
) {
    #[cfg(target_os = "macos")]
    let own_app = Some(app.config().identifier.clone());
    #[cfg(target_os = "windows")]
    let own_app = std::env::current_exe()
        .ok()
        .and_then(|path| path.into_os_string().into_string().ok());

    let ingest = Ingest {
        app,
        own_app,
        guard,
        store,
        registry,
    };
    let image_worker = spawn_image_worker(ingest.clone());

    std::thread::Builder::new()
        .name("clipboard-watcher".to_owned())
        .spawn(move || {
            // Platform clipboard handles are built on this thread and never move.
            let reader = match ClipboardReader::new() {
                Ok(reader) => reader,
                Err(err) => {
                    log::error!("clipboard watcher: failed to create reader: {err}");
                    return;
                }
            };

            let mut watcher =
                match ClipboardWatcherContext::new_with_interval(CLIPBOARD_POLL_INTERVAL) {
                    Ok(watcher) => watcher,
                    Err(err) => {
                        log::error!("clipboard watcher: failed to create watcher: {err}");
                        return;
                    }
                };

            pause.set_startup_sequence(ClipboardReader::change_count());
            watcher.add_handler(ClipboardChangeHandler {
                reader,
                ingest,
                image_worker,
                pause,
            });

            log::info!("clipboard watcher started");
            // Blocks until the process exits.
            watcher.start_watch();
        })
        .expect("failed to spawn clipboard watcher thread");
}

/// Starts the thread that converts raw images, one at a time in copy order, and returns its queue.
///
/// A decoder panic on a crafted image loses only that image: the worker keeps running.
fn spawn_image_worker(ingest: Ingest) -> SyncSender<ClipboardCopy> {
    let (sender, receiver) = mpsc::sync_channel::<ClipboardCopy>(IMAGE_QUEUE_LEN);

    std::thread::Builder::new()
        .name("clipboard-image".to_owned())
        .spawn(move || {
            for copy in receiver {
                let converted = panic::catch_unwind(AssertUnwindSafe(|| ingest.run(copy)));
                if converted.is_err() {
                    log::warn!("clipboard image worker: image dropped after a decoder panic");
                }
            }
        })
        .expect("failed to spawn clipboard image worker thread");

    sender
}

/// One clipboard read, with what was known when it was read. The settings are those of the copy
/// time: an image still converting when image capture is turned off is stored all the same.
struct ClipboardCopy {
    payload: ClipboardPayload,
    source: Option<FrontmostApp>,
    settings: Settings,
    /// When the clipboard was read; the item's `created_at` / `updated_at`.
    copied_at: DateTime<Utc>,
    /// Monotonic read time: orders LAN auto-sends when reads finish out of order.
    observed_at: Instant,
    /// A password manager marked the copy "do not record" and the user records it anyway: the
    /// item is stored as sensitive (text masked, no link preview, no text recognition).
    concealed: bool,
    filing_generation: Option<u64>,
    pending_writebacks: Vec<String>,
}

/// Everything needed to turn a [`ClipboardCopy`] into a stored item; shared by the watcher
/// thread and the image worker.
#[derive(Clone)]
struct Ingest {
    app: AppHandle,
    own_app: Option<String>,
    guard: Arc<WritebackGuard>,
    store: ImageStore,
    registry: AppsRegistry,
}

impl Ingest {
    /// Build (image conversion and storage included) → writeback check → source app → persist.
    fn run(&self, copy: ClipboardCopy) {
        let ClipboardCopy {
            payload,
            source,
            settings,
            copied_at,
            observed_at,
            concealed,
            filing_generation,
            pending_writebacks,
        } = copy;

        let mut item = match build_item_with_settings(
            &self.store,
            &payload,
            &settings.clipboard.capture,
            &settings.clipboard.sensitive,
            settings.clipboard.content.copy_plain,
        ) {
            Ok(Some(item)) => item,
            Ok(None) => return,
            Err(err) => {
                log::warn!("clipboard watcher: build item failed: {err}");
                return;
            }
        };
        item.created_at = copied_at;
        item.updated_at = copied_at;
        item.is_sensitive |= concealed;
        if item.is_sensitive {
            item.code_language = None;
        }

        // A change caused by our own writeback: not stored, no loop. Image writebacks put PNG on
        // the clipboard, so they are checked on the watcher thread, well within the guard's TTL.
        // Only a Windows writeback whose PNG write failed (bitmap only) is checked here on the
        // worker and may outlive the TTL: it can still bump History but never files if its
        // fingerprint was pending at capture time.
        if self.guard.should_skip(&item.content_hash) {
            return;
        }

        let generation = filing_generation.filter(|_| {
            !item.is_sensitive
                && !pending_writebacks.contains(&item.content_hash)
                && source.as_ref().is_some_and(|src| {
                    can_file_from(
                        src.platform,
                        &src.id,
                        src.host_id.as_deref(),
                        self.own_app.as_deref(),
                        &settings.clipboard.filters.excluded_app_ids,
                    )
                })
        });
        let host_id = source.as_ref().and_then(|src| src.host_id.clone());
        item.source_app_id = source.as_ref().map(|src| src.id.clone());
        #[cfg(target_os = "macos")]
        let source_app = source.map(|src| materialize_source(&self.registry, src));
        #[cfg(target_os = "windows")]
        let registry = self.registry.clone();

        // Insert and emit run on the async runtime; only Send data moves, no platform handles.
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            // Before the item: its row refers to the app's.
            #[cfg(target_os = "windows")]
            let source_app = match source {
                Some(src) => Some(registry.source_app(src.id, src.aumid).await),
                None => None,
            };
            let pool = app.state::<crate::db::DatabaseState>().pool().await;
            match persist_and_notify(
                &app,
                &pool,
                &item,
                source_app.as_ref(),
                copied_at,
                Some(LiveCapture {
                    generation,
                    host_id,
                }),
            )
            .await
            {
                Ok(result) => {
                    crate::paste_stack::on_captured(&app, &result.id);
                    if !concealed
                        && filing_generation.is_some_and(|generation| {
                            app.state::<WatcherPause>().allows_filing(generation)
                        })
                    {
                        crate::lan::on_captured(&app, result, item, observed_at);
                    }
                }
                Err(err) => log::error!("clipboard watcher: persist failed: {err}"),
            }
        });
    }
}

/// Checks the same source aliases for rule matching and exclusions, without changing history IDs.
pub(crate) fn is_excluded(platform: Platform, source_id: &str, excluded_ids: &[String]) -> bool {
    let source_key = app_match_key(platform, source_id);
    excluded_ids
        .iter()
        .any(|id| app_match_key(platform, id) == source_key)
}

/// [`is_excluded`] for a live copy: excluding the app that hosts the window also counts.
fn is_source_excluded(
    platform: Platform,
    source_id: &str,
    host_id: Option<&str>,
    excluded_ids: &[String],
) -> bool {
    source_ids(source_id, host_id)
        .iter()
        .any(|id| is_excluded(platform, id, excluded_ids))
}

/// Every id an exclusion or a pinboard rule for this source can have been made with.
fn source_ids<'a>(source_id: &'a str, host_id: Option<&'a str>) -> Vec<&'a str> {
    std::iter::once(source_id).chain(host_id).collect()
}

/// Filing requires an identified source other than Plico and respects capture exclusions.
fn can_file_from(
    platform: Platform,
    source_id: &str,
    host_id: Option<&str>,
    own_app: Option<&str>,
    excluded_ids: &[String],
) -> bool {
    own_app.is_some_and(|own| app_match_key(platform, own) != app_match_key(platform, source_id))
        && !is_source_excluded(platform, source_id, host_id, excluded_ids)
}

struct ClipboardChangeHandler {
    reader: ClipboardReader,
    ingest: Ingest,
    image_worker: SyncSender<ClipboardCopy>,
    pause: WatcherPause,
}

impl ClipboardChangeHandler {
    /// Reads a copy that left the clipboard empty (`was_empty`, seen before the first read) once
    /// its content lands (see [`LATE_CONTENT_TICK`]): the payload and whether it is concealed, or
    /// `None`.
    ///
    /// The wait ends when a newer copy replaces the one of `change_count` or watching is paused.
    /// The concealed marker and the change count are checked again after the read: the marker may
    /// land with the content, and a newer copy may land during the read.
    #[cfg(target_os = "macos")]
    fn read_late(
        &self,
        change_count: i64,
        was_empty: bool,
        capture: &Capture,
        ignore_concealed: bool,
    ) -> Option<(ClipboardPayload, bool)> {
        let same_copy = || {
            self.pause.active_generation().is_some()
                && ClipboardReader::change_count() == change_count
        };
        if !was_empty
            || !wait_for_content(LATE_CONTENT_TICK, LATE_CONTENT_TICKS, same_copy, || {
                self.reader.is_empty()
            })
        {
            return None;
        }
        if ignore_concealed && self.reader.is_concealed() {
            return None;
        }

        let payload = match read_with_retry(&CLIPBOARD_READ_RETRY_DELAYS, || {
            self.reader.read_with_capture(capture)
        }) {
            Ok(payload) => payload?,
            Err(err) => {
                log::warn!("clipboard watcher: late read failed: {err}");
                return None;
            }
        };

        let concealed = self.reader.is_concealed();
        if !same_copy() || (ignore_concealed && concealed) {
            return None;
        }

        Some((payload, concealed))
    }

    /// Nothing to wait for on Windows: `WM_CLIPBOARDUPDATE` comes once the copying app closes the
    /// clipboard with all its formats on it, and an app that empties it first sends a second update
    /// for the content. Waiting here would also hold back the watcher's message loop.
    #[cfg(target_os = "windows")]
    fn read_late(
        &self,
        _change_count: i64,
        _was_empty: bool,
        _capture: &Capture,
        _ignore_concealed: bool,
    ) -> Option<(ClipboardPayload, bool)> {
        None
    }
}

impl ClipboardHandler for ClipboardChangeHandler {
    fn on_clipboard_change(&mut self) {
        // An import or pause can invalidate this token during a read or after queuing.
        let Some(generation) = self.pause.active_generation() else {
            return;
        };

        let app = &self.ingest.app;
        let change_count = ClipboardReader::change_count();

        // Password managers mark secrets as "do not record" (Windows clipboard markers):
        // honor it before reading anything, like the OS clipboard history does.
        let settings = app
            .try_state::<SettingsStore>()
            .map(|store| store.snapshot())
            .unwrap_or_default();
        let ignore_concealed = settings.clipboard.sensitive.ignore_concealed;
        let mut concealed = self.reader.is_concealed();
        if ignore_concealed && concealed {
            log::debug!("clipboard watcher: skipped concealed content");
            return;
        }

        // Catch the frontmost app **first**: by the time the async insert runs, the frontmost app
        // may be us again.
        // Our own writeback events are dropped by the guard, but detect still harmlessly
        // returns our own bundle id.
        // The order cannot be swapped: the guard needs content_hash, so the payload must be read
        // first, and during read_all the user may already have switched apps.
        let source = source::detect_frontmost();

        // The user excluded this app in Preferences: the whole copy is dropped (not read, stored
        // or emitted).
        // Checked before reading the payload, to save the OS calls and image copies.
        if source.as_ref().is_some_and(|src| {
            is_source_excluded(
                src.platform,
                &src.id,
                src.host_id.as_deref(),
                &settings.clipboard.filters.excluded_app_ids,
            )
        }) {
            return;
        }

        // Looked at before the first read: content landing during that read must still count as
        // a copy that left the clipboard empty.
        #[cfg(target_os = "macos")]
        let was_empty = self.reader.is_empty();
        #[cfg(target_os = "windows")]
        let was_empty = false;

        // Synchronous read, no image decoding: content_hash tells our own writebacks apart.
        let observed_at = Instant::now();
        let mut copied_at = Utc::now();
        let payload = match read_with_retry(&CLIPBOARD_READ_RETRY_DELAYS, || {
            self.reader.read_with_capture(&settings.clipboard.capture)
        }) {
            Ok(Some(payload)) => payload,
            Ok(None) => {
                let Some((payload, late_concealed)) = self.read_late(
                    change_count,
                    was_empty,
                    &settings.clipboard.capture,
                    ignore_concealed,
                ) else {
                    return;
                };

                log::info!(
                    "clipboard watcher: content arrived {} ms after the change",
                    (Utc::now() - copied_at).num_milliseconds()
                );
                copied_at = Utc::now();
                concealed |= late_concealed;
                payload
            }
            Err(err) => {
                log::warn!("clipboard watcher: read failed: {err}");
                return;
            }
        };

        // A medium can attach a concealed marker at the same time as delayed content. Inspect
        // it only for the same sequence and verify the sequence again before granting eligibility.
        let after_read = ClipboardReader::change_count();
        let mut privacy_verified = false;
        if after_read == change_count {
            let concealed_after_read = self.reader.is_concealed();
            if ClipboardReader::change_count() == change_count {
                privacy_verified = true;
                concealed |= concealed_after_read;
                if ignore_concealed && concealed {
                    return;
                }
            }
        }
        let filing_generation = if privacy_verified {
            self.pause
                .filing_generation(generation, change_count, ClipboardReader::change_count())
        } else {
            None
        };
        let pending_writebacks =
            if filing_generation.is_some() && matches!(payload, ClipboardPayload::RawImage(_)) {
                self.ingest.guard.pending_fingerprints()
            } else {
                Vec::new()
            };

        let copy = ClipboardCopy {
            payload,
            source,
            settings,
            copied_at,
            observed_at,
            concealed,
            filing_generation,
            pending_writebacks,
        };
        if !matches!(copy.payload, ClipboardPayload::RawImage(_)) {
            self.ingest.run(copy);
            return;
        }

        // The worker cannot stop on its own; if its thread is gone anyway, convert here rather
        // than lose the copy.
        if let Err(mpsc::SendError(copy)) = self.image_worker.send(copy) {
            log::error!("clipboard watcher: image worker stopped, converting on the watcher");
            self.ingest.run(copy);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use clipboard_rs::{Clipboard, ClipboardContext};

    use super::*;
    use crate::clipboard::{build_item, ImageStore, WritebackGuard};
    use crate::db::items::find_item_by_id;
    use crate::db::test_support::memory_pool;

    #[test]
    fn auto_filing_excludes_plico_apps_and_credential_links() {
        let own = "app.plico";
        let other = "org.example.Browser";
        assert!(can_file_from(Platform::Macos, other, None, Some(own), &[]));
        assert!(!can_file_from(Platform::Macos, own, None, Some(own), &[]));
        assert!(!can_file_from(Platform::Macos, other, None, None, &[]));
        assert!(!can_file_from(
            Platform::Windows,
            r"c:\test\Browser.exe",
            None,
            Some(r"C:\test\Plico.exe"),
            &[r"\\?\C:\Test\BROWSER.exe".into()],
        ));

        for (text, sensitive) in [
            ("https://intranet.local:4444/projects", false),
            ("https://example.test/confirm", true),
            ("https://example.test/path?access_token=synthetic", true),
            ("https://guest:fixture@example.test/path", true),
            ("https://guest:fixture@[::1]", true),
            ("Use (https://guest:fixture@[::1]) now.", true),
            ("Use [https://guest:fixture@[::1]] now.", true),
            ("https:example.test/confirm", true),
            ("www.example.test/path#code=synthetic", true),
            ("Open (https://example.test/confirm) to continue.", true),
            ("Read https://example.test/docs for more.", false),
        ] {
            assert_eq!(has_credential_link(text), sensitive);
        }
    }

    /// The version is part of a packaged app's path, so every update changes the app's id.
    #[test]
    fn an_excluded_packaged_app_stays_excluded_after_an_update() {
        let excluded = [
            r"C:\Program Files\WindowsApps\Vault_1.2.3.0_x64__8wekyb3d8bbwe\Vault.exe".to_owned(),
        ];

        assert!(is_excluded(
            Platform::Windows,
            r"C:\Program Files\WindowsApps\Vault_1.3.0.0_x64__8wekyb3d8bbwe\Vault.exe",
            &excluded,
        ));
        assert!(!is_excluded(
            Platform::Windows,
            r"C:\Program Files\WindowsApps\Other_1.3.0.0_x64__8wekyb3d8bbwe\Vault.exe",
            &excluded,
        ));
    }

    /// A Squirrel installer puts each version of an app in its own folder, so its id changes too.
    #[test]
    fn an_excluded_app_with_a_folder_per_version_stays_excluded_after_an_update() {
        let excluded = [r"C:\Users\test\AppData\Local\Vault\app-1.2.3\Vault.exe".to_owned()];
        let is_excluded = |id: &str| is_excluded(Platform::Windows, id, &excluded);

        assert!(is_excluded(
            r"C:\Users\test\AppData\Local\Vault\app-1.10.0-beta1\Vault.exe"
        ));
        assert!(is_excluded(
            r"\\?\c:\users\test\appdata\local\vault\APP-1.10.0\VAULT.exe"
        ));
        assert!(!is_excluded(
            r"C:\Users\test\AppData\Local\Other\app-1.2.3\Vault.exe"
        ));
        assert!(!is_excluded(
            r"C:\Users\other\AppData\Local\Vault\app-1.2.3\Vault.exe"
        ));
    }

    /// Before Plico told hosted apps apart, the only app to exclude was their host.
    #[test]
    fn excluding_the_host_still_covers_the_apps_it_hosts() {
        let host = r"C:\Windows\System32\ApplicationFrameHost.exe";
        let app = r"C:\Program Files\WindowsApps\Calc_1.0.0.0_x64__8wekyb3d8bbwe\Calc.exe";
        let windows = Platform::Windows;

        let excluded = [host.to_lowercase()];
        assert!(is_source_excluded(windows, app, Some(host), &excluded));
        assert!(!is_source_excluded(windows, app, None, &excluded));
        assert!(!can_file_from(
            windows,
            app,
            Some(host),
            Some("plico"),
            &excluded
        ));

        let excluded = [app.to_owned()];
        assert!(is_source_excluded(windows, app, Some(host), &excluded));
        assert!(!is_source_excluded(windows, host, None, &excluded));
    }

    #[tokio::test]
    async fn failed_source_upsert_preserves_history_without_a_filing_source() {
        let pool = memory_pool().await;
        sqlx::query(
            "CREATE TRIGGER reject_source BEFORE INSERT ON clipboard_apps \
                     BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
        )
        .execute(&pool)
        .await
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = ImageStore::for_test(dir.path().join("images"));
        let payload = ClipboardPayload::Text(super::super::TextPayload {
            text: "https://example.test".into(),
            html: None,
            rtf: None,
            editor_mode: None,
        });
        let mut item = build_item(&store, &payload).unwrap().unwrap();
        let source = ClipboardApp {
            id: "org.example.Browser".into(),
            name: "Browser".into(),
            icon_file: None,
            platform: Platform::Macos,
            created_at: item.created_at,
            updated_at: item.updated_at,
        };
        item.source_app_id = Some(source.id.clone());

        let (stored, result) = upsert_capture_item(&pool, &item, Some(&source), item.created_at)
            .await
            .unwrap();
        assert!(stored.source_app_id.is_none());
        assert!(find_item_by_id(&pool, &result.id).await.unwrap().is_some());
    }

    #[test]
    fn clipboard_update_distinguishes_empty_groups_from_missing_group_metadata() {
        let mut event = ClipboardUpdated::copied("id", ClipboardKind::Text, true, None);
        assert!(serde_json::to_value(&event)
            .unwrap()
            .get("groupIds")
            .is_none());
        event.group_ids = Some(Vec::new());
        assert_eq!(
            serde_json::to_value(&event).unwrap()["groupIds"],
            serde_json::json!([])
        );
        event.group_ids = Some(vec!["work".into()]);
        assert_eq!(
            serde_json::to_value(&event).unwrap()["groupIds"],
            serde_json::json!(["work"])
        );
    }

    const ZERO_DELAY_RETRIES: [Duration; 3] = [Duration::ZERO; 3];

    #[test]
    fn clipboard_read_retry_returns_immediate_success() {
        let attempts = Cell::new(0);

        let result = read_with_retry(&ZERO_DELAY_RETRIES, || {
            attempts.set(attempts.get() + 1);
            Ok::<_, &'static str>(Some("captured"))
        });

        assert_eq!(result, Ok(Some("captured")));
        assert_eq!(attempts.get(), 1);
    }

    #[test]
    fn clipboard_read_retry_recovers_after_transient_error() {
        let attempts = Cell::new(0);

        let result = read_with_retry(&ZERO_DELAY_RETRIES, || {
            attempts.set(attempts.get() + 1);
            if attempts.get() == 1 {
                Err("clipboard busy")
            } else {
                Ok(Some("captured"))
            }
        });

        assert_eq!(result, Ok(Some("captured")));
        assert_eq!(attempts.get(), 2);
    }

    #[test]
    fn clipboard_read_retry_does_not_retry_empty_content() {
        let attempts = Cell::new(0);

        let result = read_with_retry(&ZERO_DELAY_RETRIES, || {
            attempts.set(attempts.get() + 1);
            Ok::<Option<&'static str>, &'static str>(None)
        });

        assert_eq!(result, Ok(None));
        assert_eq!(attempts.get(), 1);
    }

    #[test]
    fn clipboard_read_retry_returns_final_error_after_exhaustion() {
        let attempts = Cell::new(0);

        let result = read_with_retry(&ZERO_DELAY_RETRIES, || {
            attempts.set(attempts.get() + 1);
            Err::<Option<&'static str>, _>(attempts.get())
        });

        assert_eq!(result, Err(4));
        assert_eq!(attempts.get(), 4);
    }

    #[test]
    fn content_wait_ends_when_the_content_lands() {
        let looks = Cell::new(0);

        let landed = wait_for_content(
            Duration::ZERO,
            5,
            || true,
            || {
                looks.set(looks.get() + 1);
                looks.get() < 3
            },
        );

        assert!(landed);
        assert_eq!(looks.get(), 3);
    }

    #[test]
    fn content_wait_stops_when_a_newer_copy_replaces_it() {
        let checks = Cell::new(0);
        let looks = Cell::new(0);

        let landed = wait_for_content(
            Duration::ZERO,
            5,
            || {
                checks.set(checks.get() + 1);
                checks.get() < 2
            },
            || {
                looks.set(looks.get() + 1);
                true
            },
        );

        assert!(!landed);
        assert_eq!(looks.get(), 1);
    }

    #[test]
    fn content_wait_gives_up_after_the_last_tick() {
        let looks = Cell::new(0);

        let landed = wait_for_content(
            Duration::ZERO,
            5,
            || true,
            || {
                looks.set(looks.get() + 1);
                true
            },
        );

        assert!(!landed);
        assert_eq!(looks.get(), 5);
    }

    #[test]
    fn content_wait_lasts_about_three_seconds_at_most() {
        let total = LATE_CONTENT_TICK * LATE_CONTENT_TICKS as u32;

        assert_eq!(total, Duration::from_secs(3));
    }

    fn temp_image_store() -> (TempDir, ImageStore) {
        let dir = TempDir::new();
        let store = ImageStore::for_test(dir.path().join("resources").join("clipboard-images"));
        (dir, store)
    }

    // Like a Chromium "Copy image": the pasteboard is cleared (changeCount moves) and the PNG
    // lands later. The first read finds nothing; the late read must find the image.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    fn late_png_after_clear_is_read() {
        use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG};
        use objc2_foundation::NSData;

        let _serial = crate::clipboard::test_lock::serial();
        let png = {
            use std::io::Cursor;
            let buf = image::RgbaImage::from_pixel(33, 21, image::Rgba([9, 8, 7, 255]));
            let mut out = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(buf)
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        };

        let writer = std::thread::spawn(move || {
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            std::thread::sleep(Duration::from_millis(800));
            let data = NSData::with_bytes(&png);
            // SAFETY: a static AppKit string constant.
            pasteboard.setData_forType(Some(&data), unsafe { NSPasteboardTypePNG });
        });
        std::thread::sleep(Duration::from_millis(100));

        let reader = ClipboardReader::new().unwrap();
        let capture = crate::settings::Capture::default();
        let change_count = ClipboardReader::change_count();
        assert!(reader.read_with_capture(&capture).unwrap().is_none());

        assert!(reader.is_empty());
        let landed = wait_for_content(
            LATE_CONTENT_TICK,
            LATE_CONTENT_TICKS,
            || ClipboardReader::change_count() == change_count,
            || reader.is_empty(),
        );
        writer.join().unwrap();
        assert!(landed);
        let late = reader.read_with_capture(&capture).unwrap();

        match late {
            Some(ClipboardPayload::Image(image)) => {
                assert_eq!((image.width, image.height), (33, 21))
            }
            other => panic!("expected the late PNG, got {other:?}"),
        }
    }

    // Replays the synchronous part of on_clipboard_change (read → convert → dedup) + the async
    // insert, without Tauri AppHandle / emit (not available in unit tests), to test the data path.
    // Touches the real system clipboard, ignored by default; run with `cargo test -- --ignored`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    async fn end_to_end_text_ingests_once_then_dedups() {
        let pool = memory_pool().await;
        let guard = WritebackGuard::new();
        let (_dir, store) = temp_image_store();

        // The serial lock covers only the part that touches the clipboard; it is released before
        // the DB await (never held across an await).
        let item = {
            let _serial = crate::clipboard::test_lock::serial();
            let ctx = ClipboardContext::new().unwrap();
            ctx.set_text("e2e plico watcher".to_owned()).unwrap();

            let reader = ClipboardReader::new().unwrap();
            let payload = reader
                .read_with_capture(&crate::settings::Capture::default())
                .unwrap()
                .expect("should read text");
            build_item(&store, &payload)
                .unwrap()
                .expect("should map to item")
        };
        assert!(!guard.should_skip(&item.content_hash));

        // First insert: a new row.
        let first = upsert_item(&pool, &item, Utc::now()).await.unwrap();
        assert!(!first.deduplicated);
        assert_eq!(
            find_item_by_id(&pool, &first.id)
                .await
                .unwrap()
                .unwrap()
                .content,
            "e2e plico watcher"
        );

        // Same content again: dedup hit, use_count grows, no new row.
        let second = upsert_item(&pool, &item, Utc::now()).await.unwrap();
        assert!(second.deduplicated);
        assert_eq!(first.id, second.id);
        assert_eq!(
            find_item_by_id(&pool, &first.id)
                .await
                .unwrap()
                .unwrap()
                .use_count,
            2
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    async fn writeback_guard_suppresses_self_copy() {
        let (_dir, store) = temp_image_store();
        let _serial = crate::clipboard::test_lock::serial();
        let ctx = ClipboardContext::new().unwrap();
        ctx.set_text("self writeback content".to_owned()).unwrap();

        let reader = ClipboardReader::new().unwrap();
        let payload = reader
            .read_with_capture(&crate::settings::Capture::default())
            .unwrap()
            .unwrap();
        let item = build_item(&store, &payload).unwrap().unwrap();

        // Register before writing back → the watcher reads the same content → suppressed.
        let guard = WritebackGuard::new();
        guard.suppress(item.content_hash.clone());
        assert!(guard.should_skip(&item.content_hash));
    }

    // Real clipboard image path: set_image → read_with_capture → build_item stores the
    // original/thumbnail → upsert. Covers the OS clipboard step synthetic payloads cannot reach.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "touches the real system clipboard; run with --ignored on a desktop session"]
    async fn end_to_end_image_stores_and_ingests() {
        use clipboard_rs::common::RustImage;

        let pool = memory_pool().await;
        let (_dir, store) = temp_image_store();

        let item = {
            let _serial = crate::clipboard::test_lock::serial();
            let png = {
                use std::io::Cursor;
                let buf = image::RgbaImage::from_pixel(40, 24, image::Rgba([7, 8, 9, 255]));
                let mut out = Cursor::new(Vec::new());
                image::DynamicImage::ImageRgba8(buf)
                    .write_to(&mut out, image::ImageFormat::Png)
                    .unwrap();
                out.into_inner()
            };
            let ctx = ClipboardContext::new().unwrap();
            ctx.set_image(clipboard_rs::RustImageData::from_bytes(&png).unwrap())
                .unwrap();

            let reader = ClipboardReader::new().unwrap();
            let payload = reader
                .read_with_capture(&crate::settings::Capture::default())
                .unwrap()
                .expect("should read image");
            build_item(&store, &payload)
                .unwrap()
                .expect("image should map to item")
        };

        assert_eq!(item.kind, crate::db::models::ClipboardKind::Image);
        assert!(item.content.ends_with(".png"));
        assert!(item.width.unwrap() > 0 && item.height.unwrap() > 0);
        // The copy hot path only stores the original; the thumbnail is lazy and not there yet.
        assert!(store.origin_path(&item.content).unwrap().exists());
        assert!(!store.thumbnail_path(&item.content).unwrap().exists());
        // Like the frontend's first image request: the thumbnail is made on demand.
        assert!(store.ensure_thumbnail(&item.content).unwrap().exists());

        let result = upsert_item(&pool, &item, Utc::now()).await.unwrap();
        assert!(!result.deduplicated);
        assert_eq!(
            find_item_by_id(&pool, &result.id)
                .await
                .unwrap()
                .unwrap()
                .kind,
            crate::db::models::ClipboardKind::Image
        );
    }

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!("plico-watcher-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }
}
