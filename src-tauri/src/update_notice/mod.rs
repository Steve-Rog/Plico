//! Self-update: once a day, one HTTPS `GET` of the `updater.json` attached to the newest GitHub
//! Release (Tauri updater). A newer version shows a tray item, a Preferences card and, once per
//! version, a system notification. Nothing is downloaded until the user chooses "update": then
//! the package is downloaded, its signature checked against the public key built into the app
//! (`plugins.updater.pubkey`), installed, and Plico restarts.
//!
//! The request carries no clipboard data, settings or identifier beyond a generic User-Agent, and
//! runs only while `general.checkUpdates` is on and onboarding (which tells the user about it) is
//! done.

mod feed;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};
use tokio::sync::Notify;

pub use feed::AvailableUpdate;

use crate::i18n::update::Key as TextKey;
use crate::settings::SettingsStore;

pub const UPDATE_AVAILABLE_EVENT: &str = "update://available";
pub const UPDATE_PROGRESS_EVENT: &str = "update://progress";

const FEED_URL: &str = "https://github.com/Steve-Rog/Plico/releases/latest/download/updater.json";
/// Leaves startup (database, windows, hooks) alone before the first request; a few minutes of
/// jitter on top keep the request from marking the exact launch time.
const STARTUP_DELAY: Duration = Duration::from_secs(30);
const STARTUP_JITTER_SECS: u64 = 270;
const TICK: Duration = Duration::from_secs(60 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// After a network failure (offline at startup), try again sooner than a day.
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(3 * 60 * 60);
/// The feed request; the package download has only the connect timeout (it can be slow).
const TIMEOUT: Duration = Duration::from_secs(10);
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REDIRECTS: usize = 5;
/// Progress events at most every this many bytes (a package is 8–25 MB).
const PROGRESS_STEP: u64 = 256 * 1024;
/// In the state folder: the last version the system notification announced.
const NOTIFIED_FILE: &str = "update-notified.txt";
const USER_AGENT: &str = concat!("Plico/", env!("CARGO_PKG_VERSION"), " (update check)");

/// An update the last check found: what the UI shows, and the updater's handle to install it.
#[derive(Clone)]
struct Found {
    info: AvailableUpdate,
    update: Update,
}

/// What the last check found, whether an install is running, and the scheduler's wake-up.
#[derive(Default)]
pub struct UpdateNotice {
    found: Mutex<Option<Found>>,
    installing: AtomicBool,
    /// The last progress sent, so a window that opens mid-install can show it.
    progress: Mutex<Option<UpdateProgress>>,
    wake: Arc<Notify>,
}

impl UpdateNotice {
    /// What the UI shows, without cloning the updater's handle.
    fn info(&self) -> Option<AvailableUpdate> {
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|found| found.info.clone())
    }

    fn found(&self) -> Option<Found> {
        self.found
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Stores `next`; returns whether what the UI shows changed.
    fn replace(&self, next: Option<Found>) -> bool {
        let mut guard = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        let same = match (&*guard, &next) {
            (Some(old), Some(new)) => old.info == new.info,
            (None, None) => true,
            _ => false,
        };
        *guard = next;
        !same
    }
}

/// Download progress, sent with [`UPDATE_PROGRESS_EVENT`]; `None` when no install is running.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    /// The package is downloaded and verified; the installer runs and Plico restarts.
    pub installing: bool,
}

/// Why an install failed: the text the user reads, and the cause for the log.
#[derive(Debug)]
pub struct InstallFailure {
    pub text: TextKey,
    pub cause: String,
}

impl InstallFailure {
    fn new(text: TextKey, cause: impl std::fmt::Display) -> Self {
        Self {
            text,
            cause: cause.to_string(),
        }
    }
}

