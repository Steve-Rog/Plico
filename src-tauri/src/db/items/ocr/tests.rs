use super::*;
use crate::db::items::tests::{ids, image_row};
use crate::db::items::*;
use crate::db::models::{ClipboardItem, ClipboardItemQuery, ClipboardTypeFilter};
use crate::db::test_support::memory_pool;
use chrono::DateTime;

#[tokio::test]
async fn migration_adds_ocr_columns_waiting_for_recognition() {
    let pool = memory_pool().await;
    insert_item(&pool, &image_row("img", 1_700_000_000))
        .await
        .unwrap();

    let (text, status): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT ocr_text, ocr_status FROM clipboard_items WHERE id = 'img'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((text, status), (None, None));

    let bad = sqlx::query("UPDATE clipboard_items SET ocr_status = 'bogus' WHERE id = 'img'")
        .execute(&pool)
        .await;
    assert!(bad.is_err(), "ocr_status is limited to the known values");
}

#[tokio::test]
async fn ocr_queue_gives_newest_waiting_images_and_files_first() {
    let pool = memory_pool().await;
    insert_item(&pool, &image_row("old", 1_700_000_000))
        .await
        .unwrap();
    insert_item(&pool, &image_row("new", 1_700_000_100))
        .await
        .unwrap();
    let mut text = ClipboardItem::fixture("text");
    text.created_at = DateTime::from_timestamp(1_700_000_200, 0).unwrap();
    insert_item(&pool, &text).await.unwrap();

    let next = next_ocr_candidate(&pool).await.unwrap().unwrap();
    assert_eq!(next.id, "new");
    assert_eq!((next.width, next.height), (Some(800), Some(600)));

    assert!(claim_ocr(&pool, "new").await.unwrap());
    assert!(
        !claim_ocr(&pool, "new").await.unwrap(),
        "a row is claimed once"
    );
    mark_ocr_skipped(&pool, "new").await.unwrap();
    assert_eq!(next_ocr_candidate(&pool).await.unwrap().unwrap().id, "old");

    assert!(claim_ocr(&pool, "old").await.unwrap());
    assert!(next_ocr_candidate(&pool).await.unwrap().is_none());
    release_ocr_claim(&pool, "old").await.unwrap();
    assert_eq!(next_ocr_candidate(&pool).await.unwrap().unwrap().id, "old");
    assert!(claim_ocr(&pool, "old").await.unwrap());
    store_ocr_text(&pool, "old", None, None).await.unwrap();
    assert!(next_ocr_candidate(&pool).await.unwrap().is_none());

    let status: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT id, ocr_status FROM clipboard_items ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        status,
        [
            ("new".to_owned(), Some("skipped".to_owned())),
            ("old".to_owned(), Some("done".to_owned())),
            ("text".to_owned(), None),
        ]
    );
}

#[tokio::test]
async fn recognized_text_is_searchable_and_keeps_updated_at() {
    let pool = memory_pool().await;
    let image = image_row("shot", 1_700_000_000);
    insert_item(&pool, &image).await.unwrap();

    let text = "Fattura numero 42\nTotale dovuto";
    assert!(claim_ocr(&pool, "shot").await.unwrap());
    store_ocr_text(&pool, "shot", Some(text), Some(text))
        .await
        .unwrap();

    let search = |kw: &str| ClipboardItemQuery {
        keyword: Some(kw.to_owned()),
        ..Default::default()
    };
    // FTS (trigram, 3+ characters) and the LIKE fallback (1-2 characters).
    assert_eq!(
        ids(&query_items(&pool, &search("fattura")).await.unwrap()),
        ["shot"]
    );
    assert_eq!(
        ids(&query_items(&pool, &search("42")).await.unwrap()),
        ["shot"]
    );
    let images = ClipboardItemQuery {
        keyword: Some("dovuto".to_owned()),
        type_filter: Some(ClipboardTypeFilter::Image),
        ..Default::default()
    };
    assert_eq!(ids(&query_items(&pool, &images).await.unwrap()), ["shot"]);

    let stored = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
    assert_eq!(stored.updated_at, image.updated_at);
    assert!(stored.has_ocr_text);
    let listed = find_item_for_list_by_id(&pool, "shot")
        .await
        .unwrap()
        .unwrap();
    assert!(listed.has_ocr_text);
    assert_eq!(listed.search_text, None, "the list never carries the text");
    assert_eq!(
        find_ocr_text(&pool, "shot").await.unwrap().as_deref(),
        Some(text)
    );
}

#[tokio::test]
async fn ocr_result_is_stored_once_and_only_for_a_claimed_row() {
    let pool = memory_pool().await;
    insert_item(&pool, &image_row("shot", 1_700_000_000))
        .await
        .unwrap();
    store_ocr_text(&pool, "shot", Some("unclaimed"), Some("unclaimed"))
        .await
        .unwrap();
    assert!(find_ocr_text(&pool, "shot").await.unwrap().is_none());

    assert!(claim_ocr(&pool, "shot").await.unwrap());
    store_ocr_text(&pool, "shot", Some("first"), Some("first"))
        .await
        .unwrap();
    store_ocr_text(&pool, "shot", Some("second"), Some("second"))
        .await
        .unwrap();
    mark_ocr_skipped(&pool, "shot").await.unwrap();

    assert_eq!(
        find_ocr_text(&pool, "shot").await.unwrap().as_deref(),
        Some("first")
    );
    assert!(find_ocr_text(&pool, "missing").await.unwrap().is_none());
}

#[tokio::test]
async fn a_concealed_copy_of_an_item_makes_it_sensitive_and_drops_its_text() {
    let pool = memory_pool().await;
    let image = image_row("shot", 1_700_000_000);
    insert_item(&pool, &image).await.unwrap();
    assert!(claim_ocr(&pool, "shot").await.unwrap());
    store_ocr_text(&pool, "shot", Some("Password 1234"), Some("Password 1234"))
        .await
        .unwrap();

    let mut concealed = image.clone();
    concealed.id = "again".to_owned();
    concealed.is_sensitive = true;
    let used_at = DateTime::from_timestamp(1_700_000_500, 0).unwrap();
    let result = upsert_item(&pool, &concealed, used_at).await.unwrap();
    assert!(result.deduplicated);

    let stored = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
    assert!(stored.is_sensitive);
    assert_eq!(stored.ocr_text, None);
    assert_eq!(stored.ocr_status.as_deref(), Some("skipped"));
    assert_eq!(stored.search_text, None);
    assert!(!stored.has_ocr_text);
    let search = ClipboardItemQuery {
        keyword: Some("Password".to_owned()),
        ..Default::default()
    };
    assert!(query_items(&pool, &search).await.unwrap().is_empty());
}

#[tokio::test]
async fn insert_keeps_recognized_text_for_an_undone_delete() {
    let pool = memory_pool().await;
    insert_item(&pool, &image_row("shot", 1_700_000_000))
        .await
        .unwrap();
    assert!(claim_ocr(&pool, "shot").await.unwrap());
    store_ocr_text(&pool, "shot", Some("Hello"), Some("Hello"))
        .await
        .unwrap();

    let deleted = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
    delete_item(&pool, "shot").await.unwrap();
    insert_item(&pool, &deleted).await.unwrap();

    let restored = find_item_by_id(&pool, "shot").await.unwrap().unwrap();
    assert_eq!(restored.ocr_text.as_deref(), Some("Hello"));
    assert_eq!(restored.ocr_status.as_deref(), Some("done"));
    assert!(restored.has_ocr_text);
}
