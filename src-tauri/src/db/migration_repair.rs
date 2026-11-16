use anyhow::Context;
use sqlx::migrate::{Migration, Migrator};
use sqlx::{AssertSqlSafe, SqlSafeStr, SqlitePool};

use crate::core::Result;

/// Fixes stored migration checksums that were computed over a CRLF copy of a migration file.
///
/// Windows checkouts made before `*.sql` was forced to LF in `.gitattributes` built Plico with
/// CRLF migration files, so the databases they created recorded the CRLF checksum. A later LF
/// checkout makes sqlx refuse to start ("migration N was previously applied but has been
/// modified") although the SQL is the same. A stored checksum is rewritten only when it equals
/// the checksum of the embedded migration with CRLF line endings; any other mismatch is left for
/// sqlx to report. One direction only: a build from a stale working tree that still has CRLF
/// files is caught by `crlf_checksum_differs_from_lf_checksum`. Returns how many rows were fixed.
pub async fn repair_line_ending_checksums(pool: &SqlitePool, migrator: &Migrator) -> Result<u64> {
    let table: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(pool)
    .await
    .context("failed to look for the migrations table")?;

    if table.is_none() {
        return Ok(0);
    }

    let applied: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations")
            .fetch_all(pool)
            .await
            .context("failed to read applied migrations")?;

    let mut fixed = 0;

    for (version, stored) in applied {
        let Some(migration) = migrator
            .iter()
            .find(|m| m.version == version && !m.migration_type.is_down_migration())
        else {
            continue;
        };

        if stored.as_slice() == migration.checksum.as_ref() || stored != crlf_checksum(migration) {
            continue;
        }

        sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
            .bind(migration.checksum.as_ref())
            .bind(version)
            .execute(pool)
            .await
            .with_context(|| format!("failed to fix the checksum of migration {version}"))?;

        log::warn!("migration {version}: stored checksum was for CRLF line endings, fixed");
        fixed += 1;
    }

    Ok(fixed)
}

/// Checksum sqlx would have stored for this migration if its file had CRLF line endings.
fn crlf_checksum(migration: &Migration) -> Vec<u8> {
    let crlf = migration
        .sql
        .as_str()
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");

    Migration::new(
        migration.version,
        migration.description.clone(),
        migration.migration_type,
        AssertSqlSafe(crlf).into_sql_str(),
        migration.no_tx,
    )
    .checksum
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init::MIGRATOR;
    use crate::db::test_support::memory_pool;

    async fn set_checksum(pool: &SqlitePool, version: i64, checksum: &[u8]) {
        sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
            .bind(checksum)
            .bind(version)
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn crlf_checksum_is_fixed_and_migrations_run_again() {
        let pool = memory_pool().await;
        let first = MIGRATOR.iter().next().unwrap();
        set_checksum(&pool, first.version, &crlf_checksum(first)).await;

        assert!(MIGRATOR.run(&pool).await.is_err());
        assert_eq!(
            repair_line_ending_checksums(&pool, &MIGRATOR)
                .await
                .unwrap(),
            1
        );
        MIGRATOR.run(&pool).await.unwrap();
        assert_eq!(
            repair_line_ending_checksums(&pool, &MIGRATOR)
                .await
                .unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn other_checksum_mismatch_is_left_alone() {
        let pool = memory_pool().await;
        let first = MIGRATOR.iter().next().unwrap();
        set_checksum(&pool, first.version, &[0u8; 48]).await;

        assert_eq!(
            repair_line_ending_checksums(&pool, &MIGRATOR)
                .await
                .unwrap(),
            0
        );
        assert!(MIGRATOR.run(&pool).await.is_err());
    }

    #[tokio::test]
    async fn fresh_database_without_migrations_table_is_skipped() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();

        assert_eq!(
            repair_line_ending_checksums(&pool, &MIGRATOR)
                .await
                .unwrap(),
            0
        );
    }

    #[test]
    fn crlf_checksum_differs_from_lf_checksum() {
        let first = MIGRATOR.iter().next().unwrap();

        assert!(!first.sql.as_str().contains('\r'));
        assert_ne!(crlf_checksum(first), first.checksum.as_ref());
    }
}
