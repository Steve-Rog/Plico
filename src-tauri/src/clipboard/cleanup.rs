//! History cleanup task: trims by `clipboard.history.retention` + `maxCount` on a schedule.
//!
//! Runs once at startup, then at the interval the user set, reading the latest settings from
//! `SettingsStore` each time, so a new retention or limit applies without a restart. Pinned and
//! favorite items and items in a pinboard are always kept (guaranteed by [`cleanup_history`]).

use std::time::{Duration, Instant};

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use tauri::{AppHandle, Manager};

use super::storage::ImageStore;
use super::updated::{emit_updated, ClipboardUpdated};
use crate::db::items::{cleanup_history, clear_items};
use crate::settings::{Retention, RetentionUnit, SettingsStore};

/// How often the scheduler checks settings and due time; the cleanup itself only runs when due.
const SCHEDULER_TICK_INTERVAL: Duration = Duration::from_secs(60);
/// Sweep abandoned edit files even when normal history retention is disabled.
const EDIT_SWEEP_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// Image files younger than this are never swept: a capture may have written its file just before
/// inserting the row.
const ORPHAN_MIN_AGE: Duration = Duration::from_secs(10 * 60);

/// Once per launch: removes image files left behind by a crash during the undo window of a delete,
/// and file thumbnails no files item uses any more.
async fn sweep_orphan_images(app: &AppHandle) {
    let Some(db) = app.try_state::<crate::db::DatabaseState>() else {
        return;
    };
    let pool = db.pool().await;
    super::link_preview::sweep(app, &pool).await;
    let referenced = match crate::db::items::image_file_names(&pool).await {
        Ok(names) => names,
        Err(err) => {
            log::warn!("orphan image sweep skipped: {err}");
            return;
        }
    };

    let data_root = match crate::core::paths::app_data_dir(app) {
        Ok(root) => root,
        Err(err) => {
            log::warn!("orphan image sweep skipped: {err}");
            return;
        }
    };
    match app
        .state::<ImageStore>()
        .sweep_orphans(&data_root, &referenced, ORPHAN_MIN_AGE)
    {
        Ok((0, _)) => {}
        Ok((files, bytes)) => {
            log::info!("orphan image sweep: removed {files} files, freed {bytes} bytes");
        }
        Err(err) => log::warn!("orphan image sweep failed: {err}"),
    }

    sweep_file_thumbnails(app, &pool, ORPHAN_MIN_AGE).await;
}

/// Removes the file thumbnails no files item uses any more; only logged, like the image sweep.
async fn sweep_file_thumbnails(app: &AppHandle, pool: &sqlx::SqlitePool, min_age: Duration) {
    let data_root = match crate::core::paths::app_data_dir(app) {
        Ok(root) => root,
        Err(err) => {
            log::warn!("file thumbnail sweep skipped: {err}");
            return;
        }
    };
    let store = app.state::<ImageStore>();
    match super::file_thumbnail::sweep(pool, &store, data_root, min_age).await {
        Ok((0, _)) => {}
        Ok((files, bytes)) => {
            log::info!("file thumbnail sweep: removed {files} files, freed {bytes} bytes");
        }
        Err(err) => log::warn!("file thumbnail sweep failed: {err}"),
    }
}

/// Starts the history cleanup task: one cleanup right away, then one per configured interval.
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        clean_database(&app).await;
        super::image_edit::sweep_expired(&app).await;
        let mut last_edit_sweep = Instant::now();
        sweep_orphan_images(&app).await;
        run_once(&app).await;
        let mut last_cleanup_at = Instant::now();
        let mut ticker = tokio::time::interval(SCHEDULER_TICK_INTERVAL);
        ticker.tick().await;

        loop {
            ticker.tick().await;
            if last_edit_sweep.elapsed() >= EDIT_SWEEP_INTERVAL {
                super::image_edit::sweep_expired(&app).await;
                last_edit_sweep = Instant::now();
            }
            let Some(interval) = cleanup_interval(&app) else {
                continue;
            };

            if last_cleanup_at.elapsed() < interval {
                continue;
            }

            run_once(&app).await;
            last_cleanup_at = Instant::now();
        }
    });
}

/// At startup: erases what older versions left behind in the database (once), and what a crash right
/// after a deletion left in the WAL; then uncovers the cards they masked by mistake (once).
async fn clean_database(app: &AppHandle) {
    let Some(db) = app.try_state::<crate::db::DatabaseState>() else {
        return;
    };
    let pool = db.pool().await;
    let started = Instant::now();
    match crate::db::erase::clean_residue(&pool).await {
        Ok(true) => log::info!(
            "database: erased the residue of old deletions in {} ms",
            started.elapsed().as_millis()
        ),
        Ok(false) => {
            crate::db::erase::truncate_wal(&pool).await;
        }
        Err(err) => log::warn!("database: erasing the residue of old deletions failed: {err}"),
    }

    match crate::db::recheck::uncover_false_tokens(&pool).await {
        Ok(0) => {}
        Ok(uncovered) => {
            log::info!("database: uncovered {uncovered} item(s) masked by mistake");
            emit_updated(app, ClipboardUpdated::imported(false));
        }
        Err(err) => log::warn!("database: recheck of sensitive items failed: {err}"),
    }
}

