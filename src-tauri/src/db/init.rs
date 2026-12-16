use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::ConnectOptions;
use sqlx::SqlitePool;
use tauri::AppHandle;

use crate::core::Result;
use crate::db::{db_path, erase, migration_repair};

/// The schema migrations embedded from `src-tauri/migrations`.
pub(crate) static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// How long a write waits for another one. Longer than any write should take, so a copy made while
/// a big history is cleared or cleaned ([`erase::clean_residue`]) is stored late, not lost.
const BUSY_TIMEOUT: Duration = Duration::from_secs(60);

/// The options of every connection to the live database. `secure_delete`: see [`erase`].
pub(crate) fn connect_options(path: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(BUSY_TIMEOUT)
        .pragma("secure_delete", "ON")
        .disable_statement_logging()
}

pub async fn init(app: &AppHandle) -> Result<SqlitePool> {
    let path = db_path(app)?;

    let pool = SqlitePoolOptions::new()
        .connect_with(connect_options(&path))
        .await
        .with_context(|| format!("failed to open sqlite database at {path:?}"))?;

    migration_repair::repair_line_ending_checksums(&pool, &MIGRATOR).await?;

    MIGRATOR
        .run(&pool)
        .await
        .context("failed to run sqlite migrations")?;
    erase::enable_index_erase(&pool).await?;

    log::info!("sqlite pool ready at {path:?}");
    Ok(pool)
}