/// Registers the state and starts the scheduler. Call once in setup, after the settings store.
pub fn init(app: &AppHandle) {
    let notice = UpdateNotice::default();
    let wake = notice.wake.clone();
    app.manage(notice);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Plain sleep: a settings change meanwhile must not cut the delay short; its wake permit
        // is kept and handled by the first loop round.
        tokio::time::sleep(STARTUP_DELAY + startup_jitter()).await;
        // Wall-clock time: `Instant` stops while a Mac sleeps, which would stretch "once a day"
        // into several days on a machine that sleeps every night.
        let mut next_check: Option<SystemTime> = None;

        loop {
            match should_check(&app, next_check) {
                // An install already running keeps its tray item and card until it ends.
                Decision::Off if is_installing(&app) => {}
                Decision::Off => {
                    publish(&app, None);
                    next_check = None;
                }
                Decision::Wait => {}
                Decision::Check => {
                    let wait = if check(&app).await {
                        CHECK_EVERY
                    } else {
                        RETRY_AFTER_FAILURE
                    };
                    next_check = Some(SystemTime::now() + wait);
                }
            }
            let _ = tokio::time::timeout(TICK, wake.notified()).await;
        }
    });
}

/// Wakes the scheduler after a settings change, so turning the check off hides the notice and
/// turning it on checks without waiting for the next tick. Cheap.
pub fn wake(app: &AppHandle) {
    if let Some(notice) = app.try_state::<UpdateNotice>() {
        notice.wake.notify_one();
    }
}

/// The update found by the last check, if the check is on. Reads the setting too, so turning it
/// off hides the notice at once, before the scheduler clears it.
pub fn available(app: &AppHandle) -> Option<AvailableUpdate> {
    if !check_updates_on(app) {
        return None;
    }
    app.try_state::<UpdateNotice>()
        .and_then(|notice| notice.info())
}

/// Whether an update is downloading or installing right now (the tray shows it disabled).
pub fn is_installing(app: &AppHandle) -> bool {
    app.try_state::<UpdateNotice>()
        .is_some_and(|notice| notice.installing.load(Ordering::Acquire))
}

/// Opens the release page of the update found by the last check in the default browser. Does
/// nothing when there is none (the notice was cleared meanwhile).
pub fn open_release_page(app: &AppHandle) -> anyhow::Result<()> {
    use tauri_plugin_opener::OpenerExt;

    let Some(update) = available(app) else {
        return Ok(());
    };
    app.opener().open_url(update.url, None::<&str>)?;
    Ok(())
}

/// Downloads the update found by the last check, verifies its signature, installs it and
/// restarts Plico. Returns only on failure, or at once when an install is already running.
/// On Windows the installer takes over and the process exits inside the updater, so the exit
/// clean-up runs here first.
pub async fn install(app: &AppHandle) -> Result<(), InstallFailure> {
    let Some(found) = found(app) else {
        return Err(InstallFailure::new(TextKey::NoUpdate, "no update found"));
    };
    // The updater replaces the folder of the running binary: outside an app bundle (a
    // `tauri dev` binary in target/debug) that would be the build folder.
    #[cfg(target_os = "macos")]
    if !std::env::current_exe().is_ok_and(|exe| feed::is_app_bundle_executable(&exe)) {
        return Err(InstallFailure::new(
            TextKey::InstallFailed,
            "not running from an app bundle",
        ));
    }
    let Some(notice) = app.try_state::<UpdateNotice>() else {
        return Err(InstallFailure::new(
            TextKey::NoUpdate,
            "update state missing",
        ));
    };
    if notice.installing.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    log::info!("update: installing Plico {}", found.info.version);
    refresh_tray(app);
    emit_progress(
        app,
        Some(UpdateProgress {
            downloaded: 0,
            total: None,
            installing: false,
        }),
    );

    let result = download_and_install(app, found.update).await;

    notice.installing.store(false, Ordering::Release);
    emit_progress(app, None);
    refresh_tray(app);
    result
}

