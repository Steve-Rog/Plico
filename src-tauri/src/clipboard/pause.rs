//! The user's capture pause: until resumed, or for a length of time picked in the tray panel.
//!
//! The state lives in [`WatcherPause`] and is not saved: a new launch always records. The end of
//! a timed pause follows the wall clock, so a Mac that slept through it resumes on wake.

use std::time::Duration;

use chrono::{DateTime, Days, Local, NaiveTime, TimeDelta};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::WatcherPause;

const CAPTURE_PAUSE_EVENT: &str = "clipboard://pause";
/// How often a running pause compares the clock with its end.
const TICK: Duration = Duration::from_secs(20);
/// "Until tomorrow" ends at this hour, not at midnight: a pause taken late in the evening would
/// otherwise last minutes.
const TOMORROW_HOUR: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PauseLength {
    QuarterHour,
    Hour,
    Tomorrow,
    UntilResumed,
}

impl PauseLength {
    /// When a pause taken `now` ends; `None` lasts until the user resumes.
    fn end(self, now: DateTime<Local>) -> Option<DateTime<Local>> {
        match self {
            Self::QuarterHour => Some(now + TimeDelta::minutes(15)),
            Self::Hour => Some(now + TimeDelta::hours(1)),
            Self::Tomorrow => now
                .date_naive()
                .checked_add_days(Days::new(1))
                .zip(NaiveTime::from_hms_opt(TOMORROW_HOUR, 0, 0))
                .and_then(|(day, time)| day.and_time(time).and_local_timezone(Local).earliest())
                // A clock change skips that hour: a day from now is close enough.
                .or(Some(now + TimeDelta::days(1))),
            Self::UntilResumed => None,
        }
    }
}

/// What the tray panel shows, and the payload of [`CAPTURE_PAUSE_EVENT`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct PauseStatus {
    pub paused: bool,
    pub until: Option<DateTime<Local>>,
}

pub fn status(app: &AppHandle) -> PauseStatus {
    app.try_state::<WatcherPause>()
        .map(|pause| pause.user_pause())
        .unwrap_or_default()
}

/// Pauses capture for `length`, replacing a pause already running.
pub fn pause(app: &AppHandle, length: PauseLength) {
    let Some(state) = app.try_state::<WatcherPause>() else {
        return;
    };
    let until = length.end(Local::now());
    state.set_user_pause(PauseStatus {
        paused: true,
        until,
    });
    log::info!("clipboard capture paused ({length:?})");
    publish(app);

    if let Some(until) = until {
        let app = app.clone();
        tauri::async_runtime::spawn(resume_at(app, until));
    }
}

pub fn resume(app: &AppHandle) {
    let Some(state) = app.try_state::<WatcherPause>() else {
        return;
    };
    state.set_user_pause(PauseStatus::default());
    log::info!("clipboard capture resumed");
    publish(app);
}

/// Ends the pause that finishes at `until`; stops early when the user ended or replaced it.
async fn resume_at(app: AppHandle, until: DateTime<Local>) {
    loop {
        let left = (until - Local::now()).to_std().unwrap_or_default();
        tokio::time::sleep(left.min(TICK)).await;

        let Some(state) = app.try_state::<WatcherPause>() else {
            return;
        };
        if state.user_pause().until != Some(until) {
            return;
        }
        if Local::now() >= until {
            if state.end_user_pause(until) {
                log::info!("clipboard capture resumed: the pause is over");
                publish(&app);
            }
            return;
        }
    }
}

/// Tells the tray menu and the panel.
fn publish(app: &AppHandle) {
    crate::tray::refresh(app);
    if let Err(err) = app.emit(CAPTURE_PAUSE_EVENT, status(app)) {
        log::warn!("emit capture pause failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Timelike};

    use super::*;

    #[test]
    fn lengths_end_when_they_say() {
        let now = Local.with_ymd_and_hms(2026, 6, 10, 23, 50, 0).unwrap();

        assert_eq!(
            PauseLength::QuarterHour.end(now),
            Some(now + TimeDelta::minutes(15))
        );
        assert_eq!(
            PauseLength::Hour.end(now),
            Some(now + TimeDelta::minutes(60))
        );
        assert_eq!(PauseLength::UntilResumed.end(now), None);

        let tomorrow = PauseLength::Tomorrow.end(now).unwrap();
        assert_eq!(
            tomorrow.date_naive(),
            now.date_naive().checked_add_days(Days::new(1)).unwrap()
        );
        assert_eq!((tomorrow.hour(), tomorrow.minute()), (TOMORROW_HOUR, 0));
    }
}