async fn run_once(app: &AppHandle) {
    let history = match app.try_state::<SettingsStore>() {
        Some(store) => store.snapshot().clipboard.history,
        None => return,
    };

    let cutoff = retention_cutoff(&history.retention, Utc::now());
    let max = (history.max_count > 0).then_some(history.max_count);

    if cutoff.is_none() && max.is_none() {
        return;
    }

    let history = super::image_edit::lock_history(app).await;
    let pool = app.state::<crate::db::DatabaseState>().pool().await;
    match cleanup_history(&pool, cutoff, max).await {
        Ok(outcome) if outcome.removed == 0 => {}
        Ok(outcome) => {
            super::image_edit::clear_copies(app, outcome.removed_image_ids).await;
            remove_images(app, &outcome.image_files);
            drop(history);
            sweep_file_thumbnails(app, &pool, Duration::ZERO).await;
            super::link_preview::prune(app, &pool).await;
            crate::db::erase::truncate_wal(&pool).await;
            log::info!("history cleanup removed {} item(s)", outcome.removed);
            emit_updated(app, ClipboardUpdated::cleanup(outcome.removed, false));
        }
        Err(err) => log::warn!("history cleanup failed: {err}"),
    }
}

/// Clears the history (favorites / pinned only when asked, items in a pinboard never), deletes
/// the image files, file thumbnails and link previews of the removed items, then broadcasts a
/// list refresh. Returns how many were removed.
pub async fn clear(
    app: &AppHandle,
    db: &crate::db::DatabaseState,
    delete_favorites: bool,
    delete_pinned: bool,
) -> crate::core::Result<u64> {
    let history = super::image_edit::lock_history(app).await;
    let pool = db.pool().await;
    let outcome = clear_items(&pool, delete_favorites, delete_pinned).await?;
    super::image_edit::clear_copies(app, outcome.removed_image_ids).await;
    remove_images(app, &outcome.image_files);
    drop(history);
    sweep_file_thumbnails(app, &pool, Duration::ZERO).await;
    super::link_preview::prune(app, &pool).await;
    crate::db::erase::truncate_wal(&pool).await;

    // `cleared` tells the list the user wiped the history (back to the start), unlike a scheduled
    // cleanup that only trims old items.
    emit_updated(app, ClipboardUpdated::cleanup(outcome.removed, true));

    Ok(outcome.removed)
}

/// The current cleanup interval. `0` turns periodic cleanup off.
fn cleanup_interval(app: &AppHandle) -> Option<Duration> {
    let store = app.try_state::<SettingsStore>()?;
    let hours = store.snapshot().clipboard.history.cleanup_interval_hours;

    if hours == 0 {
        return None;
    }

    Some(Duration::from_secs(u64::from(hours) * 60 * 60))
}

/// Deletes the image files (original + thumbnail) of cleaned-up image items. A missing
/// `ImageStore` or a failed delete is only logged: the cleanup itself succeeded, and a leftover
/// file only takes disk space.
fn remove_images(app: &AppHandle, file_names: &[String]) {
    if file_names.is_empty() {
        return;
    }
    let Some(store) = app.try_state::<ImageStore>() else {
        log::warn!(
            "image store unavailable; skip removing {} image file(s)",
            file_names.len()
        );
        return;
    };
    for file_name in file_names {
        if let Err(err) = store.remove(file_name) {
            log::warn!("remove cleaned image {file_name} failed: {err}");
        }
    }
}

/// `Retention` → absolute cutoff time. `Forever` or `value == 0` means disabled.
/// A month counts as 30 days (same as the frontend shows; no calendar library).
fn retention_cutoff(r: &Retention, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if r.value == 0 {
        return None;
    }
    let dur = match r.unit {
        RetentionUnit::Forever => return None,
        RetentionUnit::Hours => ChronoDuration::hours(r.value as i64),
        RetentionUnit::Days => ChronoDuration::days(r.value as i64),
        RetentionUnit::Weeks => ChronoDuration::weeks(r.value as i64),
        RetentionUnit::Months => ChronoDuration::days((r.value as i64) * 30),
    };
    Some(now - dur)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_700_000_000, 0).unwrap()
    }

    #[test]
    fn retention_cutoff_returns_none_when_disabled() {
        assert!(retention_cutoff(
            &Retention {
                value: 0,
                unit: RetentionUnit::Days
            },
            now()
        )
        .is_none());
        assert!(retention_cutoff(
            &Retention {
                value: 7,
                unit: RetentionUnit::Forever
            },
            now()
        )
        .is_none());
    }

    #[test]
    fn retention_cutoff_subtracts_by_unit() {
        let n = now();
        assert_eq!(
            retention_cutoff(
                &Retention {
                    value: 2,
                    unit: RetentionUnit::Hours
                },
                n
            ),
            Some(n - ChronoDuration::hours(2))
        );
        assert_eq!(
            retention_cutoff(
                &Retention {
                    value: 3,
                    unit: RetentionUnit::Days
                },
                n
            ),
            Some(n - ChronoDuration::days(3))
        );
        assert_eq!(
            retention_cutoff(
                &Retention {
                    value: 1,
                    unit: RetentionUnit::Weeks
                },
                n
            ),
            Some(n - ChronoDuration::weeks(1))
        );
        assert_eq!(
            retention_cutoff(
                &Retention {
                    value: 1,
                    unit: RetentionUnit::Months
                },
                n
            ),
            Some(n - ChronoDuration::days(30))
        );
    }
}
