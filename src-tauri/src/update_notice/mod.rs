//! Self-update: once a day, one HTTPS `GET` of the `updater.json` attached to the newest GitHub
//! Release (Tauri updater). A newer version shows a tray item, a Preferences card and, once per
//! version, a system notification with an "Update and restart" button (`toast`). Nothing is
//! downloaded until the user chooses "update": then the package is downloaded, its signature
//! checked against the public key built into the app (`plugins.updater.pubkey`), installed, and
//! Plico restarts. "Check for updates" in the tray
//! menu and in Preferences runs the same check at once.
//!
//! The request carries no clipboard data, settings or identifier beyond a generic User-Agent, and
//! runs only while `general.checkUpdates` is on and, for the daily check, once onboarding (which
//! tells the user about it) is done; a check the user asks for skips that last test.

mod feed;
mod link;
mod toast;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};
use tokio::sync::Notify;

pub use feed::AvailableUpdate;

use crate::core::sync::LockExt;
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
/// The Preferences setting of "Run as administrator" (`src/pages/Preference/config`).
const ADMIN_SETTING_ID: &str = "permissions.runAsAdministrator";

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
    /// One request at a time: the daily check and the ones the user asks for.
    check_lock: tokio::sync::Mutex<()>,
    /// How many checks the user asked for are running (the tray item shows it, disabled).
    checking: AtomicUsize,
    /// Proves that a `plico://update/install` link comes from this process's notification.
    link_token: String,
}

impl UpdateNotice {
    /// What the UI shows, without cloning the updater's handle.
    fn info(&self) -> Option<AvailableUpdate> {
        self.found
            .lock_or_recover()
            .as_ref()
            .map(|found| found.info.clone())
    }

    fn found(&self) -> Option<Found> {
        self.found.lock_or_recover().clone()
    }

    /// Stores `next`; returns whether what the UI shows changed.
    fn replace(&self, next: Option<Found>) -> bool {
        let mut guard = self.found.lock_or_recover();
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
    let notice = UpdateNotice {
        link_token: link::new_token(),
        ..UpdateNotice::default()
    };
    let wake = notice.wake.clone();
    app.manage(notice);
    toast::init(app);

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
                    publish(&app, None, Trigger::Schedule);
                    next_check = None;
                }
                Decision::Wait => {}
                Decision::Check => {
                    let wait = if locked_check(&app, Trigger::Schedule).await {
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

/// Whether a check the user asked for is running.
pub fn is_checking(app: &AppHandle) -> bool {
    app.try_state::<UpdateNotice>()
        .is_some_and(|notice| notice.checking.load(Ordering::Acquire) > 0)
}

/// Counts a check the user asked for while it runs, and refreshes the tray when it starts and
/// when it ends, also when the check is dropped midway.
struct CheckingGuard<'a> {
    app: &'a AppHandle,
    notice: &'a UpdateNotice,
}

impl<'a> CheckingGuard<'a> {
    fn start(app: &'a AppHandle, notice: &'a UpdateNotice) -> Self {
        notice.checking.fetch_add(1, Ordering::AcqRel);
        refresh_tray(app);
        Self { app, notice }
    }
}

impl Drop for CheckingGuard<'_> {
    fn drop(&mut self) {
        self.notice.checking.fetch_sub(1, Ordering::AcqRel);
        refresh_tray(self.app);
    }
}

/// Checks the feed now, for "Check for updates": the newer release, or `None` when Plico is up
/// to date (or the check is turned off). The daily schedule is left as it is. The caller tells
/// the user; the version is remembered as announced, so the daily check does not notify it again.
/// While an install runs it only answers with the update being installed: a new answer could
/// clear it mid-install.
pub async fn check_now(app: &AppHandle) -> Result<Option<AvailableUpdate>, TextKey> {
    let Some(notice) = app.try_state::<UpdateNotice>() else {
        return Err(TextKey::CheckFailed);
    };
    if !check_updates_on(app) {
        return Ok(None);
    }
    if is_installing(app) {
        return Ok(available(app));
    }

    let answered = {
        let _checking = CheckingGuard::start(app, &notice);
        locked_check(app, Trigger::User).await
    };

    if !answered {
        return Err(TextKey::CheckFailed);
    }
    let update = available(app);
    if let Some(update) = &update {
        remember_notified(app, &update.version);
    }
    Ok(update)
}

/// Tray entry point: checks in the background and always answers with a system notification,
/// the menu has nowhere else to show it.
pub fn check_from_tray(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = check_now(&app).await;
        let lang = crate::i18n::current_language(&app);
        let text = |key| crate::i18n::update::label(lang, key);
        match result {
            Ok(Some(update)) => notify_available(&app, &update.version),
            // Turned off meanwhile: the item is gone, nothing to say.
            Ok(None) if !check_updates_on(&app) => {}
            Ok(None) => {
                let version = app.package_info().version.to_string();
                notify(
                    &app,
                    text(TextKey::UpToDateTitle),
                    &text(TextKey::UpToDateBody).replace("{version}", &version),
                );
            }
            Err(key) => notify(&app, text(TextKey::CheckFailedTitle), text(key)),
        }
    });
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

