use super::*;
use crate::db::models::{ClipboardItem, ClipboardItemQuery, ClipboardKind, ClipboardSubKind};
use crate::db::test_support::memory_pool;
use chrono::{DateTime, Utc};

pub(super) fn ids(items: &[ClipboardItem]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

pub(super) fn image_row(id: &str, created_secs: i64) -> ClipboardItem {
    let ts = DateTime::from_timestamp(created_secs, 0).unwrap();
    let mut item = ClipboardItem::fixture(id);
    item.kind = ClipboardKind::Image;
    item.content = format!("{id}.png");
    item.content_hash = content_hash(ClipboardKind::Image, &item.content);
    item.width = Some(800);
    item.height = Some(600);
    item.created_at = ts;
    item.updated_at = ts;
    item
}

#[tokio::test]
async fn require_item_returns_the_item_or_a_readable_error() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("present"))
        .await
        .unwrap();

    assert_eq!(require_item(&pool, "present").await.unwrap().id, "present");
    let err = require_item(&pool, "gone-123").await.unwrap_err();
    assert_eq!(
        err.to_string(),
        crate::i18n::text(crate::i18n::commands::Key::ItemNotFound)
    );
    assert!(!err.to_string().contains("gone-123"));
}

#[tokio::test]
async fn insert_and_find_by_id_roundtrip() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("a"))
        .await
        .unwrap();

    let found = find_item_by_id(&pool, "a")
        .await
        .unwrap()
        .expect("item should exist");
    assert_eq!(found.id, "a");
    assert_eq!(found.content, "content-a");
    assert_eq!(found.kind, ClipboardKind::Text);
    assert_eq!(found.use_count, 1);

    assert!(find_item_by_id(&pool, "missing").await.unwrap().is_none());
}

