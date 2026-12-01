//! Update notice: once a day, one HTTPS `GET` of the `latest.json` attached to the newest GitHub
//! Release, then a tray item and a Preferences card when a newer version exists. Nothing is
//! installed or downloaded: the notice opens the release page in the browser.
//!
//! The request carries no clipboard data, settings or identifier beyond a generic User-Agent, and
//! runs only while `general.checkUpdates` is on and onboarding (which tells the user about it) is
//! done.

mod feed;

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

pub use feed::AvailableUpdate;
use feed::MAX_FEED_BYTES;

use crate::settings::SettingsStore;

pub const UPDATE_AVAILABLE_EVENT: &str = "update://available";

const FEED_URL: &str = "https://github.com/Steve-Rog/Plico/releases/latest/download/latest.json";
/// Leaves startup (database, windows, hooks) alone before the first request; a few minutes of
/// jitter on top keep the request from marking the exact launch time.
const STARTUP_DELAY: Duration = Duration::from_secs(30);
const STARTUP_JITTER_SECS: u64 = 270;
const TICK: Duration = Duration::from_secs(60 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// After a network failure (offline at startup), try again sooner than a day.
const RETRY_AFTER_FAILURE: Duration = Duration::from_secs(3 * 60 * 60);
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REDIRECTS: usize = 5;

/// What the last check found, plus the wake-up for the scheduler.
#[derive(Default)]
pub struct UpdateNotice {
    available: Mutex<Option<AvailableUpdate>>,
    wake: Arc<Notify>,
}

impl UpdateNotice {
    pub fn available(&self) -> Option<AvailableUpdate> {
        self.available
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Stores `next`; returns whether it changed.
    fn replace(&self, next: Option<AvailableUpdate>) -> bool {
        let mut guard = self
            .available
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *guard == next {
            return false;
        }
        *guard = next;
        true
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
    let enabled = app
        .try_state::<SettingsStore>()
        .is_some_and(|store| store.snapshot().general.check_updates);
    if !enabled {
        return None;
    }
    app.try_state::<UpdateNotice>()
        .and_then(|notice| notice.available())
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
/// answer (including "no release yet" or a refused feed) counts as a check.
async fn check(app: &AppHandle) -> bool {
    let current = app.package_info().version.clone();
    let body = match fetch().await {
        Ok(Some(body)) => body,
        Ok(None) => {
            log::info!("update check: no published release yet");
            publish(app, None);
            return true;
        }
        Err(err) => {
            log::warn!("update check failed: {err:#}");
            return false;
        }
    };

    match feed::evaluate(&body, &current, std::env::consts::OS) {
        Ok(found) => {
            match &found {
                Some(update) => log::info!("update check: Plico {} available", update.version),
                None => log::info!("update check: up to date ({current})"),
            }
            publish(app, found);
        }
        Err(err) => log::warn!("update check: feed refused: {err}"),
    }
    true
}

/// Stores the result; on a change, tells the windows and rebuilds the tray menu.
fn publish(app: &AppHandle, found: Option<AvailableUpdate>) {
    let Some(notice) = app.try_state::<UpdateNotice>() else {
        return;
    };
    if !notice.replace(found.clone()) {
        return;
    }
    if let Err(err) = app.emit(UPDATE_AVAILABLE_EVENT, &found) {
        log::warn!("emit update notice failed: {err}");
    }
    // The tray menu calls each block on a main-thread round trip: keep them off the runtime.
    let tray_app = app.clone();
    if let Err(err) = app.run_on_main_thread(move || crate::tray::refresh(&tray_app)) {
        log::warn!("schedule tray refresh after update notice failed: {err}");
    }
}

/// The feed body, or `None` when the repository has no published release (404).
async fn fetch() -> anyhow::Result<Option<Vec<u8>>> {
    use anyhow::Context;

    let (url, https_only) = feed_url();
    let client = client(https_only)?;
    let mut response = client.get(url).send().await.context("request")?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        anyhow::bail!("HTTP {}", response.status());
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.context("read body")? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_FEED_BYTES {
            anyhow::bail!("feed larger than {MAX_FEED_BYTES} bytes");
        }
    }
    Ok(Some(body))
}

/// The feed address. Debug builds only: `PLICO_UPDATE_FEED` points it at a test server (plain
/// HTTP allowed) for end-to-end checks.
fn feed_url() -> (String, bool) {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("PLICO_UPDATE_FEED") {
        return (url, false);
    }
    (FEED_URL.to_owned(), true)
}

fn client(https_only: bool) -> anyhow::Result<reqwest::Client> {
    // reqwest is built without a bundled crypto provider.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }

    Ok(reqwest::Client::builder()
        .timeout(TIMEOUT)
        .connect_timeout(TIMEOUT)
        .https_only(https_only)
        .user_agent(concat!(
            "Plico/",
            env!("CARGO_PKG_VERSION"),
            " (update check)"
        ))
        .redirect(reqwest::redirect::Policy::limited(MAX_REDIRECTS))
        .build()?)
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
    fn jitter_stays_in_range() {
        assert!(startup_jitter() <= Duration::from_secs(STARTUP_JITTER_SECS));
    }
}
