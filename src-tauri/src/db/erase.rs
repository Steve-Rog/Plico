//! Erasing: deleted content must not stay readable in the database files or in a later backup.
//!
//! SQLite only unlinks what it deletes. Three places keep it, each with its own answer:
//! - free space in the main file: `PRAGMA secure_delete`, on for every connection ([`super::init`]),
//!   overwrites it with zeros;
//! - the FTS5 index keeps the entries of a deleted row (trigrams with positions, enough to rebuild
//!   the text) until its segments merge: its `secure-delete` option removes them with the row. It
//!   is stored in the index, which older Plico versions still read (FTS5 3.42 or later);
//! - the WAL keeps older versions of the pages: [`truncate_wal`] after a deletion.
//!
//! Databases from before this had none of it: [`clean_residue`] rewrites them once.

use anyhow::Context;
use sqlx::{Sqlite, SqlitePool, Transaction};
use tokio::sync::Mutex;

use crate::core::Result;

/// `PRAGMA user_version` of a database whose old residue was cleaned; the next step is
/// [`super::recheck`]. It lives in the file, so a
/// restored old backup is cleaned too.
pub(super) const CLEANED_VERSION: i64 = 1;

/// One clean-up at a time: startup, a backup export and an import can all ask for it.
static CLEANING: Mutex<()> = Mutex::const_new(());

/// Turns on the FTS5 `secure-delete` option, once per database.
pub(super) async fn enable_index_erase(pool: &SqlitePool) -> Result<()> {
    let enabled: Option<i64> =
        sqlx::query_scalar("SELECT v FROM clipboard_items_fts_config WHERE k = 'secure-delete'")
            .fetch_optional(pool)
            .await
            .context("failed to read the search index options")?;
    if enabled == Some(1) {
        return Ok(());
    }

    sqlx::query(
        "INSERT INTO clipboard_items_fts (clipboard_items_fts, rank) VALUES ('secure-delete', 1)",
    )
    .execute(pool)
    .await
    .context("failed to turn on erasing in the search index")?;
    Ok(())
}

/// Prepares a transaction that deletes many rows. Erasing index entries row by row gets very slow
/// in bulk (20 s to clear 5,000 items), so the option goes off until [`finish_bulk`] erases them
/// all at once. A rollback restores it.
pub(super) async fn begin_bulk(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
    sqlx::query(
        "INSERT INTO clipboard_items_fts (clipboard_items_fts, rank) VALUES ('secure-delete', 0)",
    )
    .execute(&mut **tx)
    .await
    .context("failed to prepare the search index for a bulk delete")?;
    Ok(())
}

/// Merges the whole index, which drops the entries of the rows deleted since [`begin_bulk`].
pub(super) async fn finish_bulk(tx: &mut Transaction<'_, Sqlite>) -> Result<()> {
    sqlx::query("INSERT INTO clipboard_items_fts (clipboard_items_fts) VALUES ('optimize')")
        .execute(&mut **tx)
        .await
        .context("failed to erase deleted items from the search index")?;
    sqlx::query(
        "INSERT INTO clipboard_items_fts (clipboard_items_fts, rank) VALUES ('secure-delete', 1)",
    )
    .execute(&mut **tx)
    .await
    .context("failed to turn erasing in the search index back on")?;
    Ok(())
}

/// Moves the WAL into the main file and empties it, so pages from before a deletion do not stay
/// there. Returns whether it did. Only logged on failure: the deletion itself succeeded, and the
/// next call tries again.
pub async fn truncate_wal(pool: &SqlitePool) -> bool {
    match checkpoint(pool).await {
        Ok(true) => return true,
        Ok(false) => log::warn!("database busy: the WAL is emptied after the next deletion"),
        Err(err) => log::warn!("empty the WAL after a deletion failed: {err}"),
    }

    false
}

/// Returns whether the WAL is empty now. While it waits for readers no one can write, so it gives
/// up much sooner than a write does ([`super::init`]).
async fn checkpoint(pool: &SqlitePool) -> sqlx::Result<bool> {
    let mut conn = pool.acquire().await?;
    sqlx::query("PRAGMA busy_timeout = 1500")
        .execute(&mut *conn)
        .await?;
    let outcome = sqlx::query_as::<_, (i64, i64, i64)>("PRAGMA wal_checkpoint(TRUNCATE)")
        .fetch_one(&mut *conn)
        .await;
    sqlx::query("PRAGMA busy_timeout = 60000")
        .execute(&mut *conn)
        .await?;

    Ok(outcome?.0 == 0)
}

