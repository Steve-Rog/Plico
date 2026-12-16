use super::*;
use crate::clipboard::{build_item, ClipboardPayload, ImageStore, TextPayload};
use crate::db::items::{find_item_by_id, insert_item, query_items, upsert_item};
use crate::db::models::{ClipboardItemQuery, ClipboardKind, ClipboardSubKind};
use crate::db::test_support::{file_pool, memory_pool, remove_db_file};
use crate::lan::tls::tests::identity;
use std::sync::Arc;
use tokio::sync::Barrier;

const TEST_WAIT: Duration = Duration::from_secs(30);

fn peer(name: &str) -> PeerRecord {
    PeerRecord::paired(
        *identity().unwrap().spki(),
        name.to_owned().try_into().unwrap(),
    )
}

/// The default choices: recognized secrets are refused.
fn policy(lan_enabled: bool, capture: &Capture) -> ReceivePolicy<'_> {
    ReceivePolicy {
        lan_enabled,
        allow_sensitive: false,
        capture,
    }
}

#[tokio::test]
async fn new_text_creates_a_history_card_with_provenance_and_refresh() {
    let pool = memory_pool().await;
    let db = DatabaseState::new(pool.clone());
    let peer = peer("Paired Mac");
    let mut refresh = None;
    let before = Utc::now();

    let outcome = receive_text_with(
        &db,
        &peer,
        &policy(true, &Capture::default()),
        " \n https://example.test/article \t",
        TEST_WAIT,
        |payload| refresh = Some(payload),
    )
    .await;

    assert_eq!(outcome, ReceiveOutcome::Delivered);
    let items = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_eq!(item.content, "https://example.test/article");
    assert_eq!(item.summary.as_deref(), Some(item.content.as_str()));
    assert_eq!(item.sub_kind, Some(ClipboardSubKind::Url));
    assert_eq!(
        item.source_device_id.as_deref(),
        Some(peer.device_id.as_str())
    );
    assert_eq!(item.source_device_name.as_deref(), Some("Paired Mac"));
    assert!(item.source_app_id.is_none());
    assert_eq!(item.use_count, 0);
    assert!(item.created_at >= before);
    assert_eq!(item.created_at, item.updated_at);
    assert_eq!(
        refresh,
        Some(ClipboardUpdated::received(&item.id, item.kind, false))
    );
    let json = serde_json::to_value(item).unwrap();
    assert_eq!(json["sourceDeviceId"], peer.device_id.as_str());
    assert_eq!(json["sourceDeviceName"], "Paired Mac");
}

#[tokio::test]
async fn matched_text_moves_forward_with_its_original_attribution_and_metadata() {
    let pool = memory_pool().await;
    let db = DatabaseState::new(pool.clone());
    let sender = peer("Another device");
    let original = ClipboardItem {
        source_device_id: Some("ab".repeat(32)),
        source_device_name: Some("Original name".into()),
        note: Some("Keep this note".into()),
        is_pinned: true,
        is_favorite: true,
        use_count: 7,
        ..ClipboardItem::fixture("original")
    };
    insert_item(&pool, &original).await.unwrap();
    let mut newer = ClipboardItem {
        is_pinned: true,
        ..ClipboardItem::fixture("newer")
    };
    newer.updated_at += chrono::TimeDelta::seconds(1);
    insert_item(&pool, &newer).await.unwrap();

    let mut refresh = None;
    let before = Utc::now();
    let outcome = receive_text_with(
        &db,
        &sender,
        &policy(true, &Capture::default()),
        &original.content,
        TEST_WAIT,
        |payload| refresh = Some(payload),
    )
    .await;

    assert_eq!(outcome, ReceiveOutcome::Delivered);
    let items = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, original.id);
    let item = find_item_by_id(&pool, &original.id).await.unwrap().unwrap();
    assert!(item.updated_at >= before);
    assert_eq!(item.created_at, original.created_at);
    assert_eq!(item.use_count, original.use_count);
    assert_eq!(item.source_device_id, original.source_device_id);
    assert_eq!(item.source_device_name, original.source_device_name);
    assert_eq!(item.note, original.note);
    assert_eq!(item.is_pinned, original.is_pinned);
    assert_eq!(item.is_favorite, original.is_favorite);
    assert_eq!(item.is_sensitive, original.is_sensitive);
    assert_eq!(
        refresh,
        Some(ClipboardUpdated::received(&item.id, item.kind, true))
    );
}

