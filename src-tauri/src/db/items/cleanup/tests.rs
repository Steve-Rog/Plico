use super::*;
use crate::db::groups::insert_group;
use crate::db::items::tests::ids;
use crate::db::items::*;
use crate::db::models::{ClipboardGroup, ClipboardItem, ClipboardItemQuery, ClipboardKind};
use crate::db::test_support::memory_pool;
use chrono::DateTime;
use sqlx::SqlitePool;

#[tokio::test]
async fn clear_items_optionally_keeps_favorites_and_pinned() {
    let pool = memory_pool().await;
    let mut fav = ClipboardItem::fixture("fav");
    fav.is_favorite = true;
    fav.created_at = DateTime::from_timestamp(1_700_000_001, 0).unwrap();
    insert_item(&pool, &fav).await.unwrap();
    let mut pin = ClipboardItem::fixture("pin");
    pin.is_pinned = true;
    pin.created_at = DateTime::from_timestamp(1_700_000_002, 0).unwrap();
    insert_item(&pool, &pin).await.unwrap();
    let mut both = ClipboardItem::fixture("both");
    both.is_favorite = true;
    both.is_pinned = true;
    both.created_at = DateTime::from_timestamp(1_700_000_003, 0).unwrap();
    insert_item(&pool, &both).await.unwrap();
    let mut plain = ClipboardItem::fixture("plain");
    plain.created_at = DateTime::from_timestamp(1_700_000_004, 0).unwrap();
    insert_item(&pool, &plain).await.unwrap();

    assert_eq!(clear_items(&pool, false, false).await.unwrap().removed, 1);
    assert_eq!(
        ids(&query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()),
        ["both", "pin", "fav"]
    );

    assert_eq!(clear_items(&pool, true, false).await.unwrap().removed, 1);
    assert_eq!(
        ids(&query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()),
        ["both", "pin"]
    );

    assert_eq!(clear_items(&pool, true, true).await.unwrap().removed, 2);
    assert!(query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn cleanup_history_drops_old_items_keeping_pinned_and_favorite() {
    let pool = memory_pool().await;
    let mk = |id: &str, ts: i64, fav: bool, pin: bool| {
        let mut it = ClipboardItem::fixture(id);
        it.created_at = DateTime::from_timestamp(ts, 0).unwrap();
        it.updated_at = it.created_at;
        it.is_favorite = fav;
        it.is_pinned = pin;
        it
    };
    let old_plain = mk("old", 1_000, false, false);
    let old_fav = mk("old-fav", 1_000, true, false);
    let old_pin = mk("old-pin", 1_000, false, true);
    let recent = mk("recent", 9_000, false, false);
    for item in [&old_plain, &old_fav, &old_pin, &recent] {
        insert_item(&pool, item).await.unwrap();
    }

    let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
    let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();
    assert_eq!(outcome.removed, 1);
    assert!(outcome.image_files.is_empty());

    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    // Pinned always first; kept: old-pin, old-fav, recent.
    assert_eq!(ids(&all), ["old-pin", "recent", "old-fav"]);
}

#[tokio::test]
async fn cleanup_history_enforces_max_count_keeping_pinned_and_favorite() {
    let pool = memory_pool().await;
    // Five ordinary items + one favorite + one pinned; with max_count = 2 only the two newest
    // ordinary items stay.
    for n in 0..5i64 {
        let mut it = ClipboardItem::fixture(&format!("p{n}"));
        if n == 0 {
            it.kind = ClipboardKind::Image;
            it.content = "cafe1234.png".to_owned();
            it.content_hash = content_hash(it.kind, &it.content);
        }
        it.created_at = DateTime::from_timestamp(1_000 + n, 0).unwrap();
        it.updated_at = it.created_at;
        insert_item(&pool, &it).await.unwrap();
    }
    let mut fav = ClipboardItem::fixture("fav");
    fav.is_favorite = true;
    fav.created_at = DateTime::from_timestamp(500, 0).unwrap();
    fav.updated_at = fav.created_at;
    insert_item(&pool, &fav).await.unwrap();
    let mut pin = ClipboardItem::fixture("pin");
    pin.is_pinned = true;
    pin.created_at = DateTime::from_timestamp(400, 0).unwrap();
    pin.updated_at = pin.created_at;
    insert_item(&pool, &pin).await.unwrap();

    let outcome = cleanup_history(&pool, None, Some(2)).await.unwrap();
    assert_eq!(outcome.removed, 3); // p0, p1, p2 deleted
    assert_eq!(outcome.image_files, ["cafe1234.png"]);
    assert_eq!(outcome.removed_image_ids, ["p0".to_owned()].into());

    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(ids(&all), ["pin", "p4", "p3", "fav"]);
}

#[tokio::test]
async fn cleanup_history_keeps_an_old_item_copied_again() {
    let pool = memory_pool().await;
    let mut copied_again = ClipboardItem::fixture("copied-again");
    copied_again.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
    copied_again.updated_at = DateTime::from_timestamp(9_000, 0).unwrap();
    let mut old = ClipboardItem::fixture("old");
    old.created_at = DateTime::from_timestamp(2_000, 0).unwrap();
    old.updated_at = old.created_at;
    for item in [&copied_again, &old] {
        insert_item(&pool, item).await.unwrap();
    }

    let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
    assert_eq!(
        cleanup_history(&pool, Some(cutoff), None)
            .await
            .unwrap()
            .removed,
        1
    );
    assert_eq!(
        ids(&query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()),
        ["copied-again"]
    );

    let mut newer = ClipboardItem::fixture("newer");
    newer.created_at = DateTime::from_timestamp(3_000, 0).unwrap();
    newer.updated_at = newer.created_at;
    insert_item(&pool, &newer).await.unwrap();
    assert_eq!(
        cleanup_history(&pool, None, Some(1)).await.unwrap().removed,
        1
    );
    assert_eq!(
        ids(&query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()),
        ["copied-again"]
    );
}

#[tokio::test]
async fn cleanup_history_no_op_when_both_disabled() {
    let pool = memory_pool().await;
    insert_item(&pool, &ClipboardItem::fixture("a"))
        .await
        .unwrap();
    assert_eq!(cleanup_history(&pool, None, None).await.unwrap().removed, 0);
    assert_eq!(
        cleanup_history(&pool, None, Some(0)).await.unwrap().removed,
        0
    );
    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(ids(&all), ["a"]);
}

#[tokio::test]
async fn cleanup_history_collects_deleted_image_file_names() {
    let pool = memory_pool().await;
    // An old image + an old text, both before the cutoff; only the image goes into
    // image_files.
    let mut img = ClipboardItem::fixture("img");
    img.kind = ClipboardKind::Image;
    img.content = "cafe1234.png".to_owned();
    img.content_hash = content_hash(ClipboardKind::Image, "cafe1234.png");
    img.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
    img.updated_at = img.created_at;
    let mut txt = ClipboardItem::fixture("txt");
    txt.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
    txt.updated_at = txt.created_at;
    insert_item(&pool, &img).await.unwrap();
    insert_item(&pool, &txt).await.unwrap();

    let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
    let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();
    assert_eq!(outcome.removed_image_ids, ["img".to_owned()].into());
    assert_eq!(outcome.removed, 2);
    assert_eq!(outcome.image_files, vec!["cafe1234.png".to_owned()]);
}

/// Inserts pinboard `g1` and an ordinary item `id` created at `ts` that belongs to it.
async fn insert_pinboard_item(pool: &SqlitePool, id: &str, ts: i64) {
    let now = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    let group = ClipboardGroup {
        id: "g1".to_owned(),
        name: "G1".to_owned(),
        icon: "i-lets-icons:folder".to_owned(),
        color: None,
        is_hidden: false,
        sort_order: 0,
        created_at: now,
        updated_at: now,
    };
    insert_group(pool, &group).await.unwrap();

    let mut item = ClipboardItem::fixture(id);
    item.created_at = DateTime::from_timestamp(ts, 0).unwrap();
    item.updated_at = item.created_at;
    insert_item(pool, &item).await.unwrap();
    crate::db::groups::add_item_groups(pool, id, &["g1".to_owned()])
        .await
        .unwrap();
}

#[tokio::test]
async fn cleanup_history_by_retention_keeps_pinboard_items() {
    let pool = memory_pool().await;
    insert_pinboard_item(&pool, "old-board", 1_000).await;
    let mut old = ClipboardItem::fixture("old");
    old.created_at = DateTime::from_timestamp(1_000, 0).unwrap();
    old.updated_at = old.created_at;
    insert_item(&pool, &old).await.unwrap();

    let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
    let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();

    assert_eq!(outcome.removed, 1);
    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(ids(&all), ["old-board"]);
    assert_eq!(all[0].group_ids.as_deref(), Some("g1"));
}

#[tokio::test]
async fn cleanup_history_by_max_count_keeps_pinboard_items() {
    let pool = memory_pool().await;
    insert_pinboard_item(&pool, "board", 100).await;
    for n in 0..3i64 {
        let mut it = ClipboardItem::fixture(&format!("p{n}"));
        it.created_at = DateTime::from_timestamp(1_000 + n, 0).unwrap();
        it.updated_at = it.created_at;
        insert_item(&pool, &it).await.unwrap();
    }

    let outcome = cleanup_history(&pool, None, Some(1)).await.unwrap();

    // The pinboard item neither counts toward max nor gets deleted.
    assert_eq!(outcome.removed, 2);
    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(ids(&all), ["p2", "board"]);
}

#[tokio::test]
async fn clear_items_keeps_pinboard_items() {
    let pool = memory_pool().await;
    insert_pinboard_item(&pool, "board", 1_000).await;
    sqlx::query("UPDATE clipboard_items SET is_favorite = 1 WHERE id = 'board'")
        .execute(&pool)
        .await
        .unwrap();
    insert_item(&pool, &ClipboardItem::fixture("plain"))
        .await
        .unwrap();

    // Even with favorites and pinned items asked to go, the pinboard item stays.
    assert_eq!(clear_items(&pool, true, true).await.unwrap().removed, 1);
    let all = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(ids(&all), ["board"]);
}

#[tokio::test]
async fn cleanup_history_drops_items_taken_out_of_a_pinboard() {
    let pool = memory_pool().await;
    insert_pinboard_item(&pool, "was-board", 1_000).await;
    let in_board = crate::db::groups::toggle_item_group(&pool, "was-board", "g1")
        .await
        .unwrap();
    assert!(!in_board);

    let cutoff = DateTime::from_timestamp(5_000, 0).unwrap();
    let outcome = cleanup_history(&pool, Some(cutoff), None).await.unwrap();

    assert_eq!(outcome.removed, 1);
    assert!(query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap()
        .is_empty());
}