/// Once per database: rewrites it without the content deleted before erasing existed. Returns
/// whether it ran. About 0.7 s for 5,000 items and 10 s for 50,000, during which writes wait:
/// run it in the background. An interrupted run starts over next time.
pub async fn clean_residue(pool: &SqlitePool) -> Result<bool> {
    let _cleaning = CLEANING.lock().await;
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .context("failed to read the database clean-up state")?;
    if version >= CLEANED_VERSION {
        return Ok(false);
    }

    // The index is rebuilt after the VACUUM, which may renumber the rowids it points to.
    for statement in [
        "VACUUM",
        "INSERT INTO clipboard_items_fts (clipboard_items_fts) VALUES ('rebuild')",
    ] {
        sqlx::query(statement)
            .execute(pool)
            .await
            .context("failed to clean deleted content from the database")?;
    }
    // Not marked as clean while old pages may still be in the WAL or the main file.
    if !truncate_wal(pool).await {
        return Ok(true);
    }
    sqlx::query("PRAGMA user_version = 1")
        .execute(pool)
        .await
        .context("failed to save the database clean-up state")?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sqlx::SqlitePool;

    use super::*;
    use crate::db::items::{cleanup_history, clear_items, delete_item, insert_item};
    use crate::db::models::{ClipboardItem, ClipboardKind};
    use crate::db::test_support::{file_pool, remove_db_file};

    const SECRET: &str = "zqxjkv-unique-4471-wvbnpl";

    /// Files (main, WAL) that still hold `needle`, read as raw bytes.
    fn files_holding(path: &Path, needle: &str) -> Vec<String> {
        ["", "-wal"]
            .into_iter()
            .filter(|suffix| {
                let mut file = path.as_os_str().to_owned();
                file.push(suffix);
                std::fs::read(file).is_ok_and(|bytes| {
                    bytes
                        .windows(needle.len())
                        .any(|window| window == needle.as_bytes())
                })
            })
            .map(|suffix| format!("db{suffix}"))
            .collect()
    }

    async fn insert(pool: &SqlitePool, id: &str, text: &str) {
        let mut item = ClipboardItem::fixture(id).with_content(ClipboardKind::Text, text);
        item.search_text = Some(text.to_owned());
        item.summary = Some(text.to_owned());
        insert_item(pool, &item).await.unwrap();
    }

    /// Entries of the search index for a trigram, also of rows that no longer exist.
    async fn index_holds(pool: &SqlitePool, trigram: &str) -> bool {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("CREATE VIRTUAL TABLE IF NOT EXISTS temp.terms USING fts5vocab(main, clipboard_items_fts, row)")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM temp.terms WHERE term = ?)")
            .bind(trigram)
            .fetch_one(&mut *conn)
            .await
            .unwrap()
    }

    async fn check_index(pool: &SqlitePool) {
        sqlx::query(
            "INSERT INTO clipboard_items_fts (clipboard_items_fts, rank) \
             VALUES ('integrity-check', 1)",
        )
        .execute(pool)
        .await
        .expect("search index matches the items");
    }

    /// 50 ordinary items, then the secret in a short item and deep inside a long one.
    async fn seed(pool: &SqlitePool) {
        for n in 0..50 {
            insert(pool, &format!("other-{n}"), &format!("ordinary text {n}")).await;
        }
        insert(pool, "small", SECRET).await;
        let long = format!("{}{SECRET}{}", "a ".repeat(6000), "b ".repeat(6000));
        insert(pool, "long", &long).await;
    }

    async fn assert_erased(pool: &SqlitePool, path: &Path) {
        assert_eq!(files_holding(path, SECRET), Vec::<String>::new());
        // The index stores trigrams with a shared prefix cut off, so its terms are read by SQL;
        // the raw search finds the ones stored whole.
        assert!(!index_holds(pool, "zqx").await);
        assert_eq!(files_holding(path, "zqx"), Vec::<String>::new());
        check_index(pool).await;
    }

    #[tokio::test]
    async fn deleted_items_leave_no_trace() {
        let (pool, path) = file_pool("erase-one").await;
        enable_index_erase(&pool).await.unwrap();
        seed(&pool).await;
        assert!(index_holds(&pool, "zqx").await);

        delete_item(&pool, "small").await.unwrap();
        delete_item(&pool, "long").await.unwrap();
        truncate_wal(&pool).await;

        assert_erased(&pool, &path).await;
        remove_db_file(pool, &path).await;
    }

    #[tokio::test]
    async fn cleared_history_leaves_no_trace_and_keeps_erasing() {
        let (pool, path) = file_pool("erase-clear").await;
        enable_index_erase(&pool).await.unwrap();
        seed(&pool).await;

        assert_eq!(clear_items(&pool, true, true).await.unwrap().removed, 52);
        truncate_wal(&pool).await;
        assert_erased(&pool, &path).await;

        // The option is back on: a later single deletion erases too.
        seed(&pool).await;
        delete_item(&pool, "small").await.unwrap();
        delete_item(&pool, "long").await.unwrap();
        truncate_wal(&pool).await;
        assert_erased(&pool, &path).await;
        remove_db_file(pool, &path).await;
    }

    #[tokio::test]
    async fn trimmed_history_leaves_no_trace_in_small_and_bulk_runs() {
        for extra in [0, crate::db::items::BULK_DELETE_ROWS] {
            let (pool, path) = file_pool("erase-trim").await;
            enable_index_erase(&pool).await.unwrap();
            seed(&pool).await;
            for n in 0..extra {
                insert(&pool, &format!("extra-{n}"), &format!("more text {n}")).await;
            }

            let cutoff = chrono::Utc::now() + chrono::Duration::days(1);
            let removed = cleanup_history(&pool, Some(cutoff), None)
                .await
                .unwrap()
                .removed;
            truncate_wal(&pool).await;

            assert_eq!(removed, 52 + extra as u64);
            assert_erased(&pool, &path).await;
            remove_db_file(pool, &path).await;
        }
    }

    #[tokio::test]
    async fn rolled_back_bulk_delete_keeps_erasing() {
        let (pool, path) = file_pool("erase-rollback").await;
        enable_index_erase(&pool).await.unwrap();
        seed(&pool).await;

        // Each connection caches the index options: the one that rolled back and another one.
        let mut other = pool.acquire().await.unwrap();
        let mut rolled_back = pool.acquire().await.unwrap();
        let mut tx = sqlx::Connection::begin(&mut *rolled_back).await.unwrap();
        begin_bulk(&mut tx).await.unwrap();
        sqlx::query("DELETE FROM clipboard_items")
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.rollback().await.unwrap();

        for (conn, id) in [(&mut other, "small"), (&mut rolled_back, "long")] {
            sqlx::query("DELETE FROM clipboard_items WHERE id = ?")
                .bind(id)
                .execute(&mut **conn)
                .await
                .unwrap();
        }
        drop((other, rolled_back));
        truncate_wal(&pool).await;
        assert_erased(&pool, &path).await;
        remove_db_file(pool, &path).await;
    }

    #[tokio::test]
    async fn old_residue_is_cleaned_once() {
        let (pool, path) = file_pool("erase-residue").await;
        pool.close().await;
        // An older version: no erasing on any connection or in the index. Its pool is closed before
        // the new one opens, so no connection without erasing can do the clean-up.
        let live = crate::db::init::connect_options(&path);
        let old = SqlitePool::connect_with(live.clone().pragma("secure_delete", "OFF"))
            .await
            .unwrap();
        seed(&old).await;
        delete_item(&old, "small").await.unwrap();
        delete_item(&old, "long").await.unwrap();
        truncate_wal(&old).await;
        assert!(!files_holding(&path, "zqx").is_empty());
        old.close().await;

        let pool = SqlitePool::connect_with(live).await.unwrap();
        enable_index_erase(&pool).await.unwrap();
        assert!(clean_residue(&pool).await.unwrap());
        assert_erased(&pool, &path).await;
        assert!(!clean_residue(&pool).await.unwrap());
        remove_db_file(pool, &path).await;
    }
}