#[tokio::test]
async fn sensitive_match_delivers_without_writing_or_refreshing() {
    let pool = memory_pool().await;
    let db = DatabaseState::new(pool.clone());
    let original = ClipboardItem {
        is_sensitive: true,
        ..ClipboardItem::fixture("sensitive")
    };
    insert_item(&pool, &original).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER forbid_sensitive_update BEFORE UPDATE ON clipboard_items \
         WHEN OLD.is_sensitive = 1 BEGIN SELECT RAISE(ABORT, 'sensitive row written'); END",
    )
    .execute(&pool)
    .await
    .unwrap();

    let outcome = receive_text_with(
        &db,
        &peer("Paired PC"),
        &policy(true, &Capture::default()),
        &original.content,
        TEST_WAIT,
        |_| panic!("sensitive match must not emit a refresh"),
    )
    .await;

    assert_eq!(outcome, ReceiveOutcome::Delivered);
    let items = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(items.len(), 1);
    let item = find_item_by_id(&pool, &original.id).await.unwrap().unwrap();
    assert!(item.is_sensitive);
    assert_eq!(item.updated_at, original.updated_at);
    assert_eq!(item.use_count, original.use_count);
    assert_eq!(item.source_device_id, original.source_device_id);
}

#[tokio::test]
async fn allowed_secrets_are_saved_as_sensitive_and_mark_a_match() {
    let pool = memory_pool().await;
    let db = DatabaseState::new(pool.clone());
    let capture = Capture::default();
    let allowed = ReceivePolicy {
        allow_sensitive: true,
        ..policy(true, &capture)
    };
    let receive = async |text: &str| {
        let mut changed = false;
        let sender = peer("Paired PC");
        let outcome = receive_text_with(&db, &sender, &allowed, text, TEST_WAIT, |_| {
            changed = true;
        })
        .await;
        assert_eq!(outcome, ReceiveOutcome::Delivered);
        changed
    };
    let private_key_marker = ["-----BEGIN ", "PRIVATE KEY", "-----"].concat();
    let link = "https://example.test/?token=sample";

    // Capture does not mark links, so the received one finds an unmarked match.
    let known = ClipboardItem {
        content: link.to_owned(),
        content_hash: crate::db::items::content_hash(ClipboardKind::Text, link),
        ..ClipboardItem::fixture("known-link")
    };
    insert_item(&pool, &known).await.unwrap();

    for text in [private_key_marker.as_str(), link, "ordinary text"] {
        assert!(receive(text).await, "{text}");
    }
    // A key both devices have moves to the front again.
    assert!(receive(&private_key_marker).await);

    let items = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(items.len(), 3);
    for item in &items {
        assert_eq!(item.is_sensitive, item.id != items[1].id);
    }
    let first = find_item_by_id(&pool, &items[0].id).await.unwrap().unwrap();
    assert_eq!(first.content, private_key_marker);
    let known = find_item_by_id(&pool, &known.id).await.unwrap().unwrap();
    assert!(known.is_sensitive && known.source_device_id.is_none());
}