/// Tray entry point: installs in the background; on failure tells the user with a notification
/// and opens the release page, so the update can still be installed by hand. Not when the
/// package failed its signature check: then the update is rejected, not offered by hand.
pub fn install_from_tray(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Err(failure) = install(&app).await else {
            return;
        };
        log::warn!("update install failed: {}", failure.cause);
        let lang = crate::i18n::current_language(&app);
        let rejected = failure.text == TextKey::SignatureInvalid;
        let body = if rejected {
            TextKey::RejectedBody
        } else {
            TextKey::FailedBody
        };
        notify(
            &app,
            crate::i18n::update::label(lang, TextKey::FailedTitle),
            crate::i18n::update::label(lang, body),
        );
        if rejected {
            return;
        }
        if let Err(err) = open_release_page(&app) {
            log::warn!("open the release page after a failed update: {err:#}");
        }
    });
}

async fn download_and_install(app: &AppHandle, update: Update) -> Result<(), InstallFailure> {
    let progress_app = app.clone();
    let mut downloaded: u64 = 0;
    let mut last_sent: u64 = 0;
    let bytes = update
        .download(
            move |chunk, total| {
                downloaded += chunk as u64;
                if downloaded - last_sent >= PROGRESS_STEP || Some(downloaded) == total {
                    last_sent = downloaded;
                    emit_progress(
                        &progress_app,
                        Some(UpdateProgress {
                            downloaded,
                            total,
                            installing: false,
                        }),
                    );
                }
            },
            || {},
        )
        .await
        .map_err(|err| InstallFailure::new(download_failure(&err), err))?;
    log::info!(
        "update: package downloaded and verified ({} bytes)",
        bytes.len()
    );
    let size = bytes.len() as u64;
    emit_progress(
        app,
        Some(UpdateProgress {
            downloaded: size,
            total: Some(size),
            installing: true,
        }),
    );

    #[cfg(target_os = "windows")]
    prepare_for_installer(app).await;

    // Unpacking and replacing the app bundle (macOS) is blocking file work.
    let installed = tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|err| InstallFailure::new(TextKey::InstallFailed, err))
        .and_then(|result| result.map_err(|err| InstallFailure::new(TextKey::InstallFailed, err)));
    // Windows: the exit clean-up above already ran, and the updater's own exit hook has hidden
    // the windows and removed the tray icon. Plico keeps working but looks gone.
    #[cfg(target_os = "windows")]
    if installed.is_err() {
        log::warn!("update: the installer did not start; relaunch Plico to get its tray back");
    }
    installed?;

    log::info!("update: installed, restarting");
    app.restart();
}

/// The text for a failed download: a package whose signature or signed version does not
/// match is rejected, anything else is a download problem.
fn download_failure(err: &tauri_plugin_updater::Error) -> TextKey {
    use tauri_plugin_updater::Error;

    match err {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => TextKey::SignatureInvalid,
        _ => TextKey::DownloadFailed,
    }
}

/// What `RunEvent::Exit` would do, for the Windows installer path that ends the process with
/// `std::process::exit` and so never reaches it: save window geometry, commit pending deletions.
#[cfg(target_os = "windows")]
async fn prepare_for_installer(app: &AppHandle) {
    if app.try_state::<crate::db::DatabaseState>().is_some() {
        crate::window::save_all_window_states(app);
    }
    crate::clipboard::finalize_pending(app).await;
}

fn check_updates_on(app: &AppHandle) -> bool {
    app.try_state::<SettingsStore>()
        .is_some_and(|store| store.snapshot().general.check_updates)
}

fn found(app: &AppHandle) -> Option<Found> {
    if !check_updates_on(app) {
        return None;
    }
    app.try_state::<UpdateNotice>()
        .and_then(|notice| notice.found())
}

enum Decision {
    Off,
    Wait,
    Check,
}

