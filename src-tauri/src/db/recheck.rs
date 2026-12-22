//! One more look at cards masked by mistake: up to 1.7.0 the tracking data of some shop links passed
//! for a token, and copying the link again keeps the old mark.

use anyhow::Context;
use sqlx::SqlitePool;

use crate::clipboard::secrets::is_false_token;
use crate::core::Result;
use crate::db::erase;

/// `PRAGMA user_version` after the recheck; it follows [`erase::CLEANED_VERSION`]. Like that one it
/// lives in the file, so a restored old backup is rechecked too.
const RECHECKED_VERSION: i64 = 2;

/// Once per database: uncovers the text cards whose only "secret" is such a false token, and
/// returns how many. The database does not say why a card is sensitive, and a password manager can
/// be the reason, so every other sensitive card stays as it is. Waits for the next launch when
/// [`erase::clean_residue`] has not finished.
pub async fn uncover_false_tokens(pool: &SqlitePool) -> Result<u64> {
    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .context("failed to begin the recheck of sensitive items")?;
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut *tx)
        .await
        .context("failed to read the recheck state")?;
    if version != erase::CLEANED_VERSION {
        return Ok(0);
    }

    let candidates = sqlx::query_as::<_, (String, String, Option<String>)>(
        "SELECT id, content, search_text FROM clipboard_items \
         WHERE is_sensitive = 1 AND kind = 'text' AND instr(content, 'eyJ') > 0",
    )
    .fetch_all(&mut *tx)
    .await
    .context("failed to read the sensitive items to recheck")?;

    let mut uncovered = 0;
    for (id, content, plain) in candidates {
        // Formatted text keeps its plain form in `search_text`: both must be free of secrets.
        if !is_false_token(&content) || plain.is_some_and(|plain| !is_false_token(&plain)) {
            continue;
        }
        sqlx::query("UPDATE clipboard_items SET is_sensitive = 0 WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .context("failed to uncover an item")?;
        uncovered += 1;
    }

    sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA user_version = {RECHECKED_VERSION}"
    )))
    .execute(&mut *tx)
    .await
    .context("failed to save the recheck state")?;
    tx.commit()
        .await
        .context("failed to commit the recheck of sensitive items")?;

    Ok(uncovered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::items::{find_item_by_id, insert_item};
    use crate::db::models::{ClipboardItem, ClipboardKind};
    use crate::db::test_support::{file_pool, remove_db_file};

    const FALSE_TOKEN: &str =
        "https://shop.example/item?dib=eyJ2IjoiMSJ9.synthetic-part.other-part";

    async fn insert(pool: &SqlitePool, id: &str, text: &str) {
        let mut item = ClipboardItem::fixture(id).with_content(ClipboardKind::Text, text);
        item.search_text = Some(text.to_owned());
        item.is_sensitive = true;
        insert_item(pool, &item).await.unwrap();
    }

    async fn item(pool: &SqlitePool, id: &str) -> ClipboardItem {
        find_item_by_id(pool, id).await.unwrap().unwrap()
    }

    #[tokio::test]
    async fn uncovers_only_false_tokens_and_only_once() {
        let (pool, path) = file_pool("recheck").await;
        let token = [
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
            ".eyJzdWIiOiIxMjM0NTY3ODkwIn0",
            ".SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
        ]
        .concat();
        insert(&pool, "false", FALSE_TOKEN).await;
        insert(&pool, "real", &token).await;
        insert(&pool, "both", &format!("{FALSE_TOKEN} {token}")).await;
        insert(&pool, "manager", "a password manager marked this").await;
        let before = item(&pool, "false").await;

        // Not before the clean-up, which marks the database first.
        assert_eq!(uncover_false_tokens(&pool).await.unwrap(), 0);
        assert!(erase::clean_residue(&pool).await.unwrap());
        assert_eq!(uncover_false_tokens(&pool).await.unwrap(), 1);

        let after = item(&pool, "false").await;
        assert!(!after.is_sensitive);
        assert_eq!(after.updated_at, before.updated_at);
        for id in ["real", "both", "manager"] {
            assert!(item(&pool, id).await.is_sensitive, "{id}");
        }

        // Later marks are never touched, and the clean-up does not start over.
        insert(&pool, "later", &format!("{FALSE_TOKEN}&n=2")).await;
        assert!(!erase::clean_residue(&pool).await.unwrap());
        assert_eq!(uncover_false_tokens(&pool).await.unwrap(), 0);
        assert!(item(&pool, "later").await.is_sensitive);

        remove_db_file(pool, &path).await;
    }
}