#[tokio::test]
async fn list_lookup_by_ids_skips_unknown_ids_and_hides_text_content() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("a"))
        .await
        .unwrap();
    insert_item(&pool, &ClipboardItem::fixture("b"))
        .await
        .unwrap();

    let wanted = ["b".to_owned(), "missing".to_owned(), "a".to_owned()];
    let mut found = find_items_for_list_by_ids(&pool, &wanted).await.unwrap();
    found.sort_by(|x, y| x.id.cmp(&y.id));

    assert_eq!(ids(&found), ["a", "b"]);
    assert!(found.iter().all(|item| item.content.is_empty()));
    assert!(find_items_for_list_by_ids(&pool, &[])
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn upsert_inserts_when_content_is_new() {
    let pool = memory_pool().await;
    let result = upsert_item(&pool, &ClipboardItem::fixture("a"), Utc::now())
        .await
        .unwrap();
    assert_eq!(
        result,
        UpsertResult {
            id: "a".to_owned(),
            deduplicated: false,
            source_device_id: None,
            changed: true,
        }
    );
    assert_eq!(
        find_item_by_id(&pool, "a")
            .await
            .unwrap()
            .unwrap()
            .use_count,
        1
    );
}

#[tokio::test]
async fn upsert_dedup_fills_a_missing_code_language() {
    let pool = memory_pool().await;
    let first = ClipboardItem::fixture("first");
    upsert_item(&pool, &first, Utc::now()).await.unwrap();

    let mut again = ClipboardItem::fixture("second");
    again.content = first.content.clone();
    again.content_hash = first.content_hash.clone();
    again.code_language = Some("rust".to_owned());
    upsert_item(&pool, &again, Utc::now()).await.unwrap();

    let stored = find_item_by_id(&pool, "first").await.unwrap().unwrap();
    assert_eq!(stored.code_language.as_deref(), Some("rust"));
    let listed = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(listed[0].code_language.as_deref(), Some("rust"));
}

#[tokio::test]
async fn upsert_dedups_same_content_bumping_use_count() {
    let pool = memory_pool().await;
    let first = ClipboardItem::fixture("first");
    upsert_item(&pool, &first, Utc::now()).await.unwrap();

    // Different id, same content → same content_hash → dedup hit, no new row.
    let mut dup = ClipboardItem::fixture("second");
    dup.content = first.content.clone();
    dup.content_hash = first.content_hash.clone();
    let result = upsert_item(&pool, &dup, Utc::now()).await.unwrap();

    assert_eq!(
        result,
        UpsertResult {
            id: "first".to_owned(),
            deduplicated: true,
            source_device_id: None,
            changed: true,
        }
    );
    // Still one row, and the hit row's use_count is now 2.
    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(ids(&all), ["first"]);
    assert_eq!(all[0].use_count, 2);
    assert!(find_item_by_id(&pool, "second").await.unwrap().is_none());
}

#[tokio::test]
async fn concurrent_upserts_of_equal_content_leave_one_row() {
    let (pool, path) = crate::db::test_support::file_pool("upsert-race").await;
    let copies: Vec<ClipboardItem> = (0..8)
        .map(|n| {
            let mut item = ClipboardItem::fixture(&format!("copy-{n}"));
            item.content = "same text".to_owned();
            item.content_hash = content_hash(ClipboardKind::Text, &item.content);
            item
        })
        .collect();

    let mut tasks = tokio::task::JoinSet::new();
    for item in copies {
        let pool = pool.clone();
        tasks.spawn(async move { upsert_item(&pool, &item, Utc::now()).await });
    }
    let results = tasks.join_all().await;

    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM clipboard_items")
        .fetch_one(&pool)
        .await
        .unwrap();
    let use_count: i64 = sqlx::query_scalar("SELECT SUM(use_count) FROM clipboard_items")
        .fetch_one(&pool)
        .await
        .unwrap();
    crate::db::test_support::remove_db_file(pool, &path).await;

    let results: Vec<UpsertResult> = results.into_iter().map(Result::unwrap).collect();
    assert_eq!(rows, 1);
    assert_eq!(use_count, 8);
    assert_eq!(results.iter().filter(|r| !r.deduplicated).count(), 1);
    assert!(results.windows(2).all(|pair| pair[0].id == pair[1].id));
}

#[tokio::test]
async fn upsert_dedup_moves_updated_at_to_the_copy_time_never_back() {
    let pool = memory_pool().await;
    let first = ClipboardItem::fixture("first");
    upsert_item(&pool, &first, Utc::now()).await.unwrap();
    let updated_at = |pool: SqlitePool| async move {
        let item = find_item_by_id(&pool, "first").await.unwrap().unwrap();
        item.updated_at.timestamp_millis()
    };

    // An image converted late: its copy time is earlier than now, later than the last use.
    let copied_at = Utc::now() - chrono::Duration::seconds(5);
    upsert_item(&pool, &first, copied_at).await.unwrap();
    assert_eq!(updated_at(pool.clone()).await, copied_at.timestamp_millis());

    // A copy time older than the last use does not move the item back.
    let older = copied_at - chrono::Duration::seconds(60);
    upsert_item(&pool, &first, older).await.unwrap();
    assert_eq!(updated_at(pool.clone()).await, copied_at.timestamp_millis());
}

#[tokio::test]
async fn upsert_keeps_distinct_content_separate() {
    let pool = memory_pool().await;
    upsert_item(&pool, &ClipboardItem::fixture("a"), Utc::now())
        .await
        .unwrap();
    upsert_item(&pool, &ClipboardItem::fixture("b"), Utc::now())
        .await
        .unwrap();

    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(all.len(), 2);
}

#[test]
fn content_hash_is_stable_and_kind_scoped() {
    // Same kind, same content → same hash (stable, dedupable).
    assert_eq!(
        content_hash(ClipboardKind::Text, "hello"),
        content_hash(ClipboardKind::Text, "hello")
    );
    // Different content → different hash.
    assert_ne!(
        content_hash(ClipboardKind::Text, "hello"),
        content_hash(ClipboardKind::Text, "world")
    );
    // Same content, different kind → different hash (the kind prefix keeps them apart).
    assert_ne!(
        content_hash(ClipboardKind::Text, "same"),
        content_hash(ClipboardKind::Files, "same")
    );
}

#[tokio::test]
async fn edited_text_clears_lan_attribution_and_keeps_other_metadata() {
    let pool = memory_pool().await;
    let mut link = ClipboardItem::fixture("link");
    link.content = "https://example.com/old".to_owned();
    link.content_hash = content_hash(ClipboardKind::Text, &link.content);
    link.search_text = Some(link.content.clone());
    link.sub_kind = Some(ClipboardSubKind::Url);
    link.is_favorite = true;
    link.is_pinned = true;
    link.note = Some("titolo".to_owned());
    link.source_device_id = Some("ab".repeat(32));
    link.source_device_name = Some("Paired Mac".to_owned());
    insert_item(&pool, &link).await.unwrap();

    let fields = crate::clipboard::ingest::edited_text_fields("plain words now");
    update_item_text(&pool, "link", &fields).await.unwrap();

    let saved = find_item_by_id(&pool, "link").await.unwrap().unwrap();
    assert_eq!(saved.content, "plain words now");
    assert_eq!(saved.sub_kind, None);
    assert_eq!(
        saved.content_hash,
        content_hash(ClipboardKind::Text, "plain words now")
    );
    assert_eq!(saved.summary.as_deref(), Some("plain words now"));
    assert!(saved.is_favorite && saved.is_pinned);
    assert_eq!(saved.note.as_deref(), Some("titolo"));
    assert!(saved.source_device_id.is_none());
    assert!(saved.source_device_name.is_none());
    assert_eq!(saved.updated_at, link.updated_at);

    let search = |keyword: &str| ClipboardItemQuery {
        keyword: Some(keyword.to_owned()),
        ..Default::default()
    };
    assert_eq!(
        ids(&query_items(&pool, &search("words")).await.unwrap()),
        ["link"]
    );
    assert!(query_items(&pool, &search("example"))
        .await
        .unwrap()
        .is_empty());

    let as_link = crate::clipboard::ingest::edited_text_fields("https://plico.app");
    update_item_text(&pool, "link", &as_link).await.unwrap();
    let saved = find_item_by_id(&pool, "link").await.unwrap().unwrap();
    assert_eq!(saved.sub_kind, Some(ClipboardSubKind::Url));
}

#[tokio::test]
async fn a_secret_typed_in_marks_the_item_sensitive_for_good() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("note"))
        .await
        .unwrap();

    let token = format!("deploy with ghp_{}", "A1b2".repeat(9));
    let fields = crate::clipboard::ingest::edited_text_fields(&token);
    assert!(fields.contains_secret);
    update_item_text(&pool, "note", &fields).await.unwrap();
    assert!(
        find_item_by_id(&pool, "note")
            .await
            .unwrap()
            .unwrap()
            .is_sensitive
    );

    let plain = crate::clipboard::ingest::edited_text_fields("nothing secret here");
    update_item_text(&pool, "note", &plain).await.unwrap();
    assert!(
        find_item_by_id(&pool, "note")
            .await
            .unwrap()
            .unwrap()
            .is_sensitive,
        "a sensitive item is never downgraded by an edit"
    );
}