fn should_check(app: &AppHandle, next_check: Option<SystemTime>) -> Decision {
    let Some(store) = app.try_state::<SettingsStore>() else {
        return Decision::Wait;
    };
    let settings = store.snapshot();
    if !settings.general.check_updates {
        return Decision::Off;
    }
    if !settings.onboarding.completed {
        return Decision::Wait;
    }
    if is_due(next_check, SystemTime::now()) {
        Decision::Check
    } else {
        Decision::Wait
    }
}

/// Due when never checked, when the planned time has passed, or when the clock was moved back
/// so far that the plan lies more than a day ahead.
fn is_due(next_check: Option<SystemTime>, now: SystemTime) -> bool {
    let Some(next) = next_check else {
        return true;
    };
    match next.duration_since(now) {
        Ok(ahead) => ahead > CHECK_EVERY,
        Err(_) => true,
    }
}

/// 0–`STARTUP_JITTER_SECS` seconds, from the clock's sub-second part (no randomness crate).
fn startup_jitter() -> Duration {
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| u64::from(d.subsec_nanos()))
        .unwrap_or(0);
    Duration::from_secs(nanos % (STARTUP_JITTER_SECS + 1))
}

/// One request. Returns false on a network failure, retried after [`RETRY_AFTER_FAILURE`]; an
/// answer (including "no feed yet" or "no build for this platform") counts as a check.
async fn check(app: &AppHandle) -> bool {
    use tauri_plugin_updater::Error;

    let official = feed_url().1;
    let updater = match updater(app) {
        Ok(updater) => updater,
        Err(err) => {
            log::warn!("update check: updater setup failed: {err}");
            return false;
        }
    };

    match updater.check().await {
        Ok(Some(update))
            if official
                && !feed::is_release_asset(update.download_url.as_str(), &update.version) =>
        {
            log::warn!("update check: feed refused, package outside this repository's releases");
            publish(app, None);
        }
        Ok(Some(update)) => {
            log::info!("update check: Plico {} available", update.version);
            let info = feed::describe(&update.version, update.body.as_deref());
            publish(app, Some(Found { info, update }));
        }
        Ok(None) => {
            log::info!("update check: up to date ({})", app.package_info().version);
            publish(app, None);
        }
        // The newest release has no updater feed (404, releases before 1.2.2) or no package for
        // this OS / architecture: an answer, not a failure.
        Err(Error::ReleaseNotFound) => {
            log::info!("update check: the newest release has no updater feed");
            publish(app, None);
        }
        Err(Error::TargetsNotFound(targets)) => {
            log::info!("update check: no package for {targets:?}");
            publish(app, None);
        }
        Err(err) => {
            log::warn!("update check failed: {err}");
            return false;
        }
    }
    true
}

/// The updater for the daily check: this repository's feed, HTTPS only (redirects included),
/// generic User-Agent, plain newer versions only.
fn updater(app: &AppHandle) -> tauri_plugin_updater::Result<Updater> {
    let (url, https_only) = feed_url();

    app.updater_builder()
        .endpoints(vec![url.parse()?])?
        .timeout(TIMEOUT)
        .version_comparator(|current, release| feed::is_offered(&current, &release.version))
        .configure_client(move |client| {
            client
                .https_only(https_only)
                .connect_timeout(TIMEOUT)
                // No total timeout on the package (it can be slow), but a stalled one fails.
                .read_timeout(READ_TIMEOUT)
                .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
                .user_agent(USER_AGENT)
        })
        .build()
}

/// The feed address and whether it is the official one (HTTPS only, packages only from this
/// repository's releases). Debug builds only: `PLICO_UPDATE_FEED` points it at a test server
/// (plain HTTP allowed, any package URL) for end-to-end checks.
fn feed_url() -> (String, bool) {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("PLICO_UPDATE_FEED") {
        return (url, false);
    }
    (FEED_URL.to_owned(), true)
}

