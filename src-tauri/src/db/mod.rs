pub mod apps;
pub mod file_icons;
pub mod groups;
pub mod init;
pub mod items;
pub mod link_previews;
mod migration_repair;
pub mod models;
pub mod path;
pub mod pinboard_rules;
pub mod state;

pub use init::init;
pub use path::db_path;
pub use state::DatabaseState;

#[cfg(test)]
pub(crate) mod test_support {
    use std::str::FromStr;

    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use sqlx::SqlitePool;

    /// In-memory pool for repository unit tests: one connection (every query hits the same
    /// in-memory DB) +
    /// foreign keys on (to test `ON DELETE SET NULL`) + the full `migrations`.
    pub async fn memory_pool() -> SqlitePool {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .expect("valid sqlite url")
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .expect("failed to open in-memory sqlite");

        crate::db::init::MIGRATOR
            .run(&pool)
            .await
            .expect("failed to run migrations on in-memory sqlite");

        pool
    }

    /// A migrated database file with several connections, like the app's pool, for tests where
    /// writers race. Delete the returned file (and its `-wal` / `-shm`) with [`remove_db_file`].
    pub async fn file_pool(name: &str) -> (SqlitePool, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "plico-test-{name}-{}-{}.sqlite",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .expect("failed to open file sqlite");

        crate::db::init::MIGRATOR
            .run(&pool)
            .await
            .expect("failed to run migrations on file sqlite");

        (pool, path)
    }

    /// Closes the pool and deletes a database made by [`file_pool`].
    pub async fn remove_db_file(pool: SqlitePool, path: &std::path::Path) {
        pool.close().await;
        for suffix in ["", "-wal", "-shm"] {
            let mut file = path.as_os_str().to_owned();
            file.push(suffix);
            let _ = std::fs::remove_file(file);
        }
    }
}