/// Whether the update check is turned on in the settings.
pub fn check_updates_on(app: &AppHandle) -> bool {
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

/// Who started a check: the daily schedule announces a new version with a system notification
/// (once per version); a check the user asked for leaves telling the user to its caller.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trigger {
    Schedule,
    User,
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

/// [`check`], after any other check still running.
async fn locked_check(app: &AppHandle, trigger: Trigger) -> bool {
    let Some(notice) = app.try_state::<UpdateNotice>() else {
        return false;
    };
    let _one_at_a_time = notice.check_lock.lock().await;
    check(app, trigger).await
}

/// One request. Returns false on a network failure, retried after [`RETRY_AFTER_FAILURE`]; an
/// answer (including "no feed yet" or "no build for this platform") counts as a check.
async fn check(app: &AppHandle, trigger: Trigger) -> bool {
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
            publish(app, None, trigger);
        }
        Ok(Some(update)) => {
            log::info!("update check: Plico {} available", update.version);
            let info = feed::describe(&update.version, update.body.as_deref());
            publish(app, Some(Found { info, update }), trigger);
        }
        Ok(None) => {
            log::info!("update check: up to date ({})", app.package_info().version);
            publish(app, None, trigger);
        }
        // The newest release has no updater feed (404, releases before 1.2.2) or no package for
        // this OS / architecture: an answer, not a failure.
        Err(Error::ReleaseNotFound) => {
            log::info!("update check: the newest release has no updater feed");
            publish(app, None, trigger);
        }
        Err(Error::TargetsNotFound(targets)) => {
            log::info!("update check: no package for {targets:?}");
            publish(app, None, trigger);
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

/// Stores the result; on a change, tells the windows, rebuilds the tray menu and, for the daily
/// check, the first time a version is seen, shows the system notification.
fn publish(app: &AppHandle, found: Option<Found>, trigger: Trigger) {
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
    if let (Some(info), Trigger::Schedule) = (info, trigger) {
        notify_once(app, &info.version);
    }
}

/// The system notification for `version`, unless it was already shown for it (remembered in
/// the state folder across restarts, so a daily check does not repeat it).
fn notify_once(app: &AppHandle, version: &str) {
    let Some(path) = notified_path(app) else {
        return;
    };
    // A few bytes, once per new version: plain std::fs is fine on the runtime here.
    let already = std::fs::read_to_string(&path).is_ok_and(|seen| seen.trim() == version);
    if already {
        return;
    }

    notify_available(app, version);
    remember_notified(app, version);
}

/// The notification for a newer `version`, with its "Update and restart" button.
fn notify_available(app: &AppHandle, version: &str) {
    let lang = crate::i18n::current_language(app);
    let text = |key| crate::i18n::update::label(lang, key);
    let title = text(TextKey::AvailableTitle).replace("{version}", version);
    toast::show_available(
        app,
        &toast::AvailableText {
            title: &title,
            body: text(TextKey::AvailableBody),
            plain_body: text(TextKey::AvailableBodyPlain),
            button: text(TextKey::InstallButton),
        },
    );
}

/// The notification's "Update and restart": installs the update found by the last check. While
/// an install runs, or when the update is gone (check turned off, newer check), it opens
/// Preferences instead, where the card shows what is going on.
fn install_from_notification(app: &AppHandle) {
    if is_installing(app) || available(app).is_none() {
        open_preferences(app);
        return;
    }
    log::info!("update: install chosen from the notification");
    install_from_tray(app);
}

/// Shows Preferences, whose sidebar has the update card. Safe from any thread.
fn open_preferences(app: &AppHandle) {
    let main_app = app.clone();
    let scheduled = app.run_on_main_thread(move || {
        let shown = crate::window::show_window(&main_app, crate::window::PREFERENCE_WINDOW_LABEL);
        if let Err(err) = shown {
            log::warn!("update notification: open Preferences failed: {err:?}");
        }
    });
    if let Err(err) = scheduled {
        log::warn!("update notification: schedule opening Preferences failed: {err}");
    }
}

/// The token the notification puts in its install link.
#[cfg(target_os = "windows")]
fn link_token(app: &AppHandle) -> String {
    app.try_state::<UpdateNotice>()
        .map(|notice| notice.link_token.clone())
        .unwrap_or_default()
}

/// A `plico://update/…` link among a second instance's arguments (a click on the Windows
/// notification): installs for the button's link when it carries this process's token, opens
/// Preferences for anything else. Returns whether there was a link.
pub fn handle_link_args(app: &AppHandle, args: &[String]) -> bool {
    let Some(link) = link::find(args) else {
        return false;
    };
    let token_ok = |token: &str| {
        app.try_state::<UpdateNotice>()
            .is_some_and(|notice| !token.is_empty() && notice.link_token == token)
    };
    match link {
        link::Link::Install { token } if token_ok(&token) => install_from_notification(app),
        link::Link::Install { .. } => {
            log::info!("update link without this session's token: opening Preferences");
            open_preferences(app);
        }
        link::Link::AdminTasks => open_admin_preferences(app),
        link::Link::Open => open_preferences(app),
    }
    true
}

/// The system notification about stale "Run as administrator" tasks (see
/// [`crate::admin::has_stale_scheduled_tasks`]); a click opens Preferences on that setting,
/// where they can be removed.
#[cfg(target_os = "windows")]
pub fn notify_stale_admin_tasks(app: &AppHandle) {
    use crate::i18n::admin::{label, Key};

    let lang = crate::i18n::current_language(app);
    toast::show_admin_tasks(
        app,
        label(lang, Key::StaleTasksTitle),
        label(lang, Key::StaleTasksBody),
    );
}

/// Shows Preferences on "Run as administrator". Safe from any thread.
fn open_admin_preferences(app: &AppHandle) {
    let main_app = app.clone();
    let scheduled = app.run_on_main_thread(move || {
        let shown =
            crate::window::open_preference_with_highlight(&main_app, ADMIN_SETTING_ID.to_owned());
        if let Err(err) = shown {
            log::warn!("administrator tasks notification: open Preferences failed: {err:?}");
        }
    });
    if let Err(err) = scheduled {
        log::warn!("administrator tasks notification: schedule opening Preferences failed: {err}");
    }
}

/// Whether `args` carry a `plico://` link (a launch by a click on the update notification, or by
/// any program that opens such a link).
#[cfg(target_os = "windows")]
pub fn is_link_launch(args: &[String]) -> bool {
    link::find(args).is_some()
}

/// Whether `args` carry the link of the stale administrator tasks notification.
#[cfg(target_os = "windows")]
pub fn is_admin_tasks_link(args: &[String]) -> bool {
    link::find(args) == Some(link::Link::AdminTasks)
}

/// Plico started by a click on an update notification shown before it quit: opens Preferences
/// and checks at once, so the update card fills in without waiting for the daily check. The
/// link's token belonged to the old process: nothing is installed from it. Returns whether there
/// was a link.
#[cfg(target_os = "windows")]
pub fn handle_launch_link(app: &AppHandle, args: &[String]) -> bool {
    let Some(found) = link::find(args) else {
        return false;
    };
    if found == link::Link::AdminTasks {
        log::info!("started from the administrator tasks notification");
        open_admin_preferences(app);
        return true;
    }
    log::info!("update: started from an update notification");
    open_preferences(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(key) = check_now(&app).await {
            log::warn!("update check after a notification launch failed: {key:?}");
        }
    });
    true
}

/// Records `version` as announced, so [`notify_once`] stays quiet for it.
fn remember_notified(app: &AppHandle, version: &str) {
    let Some(path) = notified_path(app) else {
        return;
    };
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, version));
    if let Err(err) = saved {
        log::warn!("update notification: remember {version} failed: {err}");
    }
}

/// The file with the last version announced, in the state folder.
fn notified_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    match crate::core::paths::state_dir(app) {
        Ok(dir) => Some(dir.join(NOTIFIED_FILE)),
        Err(err) => {
            log::warn!("update notification: state folder unavailable: {err}");
            None
        }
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
    let progress = *notice.progress.lock_or_recover();
    progress
}

/// Stores `progress` for [`progress`] and sends it to the windows.
fn emit_progress(app: &AppHandle, progress: Option<UpdateProgress>) {
    if let Some(notice) = app.try_state::<UpdateNotice>() {
        *notice.progress.lock_or_recover() = progress;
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