/// Stores the result; on a change, tells the windows, rebuilds the tray menu and, the first
/// time a version is seen, shows the system notification.
fn publish(app: &AppHandle, found: Option<Found>) {
    let Some(notice) = app.try_state::<UpdateNotice>() else {
        return;
    };
    let info = found.as_ref().map(|found| found.info.clone());
    if !notice.replace(found) {
        return;
    }
    if let Err(err) = app.emit(UPDATE_AVAILABLE_EVENT, &info) {
        log::warn!("emit update notice failed: {err}");
    }
    refresh_tray(app);
    if let Some(info) = info {
        notify_once(app, &info.version);
    }
}

/// The system notification for `version`, unless it was already shown for it (remembered in
/// the state folder across restarts, so a daily check does not repeat it).
fn notify_once(app: &AppHandle, version: &str) {
    let path = match crate::core::paths::state_dir(app) {
        Ok(dir) => dir.join(NOTIFIED_FILE),
        Err(err) => {
            log::warn!("update notification: state folder unavailable: {err}");
            return;
        }
    };
    // A few bytes, once per new version: plain std::fs is fine on the runtime here.
    let already = std::fs::read_to_string(&path).is_ok_and(|seen| seen.trim() == version);
    if already {
        return;
    }

    let lang = crate::i18n::current_language(app);
    let title =
        crate::i18n::update::label(lang, TextKey::AvailableTitle).replace("{version}", version);
    notify(
        app,
        &title,
        crate::i18n::update::label(lang, TextKey::AvailableBody),
    );
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, version));
    if let Err(err) = saved {
        log::warn!("update notification: remember {version} failed: {err}");
    }
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    use tauri_plugin_notification::NotificationExt;

    if let Err(err) = app.notification().builder().title(title).body(body).show() {
        log::warn!("show update notification failed: {err}");
    }
}

/// The install progress right now; `None` when no install runs.
pub fn progress(app: &AppHandle) -> Option<UpdateProgress> {
    let notice = app.try_state::<UpdateNotice>()?;
    let progress = *notice
        .progress
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    progress
}

/// Stores `progress` for [`progress`] and sends it to the windows.
fn emit_progress(app: &AppHandle, progress: Option<UpdateProgress>) {
    if let Some(notice) = app.try_state::<UpdateNotice>() {
        *notice
            .progress
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = progress;
    }
    if let Err(err) = app.emit(UPDATE_PROGRESS_EVENT, progress) {
        log::warn!("emit update progress failed: {err}");
    }
}

/// The tray menu calls each block on a main-thread round trip: keep them off the runtime.
fn refresh_tray(app: &AppHandle) {
    let tray_app = app.clone();
    if let Err(err) = app.run_on_main_thread(move || crate::tray::refresh(&tray_app)) {
        log::warn!("schedule tray refresh after update change failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_when_never_checked_or_time_passed() {
        let now = SystemTime::now();
        assert!(is_due(None, now));
        assert!(is_due(Some(now - Duration::from_secs(1)), now));
        assert!(!is_due(Some(now + Duration::from_secs(60)), now));
        assert!(!is_due(Some(now + CHECK_EVERY), now));
    }

    #[test]
    fn due_when_the_clock_went_back() {
        let now = SystemTime::now();
        let planned = now + CHECK_EVERY + Duration::from_secs(3600);
        assert!(is_due(Some(planned), now));
    }

    #[test]
    fn signature_failures_are_rejections() {
        use tauri_plugin_updater::Error;

        assert_eq!(
            download_failure(&Error::MissingSignedVersion),
            TextKey::SignatureInvalid
        );
        assert_eq!(
            download_failure(&Error::SignatureUtf8("x".to_owned())),
            TextKey::SignatureInvalid
        );
        assert_eq!(
            download_failure(&Error::Network("HTTP 500".to_owned())),
            TextKey::DownloadFailed
        );
    }

    #[test]
    fn jitter_stays_in_range() {
        assert!(startup_jitter() <= Duration::from_secs(STARTUP_JITTER_SECS));
    }
}