#[tokio::test]
async fn edited_text_refuses_missing_and_non_text_items() {
    let pool = memory_pool().await;
    let mut image = ClipboardItem::fixture("image");
    image.kind = ClipboardKind::Image;
    insert_item(&pool, &image).await.unwrap();
    let fields = crate::clipboard::ingest::edited_text_fields("text");

    assert!(update_item_text(&pool, "image", &fields).await.is_err());
    assert!(update_item_text(&pool, "missing", &fields).await.is_err());
}

#[tokio::test]
async fn toggle_favorite_and_pinned_flip_flags() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("a"))
        .await
        .unwrap();

    toggle_item_favorite(&pool, "a").await.unwrap();
    assert!(
        find_item_by_id(&pool, "a")
            .await
            .unwrap()
            .unwrap()
            .is_favorite
    );
    toggle_item_favorite(&pool, "a").await.unwrap();
    assert!(
        !find_item_by_id(&pool, "a")
            .await
            .unwrap()
            .unwrap()
            .is_favorite
    );

    toggle_item_pinned(&pool, "a").await.unwrap();
    assert!(
        find_item_by_id(&pool, "a")
            .await
            .unwrap()
            .unwrap()
            .is_pinned
    );
    toggle_item_pinned(&pool, "a").await.unwrap();
    assert!(
        !find_item_by_id(&pool, "a")
            .await
            .unwrap()
            .unwrap()
            .is_pinned
    );
}

#[tokio::test]
async fn update_note_sets_and_clears() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("a"))
        .await
        .unwrap();

    update_item_note(&pool, "a", Some("my note")).await.unwrap();
    assert_eq!(
        find_item_by_id(&pool, "a")
            .await
            .unwrap()
            .unwrap()
            .note
            .as_deref(),
        Some("my note")
    );

    update_item_note(&pool, "a", None).await.unwrap();
    assert_eq!(
        find_item_by_id(&pool, "a").await.unwrap().unwrap().note,
        None
    );
}

#[tokio::test]
async fn increment_use_count_bumps_count_and_updated_at() {
    let pool = memory_pool().await;
    let item = ClipboardItem::fixture("a");
    let original_updated_at = item.updated_at;
    insert_item(&pool, &item).await.unwrap();

    increment_item_use_count(&pool, "a", Utc::now())
        .await
        .unwrap();

    let after = find_item_by_id(&pool, "a").await.unwrap().unwrap();
    assert_eq!(after.use_count, 2);
    assert!(after.updated_at > original_updated_at);
}

#[tokio::test]
async fn delete_item_removes_row() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("a"))
        .await
        .unwrap();

    // Deleting a text row: no image file name returned.
    assert_eq!(delete_item(&pool, "a").await.unwrap(), None);
    assert!(find_item_by_id(&pool, "a").await.unwrap().is_none());

    // A missing record: also None, no error.
    assert_eq!(delete_item(&pool, "missing").await.unwrap(), None);
}

#[tokio::test]
async fn delete_image_item_returns_file_name() {
    let pool = memory_pool().await;
    let mut img = ClipboardItem::fixture("img");
    img.kind = ClipboardKind::Image;
    img.content = "deadbeef.png".to_owned();
    img.content_hash = content_hash(ClipboardKind::Image, "deadbeef.png");
    insert_item(&pool, &img).await.unwrap();

    // Deleting an image row: the stored file name is returned so the caller deletes the image.
    assert_eq!(
        delete_item(&pool, "img").await.unwrap().as_deref(),
        Some("deadbeef.png")
    );
    assert!(find_item_by_id(&pool, "img").await.unwrap().is_none());
}