#[tokio::test]
async fn receiver_checks_the_byte_limit_secrets_and_receive_permissions() {
    let pool = memory_pool().await;
    let db = DatabaseState::new(pool.clone());
    let mut sender = peer("Paired PC");
    let capture = Capture {
        max_text_mb: 0,
        ..Capture::default()
    };
    let oversized = "à".repeat(MAX_TEXT_BYTES as usize / 2 + 1);
    let private_key_marker = ["-----BEGIN ", "PRIVATE KEY", "-----"].concat();
    for (enabled, text, reason) in [
        (true, oversized.as_str(), RefusalReason::TooLarge),
        (true, private_key_marker.as_str(), RefusalReason::Secret),
        (
            true,
            "https://example.test/?token=sample",
            RefusalReason::Secret,
        ),
        (false, "ordinary text", RefusalReason::ReceiveOff),
    ] {
        let outcome = receive_text_with(
            &db,
            &sender,
            &policy(enabled, &capture),
            text,
            TEST_WAIT,
            |_| {
                panic!("refused text must not emit a refresh");
            },
        )
        .await;
        assert_eq!(outcome, ReceiveOutcome::Refused { reason });
    }

    for (peer_enabled, text_enabled) in [(false, true), (true, false)] {
        sender.receive_enabled = peer_enabled;
        let capture = Capture {
            text: text_enabled,
            ..Capture::default()
        };
        let outcome = receive_text_with(
            &db,
            &sender,
            &policy(true, &capture),
            "ordinary text",
            TEST_WAIT,
            |_| panic!("disabled receive must not emit a refresh"),
        )
        .await;
        assert_eq!(
            outcome,
            ReceiveOutcome::Refused {
                reason: RefusalReason::ReceiveOff
            }
        );
    }
    assert!(query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn concurrent_equal_receives_insert_one_card_on_disk() {
    let (pool, path) = file_pool("lan-receives").await;
    let db = Arc::new(DatabaseState::new(pool.clone()));
    let start = Arc::new(Barrier::new(8));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let (db, start) = (Arc::clone(&db), Arc::clone(&start));
        tasks.spawn(async move {
            let sender = peer("Paired PC");
            start.wait().await;
            receive_text_with(
                &db,
                &sender,
                &policy(true, &Capture::default()),
                "same text",
                TEST_WAIT,
                |_| {},
            )
            .await
        });
    }
    let outcomes = tasks.join_all().await;
    let items = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    remove_db_file(pool, &path).await;

    assert_eq!(outcomes, vec![ReceiveOutcome::Delivered; 8]);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].use_count, 0);
}

#[tokio::test]
async fn local_capture_and_receive_share_the_same_text_row() {
    let (pool, path) = file_pool("lan-local-capture").await;
    let db = DatabaseState::new(pool.clone());
    let dir = tempfile::tempdir().unwrap();
    let store = ImageStore::for_test(dir.path().to_owned());
    let text = ClipboardPayload::Text(TextPayload {
        text: " \n same text ".into(),
        html: None,
        rtf: None,
        editor_mode: None,
    });
    let local = build_item(&store, &text).unwrap().unwrap();
    let sender = peer("Paired PC");
    let capture = Capture::default();
    let policy = policy(true, &capture);

    let (stored, outcome) = tokio::join!(
        upsert_item(&pool, &local, local.updated_at),
        receive_text_with(&db, &sender, &policy, "same text", TEST_WAIT, |_| {}),
    );

    let items = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    remove_db_file(pool, &path).await;
    let stored = stored.unwrap();
    assert_eq!(outcome, ReceiveOutcome::Delivered);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, stored.id);
    assert_eq!(items[0].use_count, 1);
    assert_eq!(items[0].source_device_id.is_some(), stored.deduplicated);
}

#[tokio::test]
async fn write_contention_returns_busy_without_saving_or_refreshing() {
    let (pool, path) = file_pool("lan-busy").await;
    let db = DatabaseState::new(pool.clone());
    let lock = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();

    let outcome = receive_text_with(
        &db,
        &peer("Paired PC"),
        &policy(true, &Capture::default()),
        "blocked text",
        Duration::from_millis(100),
        |_| panic!("busy receive must not emit a refresh"),
    )
    .await;

    lock.rollback().await.unwrap();
    let items = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    remove_db_file(pool, &path).await;
    assert_eq!(outcome, ReceiveOutcome::Busy);
    assert!(items.is_empty());
}

#[tokio::test]
async fn persistence_error_fails_without_saving_or_refreshing() {
    let pool = memory_pool().await;
    let db = DatabaseState::new(pool.clone());
    sqlx::query(
        "CREATE TRIGGER reject_receive BEFORE INSERT ON clipboard_items \
         BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
    )
    .execute(&pool)
    .await
    .unwrap();

    let outcome = receive_text_with(
        &db,
        &peer("Paired PC"),
        &policy(true, &Capture::default()),
        "test text",
        TEST_WAIT,
        |_| panic!("failed receive must not emit a refresh"),
    )
    .await;

    assert_eq!(outcome, ReceiveOutcome::Failed);
    assert!(query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap()
        .is_empty());
}
