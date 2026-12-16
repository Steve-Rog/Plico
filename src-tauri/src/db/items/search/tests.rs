use super::*;
use crate::db::groups::insert_group;
use crate::db::items::tests::ids;
use crate::db::items::*;
use crate::db::models::{
    ClipboardDateFilter, ClipboardGroup, ClipboardGroupFilter, ClipboardItem, ClipboardItemQuery,
    ClipboardItemSort, ClipboardKind, ClipboardSubKind, ClipboardTypeFilter, Platform,
};
use crate::db::test_support::memory_pool;
use chrono::{
    DateTime, FixedOffset, MappedLocalTime, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta,
    TimeZone, Utc,
};

#[tokio::test]
async fn locate_history_item_uses_copy_order_beyond_select_all_limit() {
    let pool = memory_pool().await;
    // All cards share a timestamp. An old pinned and reused card keeps its ID position.
    for number in 0..540 {
        let mut item = ClipboardItem::fixture(&format!("item-{number:03}"));
        if number == 1 {
            item.is_pinned = true;
            item.updated_at += TimeDelta::days(1);
            item.use_count = 5;
        }
        insert_item(&pool, &item).await.unwrap();
    }

    assert!(locate_history_item(&pool, "missing")
        .await
        .unwrap()
        .is_none());
    for (id, index) in [("item-539", 0), ("item-001", 538), ("item-000", 539)] {
        let location = locate_history_item(&pool, id).await.unwrap().unwrap();
        assert_eq!(location.index, index);
        assert_eq!(location.total, 540);
        assert!(location.items.len() <= 60);
        let target = &location.items[(index - location.offset) as usize];
        assert_eq!(target.id, id);
        assert!(target.content.is_empty());

        let query = ClipboardItemQuery {
            copy_order: true,
            offset: location.offset,
            limit: 60,
            ..Default::default()
        };
        assert_eq!(
            query_item_ids(&pool, &query).await.unwrap(),
            ids(&location.items)
        );
    }

    let ordinary = query_items(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap();
    assert_eq!(ordinary[0].id, "item-001");
    assert!(ordinary[0].is_pinned);
    assert_eq!(ordinary[0].use_count, 5);
}

#[tokio::test]
async fn item_ids_follow_the_list_filter_order_and_limit() {
    let pool = memory_pool().await;
    for (id, minute, pinned) in [("old", 1, false), ("new", 3, false), ("pin", 0, true)] {
        let mut item = ClipboardItem::fixture(id);
        item.created_at = DateTime::from_timestamp(1_700_000_000 + minute * 60, 0).unwrap();
        item.updated_at = item.created_at;
        item.is_pinned = pinned;
        item.is_favorite = id == "old";
        insert_item(&pool, &item).await.unwrap();
    }
    let query = |limit, favorite| ClipboardItemQuery {
        favorite,
        limit,
        ..ClipboardItemQuery::default()
    };

    let page = query_items_page(&pool, &query(10, None)).await.unwrap().0;
    let all = query_item_ids(&pool, &query(10, None)).await.unwrap();
    assert_eq!(all, ids(&page));
    assert_eq!(all, ["pin", "new", "old"]);
    assert_eq!(
        query_item_ids(&pool, &query(2, None)).await.unwrap(),
        ["pin", "new"]
    );
    assert_eq!(
        query_item_ids(&pool, &query(10, Some(true))).await.unwrap(),
        ["old"]
    );
}

#[test]
fn query_default_sorts_by_updated_at() {
    assert_eq!(
        ClipboardItemQuery::default().sort,
        ClipboardItemSort::UpdatedAt
    );
}

#[tokio::test]
async fn query_filters_by_kind() {
    let pool = memory_pool().await;
    let mut text = ClipboardItem::fixture("text");
    text.kind = ClipboardKind::Text;
    let mut image = ClipboardItem::fixture("image");
    image.kind = ClipboardKind::Image;
    insert_item(&pool, &text).await.unwrap();
    insert_item(&pool, &image).await.unwrap();

    let q = ClipboardItemQuery {
        kind: Some(ClipboardKind::Image),
        ..Default::default()
    };
    assert_eq!(ids(&query_items(&pool, &q).await.unwrap()), ["image"]);
}

#[tokio::test]
async fn type_filter_puts_each_item_in_exactly_one_type() {
    let pool = memory_pool().await;
    let plain = ClipboardItem::fixture("plain");
    let mut html = ClipboardItem::fixture("html");
    html.sub_kind = Some(ClipboardSubKind::Html);
    let mut email = ClipboardItem::fixture("email");
    email.sub_kind = Some(ClipboardSubKind::Email);
    let mut link = ClipboardItem::fixture("link");
    link.sub_kind = Some(ClipboardSubKind::Url);
    let mut color = ClipboardItem::fixture("color");
    color.sub_kind = Some(ClipboardSubKind::Color);
    let mut image = ClipboardItem::fixture("image");
    image.kind = ClipboardKind::Image;
    let mut files = ClipboardItem::fixture("files");
    files.kind = ClipboardKind::Files;
    for item in [&plain, &html, &email, &link, &color, &image, &files] {
        insert_item(&pool, item).await.unwrap();
    }

    let by_type = |type_filter| ClipboardItemQuery {
        type_filter: Some(type_filter),
        // The type chip wins over the group tab's kind.
        group: Some(ClipboardGroupFilter::Image),
        ..Default::default()
    };
    let sorted = |mut found: Vec<&str>| {
        found.sort_unstable();
        found.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };

    let text = query_items(&pool, &by_type(ClipboardTypeFilter::Text))
        .await
        .unwrap();
    assert_eq!(sorted(ids(&text)), ["email", "html", "plain"]);
    let links = query_items(&pool, &by_type(ClipboardTypeFilter::Link))
        .await
        .unwrap();
    assert_eq!(ids(&links), ["link"]);
    let colors = query_items(&pool, &by_type(ClipboardTypeFilter::Color))
        .await
        .unwrap();
    assert_eq!(ids(&colors), ["color"]);
    let images = query_items(&pool, &by_type(ClipboardTypeFilter::Image))
        .await
        .unwrap();
    assert_eq!(ids(&images), ["image"]);
    let file_items = query_items(&pool, &by_type(ClipboardTypeFilter::Files))
        .await
        .unwrap();
    assert_eq!(ids(&file_items), ["files"]);
}

#[test]
fn type_filter_deserializes_from_the_frontend_names() {
    let q: ClipboardItemQuery =
        serde_json::from_str(r#"{"typeFilter":"link","limit":20,"offset":0}"#).unwrap();
    assert_eq!(q.type_filter, Some(ClipboardTypeFilter::Link));
}

/// The list trims text content to keep pages light, but a link card needs its URL (link previews
/// are looked up by it).
#[tokio::test]
async fn list_query_keeps_the_url_of_link_items_only() {
    let pool = memory_pool().await;
    let mut link = ClipboardItem::fixture("link");
    link.content = "https://example.com/page".to_owned();
    link.sub_kind = Some(ClipboardSubKind::Url);
    let plain = ClipboardItem::fixture("plain");
    let mut secret_link = ClipboardItem::fixture("secret");
    secret_link.content = "https://example.com/?token=abc".to_owned();
    secret_link.sub_kind = Some(ClipboardSubKind::Url);
    secret_link.is_sensitive = true;
    for item in [&link, &plain, &secret_link] {
        insert_item(&pool, item).await.unwrap();
    }

    let page = query_items_page(&pool, &ClipboardItemQuery::default())
        .await
        .unwrap()
        .0;
    let content = |id: &str| {
        page.iter()
            .find(|item| item.id == id)
            .map(|item| item.content.clone())
            .unwrap()
    };

    assert_eq!(content("link"), "https://example.com/page");
    assert_eq!(content("plain"), "");
    assert_eq!(content("secret"), "");
}

#[tokio::test]
async fn query_filters_by_favorite_and_pinned() {
    let pool = memory_pool().await;
    let plain = ClipboardItem::fixture("plain");
    let mut fav = ClipboardItem::fixture("fav");
    fav.is_favorite = true;
    let mut pin = ClipboardItem::fixture("pin");
    pin.is_pinned = true;
    for item in [&plain, &fav, &pin] {
        insert_item(&pool, item).await.unwrap();
    }

    let favs = query_items(
        &pool,
        &ClipboardItemQuery {
            favorite: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(ids(&favs), ["fav"]);

    let pins = query_items(
        &pool,
        &ClipboardItemQuery {
            pinned: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(ids(&pins), ["pin"]);
}

#[test]
fn split_app_filters_extracts_app_tokens() {
    assert_eq!(
        split_app_filters("hello app:chrome world"),
        ("hello world".to_owned(), vec!["chrome".to_owned()])
    );
    assert_eq!(
        split_app_filters("app:\"Visual Studio Code\" fn"),
        ("fn".to_owned(), vec!["Visual Studio Code".to_owned()])
    );
    assert_eq!(
        split_app_filters("app: app:edge"),
        (String::new(), vec!["edge".to_owned()])
    );
    assert_eq!(
        split_app_filters("  plain  text "),
        ("  plain  text ".to_owned(), vec![])
    );
    assert_eq!(
        split_app_filters("App:Chrome x"),
        ("x".to_owned(), vec!["Chrome".to_owned()])
    );
}

#[tokio::test]
async fn query_filters_by_app() {
    let pool = memory_pool().await;
    let ts = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    for (id, name) in [
        ("chrome.exe", "Google Chrome"),
        ("code.exe", "Visual Studio Code"),
    ] {
        crate::db::apps::upsert_app(
            &pool,
            &crate::db::models::ClipboardApp {
                id: id.to_owned(),
                name: name.to_owned(),
                icon_file: None,
                platform: Platform::Windows,
                created_at: ts,
                updated_at: ts,
            },
        )
        .await
        .unwrap();
    }
    let mut from_chrome = ClipboardItem::fixture("from-chrome");
    from_chrome.source_app_id = Some("chrome.exe".to_owned());
    insert_item(&pool, &from_chrome).await.unwrap();
    let mut from_code = ClipboardItem::fixture("from-code");
    from_code.source_app_id = Some("code.exe".to_owned());
    insert_item(&pool, &from_code).await.unwrap();
    // A received card has no source app, even when its device is named like one.
    let mut received = ClipboardItem::fixture("received");
    received.source_device_name = Some("Chrome PC".to_owned());
    insert_item(&pool, &received).await.unwrap();

    let query = |keyword: &str| ClipboardItemQuery {
        keyword: Some(keyword.to_owned()),
        ..Default::default()
    };
    assert_eq!(
        ids(&query_items(&pool, &query("app:chrome")).await.unwrap()),
        ["from-chrome"]
    );
    assert_eq!(
        ids(&query_items(&pool, &query("app:\"studio code\""))
            .await
            .unwrap()),
        ["from-code"]
    );
    let both_items = query_items(&pool, &query("app:CHROME app:code"))
        .await
        .unwrap();
    let mut both = ids(&both_items);
    both.sort_unstable();
    assert_eq!(both, ["from-chrome", "from-code"]);
    assert!(query_items(&pool, &query("app:slack"))
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn query_filters_by_group() {
    let pool = memory_pool().await;
    let group = ClipboardGroup {
        id: "g1".to_owned(),
        name: "G1".to_owned(),
        icon: "i-lets-icons:folder".to_owned(),
        color: None,
        is_hidden: false,
        sort_order: 0,
        created_at: DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
        updated_at: DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
    };
    insert_group(&pool, &group).await.unwrap();

    let mut grouped = ClipboardItem::fixture("grouped");
    grouped.group_id = Some("g1".to_owned());
    insert_item(&pool, &grouped).await.unwrap();
    crate::db::groups::add_item_groups(&pool, "grouped", &["g1".to_owned()])
        .await
        .unwrap();
    insert_item(&pool, &ClipboardItem::fixture("ungrouped"))
        .await
        .unwrap();

    let q = ClipboardItemQuery {
        group_id: Some("g1".to_owned()),
        ..Default::default()
    };
    assert_eq!(ids(&query_items(&pool, &q).await.unwrap()), ["grouped"]);
}

#[tokio::test]
async fn query_orders_pinned_first_then_by_sort() {
    let pool = memory_pool().await;
    let mut a = ClipboardItem::fixture("a");
    a.created_at = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    a.updated_at = DateTime::from_timestamp(1_700_000_010, 0).unwrap();
    a.use_count = 9;
    let mut b = ClipboardItem::fixture("b");
    b.created_at = DateTime::from_timestamp(1_700_000_010, 0).unwrap();
    b.updated_at = DateTime::from_timestamp(1_700_000_020, 0).unwrap();
    b.is_pinned = true;
    b.use_count = 1;
    let mut c = ClipboardItem::fixture("c");
    c.created_at = DateTime::from_timestamp(1_700_000_020, 0).unwrap();
    c.updated_at = DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    c.use_count = 5;
    for item in [&a, &b, &c] {
        insert_item(&pool, item).await.unwrap();
    }

    // Pinned b always first; the rest newest first, c(20) > a(0).
    let by_time = query_items(
        &pool,
        &ClipboardItemQuery {
            sort: ClipboardItemSort::CreatedAt,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(ids(&by_time), ["b", "c", "a"]);

    // Pinned b always first; the rest by update time, a(10) > c(0).
    let by_updated = query_items(
        &pool,
        &ClipboardItemQuery {
            sort: ClipboardItemSort::UpdatedAt,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(ids(&by_updated), ["b", "a", "c"]);

    // Pinned b always first; the rest by use count, a(9) > c(5).
    let by_use = query_items(
        &pool,
        &ClipboardItemQuery {
            sort: ClipboardItemSort::UseCount,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(ids(&by_use), ["b", "a", "c"]);
}

#[tokio::test]
async fn query_paginates_with_limit_and_offset() {
    let pool = memory_pool().await;
    for n in 0..5i64 {
        let mut item = ClipboardItem::fixture(&format!("id{n}"));
        item.created_at = DateTime::from_timestamp(1_700_000_000 + n, 0).unwrap();
        insert_item(&pool, &item).await.unwrap();
    }

    let page = |limit, offset| ClipboardItemQuery {
        limit,
        offset,
        ..Default::default()
    };
    // created_at descending: id4, id3, id2, id1, id0
    assert_eq!(
        ids(&query_items(&pool, &page(2, 0)).await.unwrap()),
        ["id4", "id3"]
    );
    assert_eq!(
        ids(&query_items(&pool, &page(2, 2)).await.unwrap()),
        ["id2", "id1"]
    );
    assert_eq!(
        ids(&query_items(&pool, &page(2, 4)).await.unwrap()),
        ["id0"]
    );
}

#[tokio::test]
async fn search_fts_matches_prefix_across_columns() {
    let pool = memory_pool().await;
    let mut a = ClipboardItem::fixture("a");
    a.content = "hello rustacean".to_owned();
    a.search_text = Some("hello rustacean".to_owned());
    let mut b = ClipboardItem::fixture("b");
    b.content = "goodbye world".to_owned();
    b.search_text = Some("searchable token".to_owned());
    let mut c = ClipboardItem::fixture("c");
    c.content = "plain".to_owned();
    c.note = Some("annotated".to_owned());
    for item in [&a, &b, &c] {
        insert_item(&pool, item).await.unwrap();
    }

    let search = |kw: &str| ClipboardItemQuery {
        keyword: Some(kw.to_owned()),
        ..Default::default()
    };
    assert_eq!(
        ids(&query_items(&pool, &search("rust")).await.unwrap()),
        ["a"]
    );
    assert_eq!(
        ids(&query_items(&pool, &search("token")).await.unwrap()),
        ["b"]
    );
    assert_eq!(
        ids(&query_items(&pool, &search("annot")).await.unwrap()),
        ["c"]
    );
    assert!(query_items(&pool, &search("zzz")).await.unwrap().is_empty());
}

#[tokio::test]
async fn search_fts_still_applies_filters() {
    let pool = memory_pool().await;
    let mut x = ClipboardItem::fixture("x");
    x.content = "shared text".to_owned();
    x.search_text = Some("shared text".to_owned());
    x.is_favorite = true;
    let mut y = ClipboardItem::fixture("y");
    y.content = "shared note".to_owned();
    y.search_text = Some("shared note".to_owned());
    insert_item(&pool, &x).await.unwrap();
    insert_item(&pool, &y).await.unwrap();

    let q = ClipboardItemQuery {
        keyword: Some("shared".to_owned()),
        favorite: Some(true),
        ..Default::default()
    };
    assert_eq!(ids(&query_items(&pool, &q).await.unwrap()), ["x"]);
}

#[tokio::test]
async fn fts_follows_note_edits_and_survives_metadata_updates() {
    let pool = memory_pool().await;
    let mut item = ClipboardItem::fixture("a");
    item.search_text = Some("quarterly invoice".to_owned());
    insert_item(&pool, &item).await.unwrap();
    let search = |kw: &str| ClipboardItemQuery {
        keyword: Some(kw.to_owned()),
        ..Default::default()
    };

    update_item_note(&pool, "a", Some("supplier"))
        .await
        .unwrap();
    toggle_item_pinned(&pool, "a").await.unwrap();
    toggle_item_favorite(&pool, "a").await.unwrap();
    increment_item_use_count(&pool, "a", Utc::now())
        .await
        .unwrap();

    assert_eq!(
        ids(&query_items(&pool, &search("supplier")).await.unwrap()),
        ["a"]
    );
    assert_eq!(
        ids(&query_items(&pool, &search("invoice")).await.unwrap()),
        ["a"]
    );

    update_item_note(&pool, "a", None).await.unwrap();
    assert!(query_items(&pool, &search("supplier"))
        .await
        .unwrap()
        .is_empty());
}

#[test]
fn keyword_filter_classifies_by_char_length() {
    assert_eq!(KeywordFilter::from_keyword(None), KeywordFilter::None);
    assert_eq!(
        KeywordFilter::from_keyword(Some("   ")),
        KeywordFilter::None
    );

    // 1–2 characters use LIKE (CJK too).
    assert_eq!(
        KeywordFilter::from_keyword(Some("a")),
        KeywordFilter::Like("a".to_owned())
    );
    assert_eq!(
        KeywordFilter::from_keyword(Some("中文")),
        KeywordFilter::Like("中文".to_owned())
    );

    // ≥3 characters use FTS.
    assert_eq!(
        KeywordFilter::from_keyword(Some("foo")),
        KeywordFilter::Fts("\"foo\"*".to_owned())
    );
    assert_eq!(
        KeywordFilter::from_keyword(Some("foo bar")),
        KeywordFilter::Fts("\"foo\"* \"bar\"*".to_owned())
    );
    assert_eq!(
        KeywordFilter::from_keyword(Some("a\"b")),
        KeywordFilter::Fts("\"a\"\"b\"*".to_owned())
    );
}

#[test]
fn keyword_filter_drops_multi_token_short_words_to_like() {
    // The whole string has ≥3 characters but each word < 3: trigram never matches < 3
    // character tokens,
    // and FTS5 ANDs several tokens, so any short word makes the result empty → must use LIKE.
    assert_eq!(
        KeywordFilter::from_keyword(Some("a b")),
        KeywordFilter::Like("a b".to_owned())
    );
    assert_eq!(
        KeywordFilter::from_keyword(Some("ab cd")),
        KeywordFilter::Like("ab cd".to_owned())
    );
    // Mixed lengths: one word under 3 characters empties the whole FTS expression → LIKE.
    assert_eq!(
        KeywordFilter::from_keyword(Some("foo b")),
        KeywordFilter::Like("foo b".to_owned())
    );
    // Every word ≥3 characters still uses FTS (regression check, same meaning).
    assert_eq!(
        KeywordFilter::from_keyword(Some("foo bar baz")),
        KeywordFilter::Fts("\"foo\"* \"bar\"* \"baz\"*".to_owned())
    );
}

#[tokio::test]
async fn multi_token_short_keyword_falls_back_to_like() {
    let pool = memory_pool().await;
    let mut item = ClipboardItem::fixture("short");
    item.content = "ab cd ef".to_owned();
    item.content_hash = content_hash(ClipboardKind::Text, &item.content);
    item.search_text = Some("ab cd ef".to_owned());
    insert_item(&pool, &item).await.unwrap();

    let q = ClipboardItemQuery {
        keyword: Some("ab cd".to_owned()),
        ..Default::default()
    };

    // The old logic used the whole length (5 ≥ 3) and chose FTS: `"ab"* "cd"*`, both tokens
    // under 3,
    // trigram returned 0 rows → the item just inserted was not found. Now it falls back to
    // LIKE `%ab cd%` by word length, and matches.
    let found = query_items(&pool, &q).await.unwrap();
    assert_eq!(ids(&found), ["short"]);
}

/// Test time zone with one daylight-saving switch at `SWITCH` (Unix seconds): `BEFORE` seconds
/// east of UTC until then, `AFTER` from then on (chrono-tz is not a dependency).
#[derive(Debug, Clone, Copy)]
struct OneSwitchZone<const SWITCH: i64, const BEFORE: i32, const AFTER: i32>;

impl<const SWITCH: i64, const BEFORE: i32, const AFTER: i32> OneSwitchZone<SWITCH, BEFORE, AFTER> {
    fn switch() -> NaiveDateTime {
        DateTime::from_timestamp(SWITCH, 0).unwrap().naive_utc()
    }
}

impl<const SWITCH: i64, const BEFORE: i32, const AFTER: i32> TimeZone
    for OneSwitchZone<SWITCH, BEFORE, AFTER>
{
    type Offset = FixedOffset;

    fn from_offset(_: &FixedOffset) -> Self {
        Self
    }

    fn offset_from_local_date(&self, local: &NaiveDate) -> MappedLocalTime<FixedOffset> {
        self.offset_from_local_datetime(&local.and_time(NaiveTime::MIN))
    }

    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> MappedLocalTime<FixedOffset> {
        let before = FixedOffset::east_opt(BEFORE).unwrap();
        let after = FixedOffset::east_opt(AFTER).unwrap();
        let fits_before = *local - TimeDelta::seconds(BEFORE.into()) < Self::switch();
        let fits_after = *local - TimeDelta::seconds(AFTER.into()) >= Self::switch();

        match (fits_before, fits_after) {
            (true, true) => MappedLocalTime::Ambiguous(before, after),
            (true, false) => MappedLocalTime::Single(before),
            (false, true) => MappedLocalTime::Single(after),
            (false, false) => MappedLocalTime::None,
        }
    }

    fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
        self.offset_from_utc_datetime(&utc.and_time(NaiveTime::MIN))
    }

    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
        let seconds = if *utc < Self::switch() { BEFORE } else { AFTER };
        FixedOffset::east_opt(seconds).unwrap()
    }
}

/// Rome, spring forward: 2026-03-29 02:00 +01:00 becomes 03:00 +02:00.
const ROME_SPRING: OneSwitchZone<1_774_746_000, 3600, 7200> = OneSwitchZone;
/// Rome, fall back: 2026-10-25 03:00 +02:00 becomes 02:00 +01:00.
const ROME_FALL: OneSwitchZone<1_792_890_000, 7200, 3600> = OneSwitchZone;
/// A zone that skips midnight: 2026-09-06 00:00 -04:00 becomes 01:00 -03:00.
const MIDNIGHT_GAP: OneSwitchZone<1_788_667_200, -14_400, -10_800> = OneSwitchZone;
/// A zone that lives midnight twice: 2026-04-05 01:00 -02:00 becomes 00:00 -03:00.
const MIDNIGHT_TWICE: OneSwitchZone<1_775_358_000, -7200, -10_800> = OneSwitchZone;

fn utc(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn local<Tz: TimeZone>(zone: &Tz, text: &str) -> DateTime<Tz> {
    zone.from_local_datetime(&text.parse::<NaiveDateTime>().unwrap())
        .single()
        .unwrap()
}

fn range(start: &str, end: Option<&str>) -> CreatedRange {
    CreatedRange {
        start: utc(start),
        end: end.map(utc),
    }
}

#[test]
fn date_filter_deserializes_from_the_frontend_names() {
    for (name, filter) in [
        ("today", ClipboardDateFilter::Today),
        ("yesterday", ClipboardDateFilter::Yesterday),
        ("last7Days", ClipboardDateFilter::Last7Days),
        ("last30Days", ClipboardDateFilter::Last30Days),
    ] {
        let json = format!(r#"{{"dateFilter":"{name}","limit":20,"offset":0}}"#);
        let q: ClipboardItemQuery = serde_json::from_str(&json).unwrap();
        assert_eq!(q.date_filter, Some(filter));
        assert_eq!(
            serde_json::to_string(&filter).unwrap(),
            format!("\"{name}\"")
        );
    }
}

#[test]
fn date_bounds_count_local_calendar_days() {
    let zone = FixedOffset::east_opt(3600).unwrap();
    let now = local(&zone, "2026-11-17T10:30:00");

    assert_eq!(
        date_bounds(ClipboardDateFilter::Today, &now),
        range("2026-11-16T23:00:00Z", None)
    );
    assert_eq!(
        date_bounds(ClipboardDateFilter::Yesterday, &now),
        range("2026-11-15T23:00:00Z", Some("2026-11-16T23:00:00Z"))
    );
    assert_eq!(
        date_bounds(ClipboardDateFilter::Last7Days, &now),
        range("2026-11-10T23:00:00Z", None)
    );
    assert_eq!(
        date_bounds(ClipboardDateFilter::Last30Days, &now),
        range("2026-10-18T23:00:00Z", None)
    );

    // Just after local midnight the UTC date is still the day before.
    let after_midnight = local(&zone, "2026-11-17T00:10:00");
    assert_eq!(
        date_bounds(ClipboardDateFilter::Today, &after_midnight),
        range("2026-11-16T23:00:00Z", None)
    );
}

#[test]
fn date_bounds_stay_at_local_midnight_across_daylight_saving() {
    let spring = local(&ROME_SPRING, "2026-03-30T12:00:00");
    // The 23-hour day of the switch is a whole "yesterday".
    assert_eq!(
        date_bounds(ClipboardDateFilter::Yesterday, &spring),
        range("2026-03-28T23:00:00Z", Some("2026-03-29T22:00:00Z"))
    );
    assert_eq!(
        date_bounds(ClipboardDateFilter::Last7Days, &spring),
        range("2026-03-23T23:00:00Z", None)
    );

    let fall = local(&ROME_FALL, "2026-10-26T12:00:00");
    // The 25-hour day of the switch is a whole "yesterday".
    assert_eq!(
        date_bounds(ClipboardDateFilter::Yesterday, &fall),
        range("2026-10-24T22:00:00Z", Some("2026-10-25T23:00:00Z"))
    );
    assert_eq!(
        date_bounds(ClipboardDateFilter::Today, &fall),
        range("2026-10-25T23:00:00Z", None)
    );

    // Midnight does not exist on the switch day: the day starts at 01:00 -03:00.
    let gap = local(&MIDNIGHT_GAP, "2026-09-06T12:00:00");
    assert_eq!(
        date_bounds(ClipboardDateFilter::Today, &gap),
        range("2026-09-06T04:00:00Z", None)
    );
    assert_eq!(
        date_bounds(ClipboardDateFilter::Yesterday, &gap),
        range("2026-09-05T04:00:00Z", Some("2026-09-06T04:00:00Z"))
    );

    // Midnight happens twice on the switch day: the day starts at the first one.
    let twice = local(&MIDNIGHT_TWICE, "2026-04-05T12:00:00");
    assert_eq!(
        date_bounds(ClipboardDateFilter::Today, &twice),
        range("2026-04-05T02:00:00Z", None)
    );
}

#[tokio::test]
async fn date_filter_keeps_items_copied_in_the_period() {
    let pool = memory_pool().await;
    let app_ts = utc("2026-01-01T00:00:00Z");
    insert_group(
        &pool,
        &ClipboardGroup {
            id: "g1".to_owned(),
            name: "G1".to_owned(),
            icon: "i-lets-icons:folder".to_owned(),
            color: None,
            is_hidden: false,
            sort_order: 0,
            created_at: app_ts,
            updated_at: app_ts,
        },
    )
    .await
    .unwrap();
    for (id, name) in [("chrome.exe", "Google Chrome"), ("code.exe", "Code")] {
        crate::db::apps::upsert_app(
            &pool,
            &crate::db::models::ClipboardApp {
                id: id.to_owned(),
                name: name.to_owned(),
                icon_file: None,
                platform: Platform::Windows,
                created_at: app_ts,
                updated_at: app_ts,
            },
        )
        .await
        .unwrap();
    }
    let item = |id: &str, created: &str, kind: ClipboardKind, app: Option<&str>| {
        let mut item = ClipboardItem::fixture(id);
        item.kind = kind;
        item.source_app_id = app.map(str::to_owned);
        item.created_at = utc(created);
        item.updated_at = item.created_at;
        item
    };
    let mut reused = item(
        "days20",
        "2026-10-28T12:00:00Z",
        ClipboardKind::Text,
        Some("chrome.exe"),
    );
    // Pasted again today and pinned: the copy time still decides.
    reused.updated_at = utc("2026-11-17T09:30:00Z");
    reused.is_pinned = true;
    let mut today = item(
        "today",
        "2026-11-17T09:00:00.123456Z",
        ClipboardKind::Text,
        Some("chrome.exe"),
    );
    today.search_text = Some("invoice today".to_owned());
    let mut yesterday = item(
        "yesterday",
        "2026-11-16T12:00:00Z",
        ClipboardKind::Image,
        Some("chrome.exe"),
    );
    yesterday.search_text = Some("invoice yesterday".to_owned());
    yesterday.is_favorite = true;
    for row in [
        today,
        item(
            "midnight",
            "2026-11-16T23:00:00Z",
            ClipboardKind::Text,
            None,
        ),
        // Within the boundary second: `.` sorts after the `+` of a whole-second bound.
        item(
            "midnight-fraction",
            "2026-11-16T23:00:00.000001Z",
            ClipboardKind::Text,
            None,
        ),
        item(
            "before-midnight",
            "2026-11-16T22:59:59.999999Z",
            ClipboardKind::Text,
            None,
        ),
        yesterday,
        item(
            "days5",
            "2026-11-12T12:00:00Z",
            ClipboardKind::Text,
            Some("code.exe"),
        ),
        reused,
    ] {
        insert_item(&pool, &row).await.unwrap();
    }
    for id in ["today", "yesterday"] {
        crate::db::groups::add_item_groups(&pool, id, &["g1".to_owned()])
            .await
            .unwrap();
    }

    // Every writer stores the RFC 3339 `+00:00` shape the bounds are compared with.
    let (stored,): (String,) =
        sqlx::query_as("SELECT created_at FROM clipboard_items WHERE id = 'today'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, "2026-11-17T09:00:00.123456+00:00");

    let now = local(&FixedOffset::east_opt(3600).unwrap(), "2026-11-17T10:30:00");
    let found = |q: ClipboardItemQuery| {
        let pool = pool.clone();
        async move {
            let q = ClipboardItemQuery { limit: 100, ..q };
            let (items, total) = query_items_page_at(&pool, &q, &now).await.unwrap();
            assert_eq!(total, i64::try_from(items.len()).unwrap());
            let mut found: Vec<String> = items.into_iter().map(|item| item.id).collect();
            found.sort_unstable();
            found
        }
    };
    let by_date = |date_filter| ClipboardItemQuery {
        date_filter,
        ..Default::default()
    };

    assert_eq!(
        found(by_date(Some(ClipboardDateFilter::Today))).await,
        ["midnight", "midnight-fraction", "today"]
    );
    assert_eq!(
        found(by_date(Some(ClipboardDateFilter::Yesterday))).await,
        ["before-midnight", "yesterday"]
    );
    assert_eq!(
        found(by_date(Some(ClipboardDateFilter::Last7Days))).await,
        [
            "before-midnight",
            "days5",
            "midnight",
            "midnight-fraction",
            "today",
            "yesterday"
        ]
    );
    assert_eq!(
        found(by_date(Some(ClipboardDateFilter::Last30Days)))
            .await
            .len(),
        7
    );
    assert_eq!(found(by_date(None)).await.len(), 7);

    // Combined with the type and app chips, the text search, a pinboard and the favorites.
    let combined = [
        (
            ClipboardDateFilter::Last7Days,
            ClipboardItemQuery {
                type_filter: Some(ClipboardTypeFilter::Text),
                keyword: Some("app:chrome".to_owned()),
                ..Default::default()
            },
            vec!["today"],
        ),
        (
            ClipboardDateFilter::Yesterday,
            ClipboardItemQuery {
                type_filter: Some(ClipboardTypeFilter::Image),
                ..Default::default()
            },
            vec!["yesterday"],
        ),
        (
            ClipboardDateFilter::Last30Days,
            ClipboardItemQuery {
                keyword: Some("app:chrome".to_owned()),
                ..Default::default()
            },
            vec!["days20", "today", "yesterday"],
        ),
        (
            ClipboardDateFilter::Yesterday,
            ClipboardItemQuery {
                keyword: Some("invoice".to_owned()),
                ..Default::default()
            },
            vec!["yesterday"],
        ),
        (
            ClipboardDateFilter::Today,
            ClipboardItemQuery {
                keyword: Some("in".to_owned()),
                ..Default::default()
            },
            vec!["today"],
        ),
        (
            ClipboardDateFilter::Today,
            ClipboardItemQuery {
                group_id: Some("g1".to_owned()),
                ..Default::default()
            },
            vec!["today"],
        ),
        (
            ClipboardDateFilter::Last7Days,
            ClipboardItemQuery {
                group: Some(ClipboardGroupFilter::Favorite),
                ..Default::default()
            },
            vec!["yesterday"],
        ),
    ];
    for (date_filter, q, expected) in combined {
        let q = ClipboardItemQuery {
            date_filter: Some(date_filter),
            ..q
        };
        assert_eq!(found(q).await, expected);
    }
}

#[test]
fn escape_like_escapes_special_chars() {
    assert_eq!(escape_like("100%"), "100\\%");
    assert_eq!(escape_like("a_b"), "a\\_b");
    assert_eq!(escape_like("c:\\path"), "c:\\\\path");
}
