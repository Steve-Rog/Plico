//! History queries for the list: filters (kind, type chip, app, pinboard, date, favorite /
//! pinned), FTS5 / LIKE keyword search, order and paging, and locating an item in copy order.

use anyhow::Context;
use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime, TimeDelta, TimeZone, Utc};
use sqlx::{QueryBuilder, Sqlite, SqliteExecutor, SqlitePool};

use super::LIST_SELECT_ITEM;
use crate::core::Result;
use crate::db::models::{
    ClipboardDateFilter, ClipboardGroupFilter, ClipboardItem, ClipboardItemQuery,
    ClipboardItemSort, ClipboardKind, ClipboardTypeFilter,
};

/// Light query returning only items: production uses [`query_items_page`] (which adds the total);
/// this one is for unit test assertions.
#[cfg(test)]
pub async fn query_items(pool: &SqlitePool, q: &ClipboardItemQuery) -> Result<Vec<ClipboardItem>> {
    fetch_items(pool, q, SearchFilter::new(q, &Local::now())).await
}

/// List + total in one go, for the commands' [`ClipboardItemPage`]:
/// one IPC gives "this page / total under the filter / whether more pages exist".
/// `keyword` by length: ≥3 characters use FTS5 (trigram tokens), 1–2 use `LIKE '%kw%'`
/// (for short words: the trigram index needs 3 characters and never matches 1–2).
/// The date chip's period is taken in the process's local time zone, at the time of the call.
pub async fn query_items_page(
    pool: &SqlitePool,
    q: &ClipboardItemQuery,
) -> Result<(Vec<ClipboardItem>, i64)> {
    query_items_page_at(pool, q, &Local::now()).await
}

/// [`query_items_page`] with the clock and time zone of the date chip given by the caller.
async fn query_items_page_at<Tz: TimeZone>(
    pool: &SqlitePool,
    q: &ClipboardItemQuery,
    now: &DateTime<Tz>,
) -> Result<(Vec<ClipboardItem>, i64)> {
    let search = SearchFilter::new(q, now);
    if q.copy_order {
        let mut tx = pool.begin().await.context("begin copy order page")?;
        let items = fetch_items(&mut *tx, q, search.clone()).await?;
        let total = fetch_items_count(&mut *tx, q, search).await?;
        tx.commit().await.context("finish copy order page")?;
        return Ok((items, total));
    }

    let items = fetch_items(pool, q, search.clone()).await?;
    let total = fetch_items_count(pool, q, search).await?;
    Ok((items, total))
}

pub struct HistoryLocation {
    pub index: i64,
    pub offset: i64,
    pub total: i64,
    pub items: Vec<ClipboardItem>,
}

/// Finds a card in unfiltered copy order and loads two pages around it. The raw TEXT key
/// uses the same SQLite comparison as ORDER BY, including equal timestamps from imports.
pub async fn locate_history_item(pool: &SqlitePool, id: &str) -> Result<Option<HistoryLocation>> {
    const PAGE_SIZE: i64 = 30;

    let mut tx = pool.begin().await.context("begin history lookup")?;
    let created_at: Option<String> =
        sqlx::query_scalar("SELECT created_at FROM clipboard_items WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .context("find history card")?;
    let Some(created_at) = created_at else {
        return Ok(None);
    };

    let (index, total): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(CASE WHEN (created_at, id) > (?, ?) THEN 1 END), COUNT(*) \
         FROM clipboard_items",
    )
    .bind(created_at)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .context("count history card position")?;

    let offset = index.saturating_sub(PAGE_SIZE / 2).max(0) / PAGE_SIZE * PAGE_SIZE;
    let query = ClipboardItemQuery {
        copy_order: true,
        limit: PAGE_SIZE * 2,
        offset,
        ..Default::default()
    };
    let items = fetch_items(&mut *tx, &query, SearchFilter::new(&query, &Local::now())).await?;
    tx.commit().await.context("finish history lookup")?;

    Ok(Some(HistoryLocation {
        index,
        offset,
        total,
        items,
    }))
}

/// Query filters resolved before building SQL: the search box input (free-text keyword plus
/// Paste-style `app:` filters) and the date chip's period as UTC bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SearchFilter {
    keyword: KeywordFilter,
    apps: Vec<String>,
    created: Option<CreatedRange>,
}

impl SearchFilter {
    fn new<Tz: TimeZone>(q: &ClipboardItemQuery, now: &DateTime<Tz>) -> Self {
        let (rest, apps) = split_app_filters(q.keyword.as_deref().unwrap_or_default());

        Self {
            keyword: KeywordFilter::from_keyword(Some(rest.as_str())),
            apps,
            created: q.date_filter.map(|filter| date_bounds(filter, now)),
        }
    }
}

/// `created_at` range of a date chip: `start` inclusive, `end` exclusive (only for "yesterday").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CreatedRange {
    start: DateTime<Utc>,
    end: Option<DateTime<Utc>>,
}

/// Bounds of a date chip's period in local calendar days of `now`'s time zone: "today" starts at
/// the local midnight of `now`, "yesterday" is the local day before, the last 7 / 30 days are
/// today plus the 6 / 29 days before. Days are counted on local dates and only then turned into
/// instants, so a daylight-saving day (23 or 25 hours) keeps every boundary at local midnight.
fn date_bounds<Tz: TimeZone>(filter: ClipboardDateFilter, now: &DateTime<Tz>) -> CreatedRange {
    let today = now.date_naive();
    let days_back = match filter {
        ClipboardDateFilter::Today => 0,
        ClipboardDateFilter::Yesterday => 1,
        ClipboardDateFilter::Last7Days => 6,
        ClipboardDateFilter::Last30Days => 29,
    };
    let zone = now.timezone();
    let first_day = today
        .checked_sub_days(Days::new(days_back))
        .unwrap_or(today);

    CreatedRange {
        start: local_day_start(&zone, first_day),
        end: (filter == ClipboardDateFilter::Yesterday).then(|| local_day_start(&zone, today)),
    }
}

/// First instant of a local calendar day: its midnight, the earlier one when the clock goes back
/// over midnight, or the first minute after the gap when a daylight-saving switch skips midnight.
fn local_day_start<Tz: TimeZone>(zone: &Tz, day: NaiveDate) -> DateTime<Utc> {
    let midnight = day.and_time(NaiveTime::MIN);

    (0..=24 * 60)
        .find_map(|minute| {
            zone.from_local_datetime(&(midnight + TimeDelta::minutes(minute)))
                .earliest()
        })
        .map_or_else(|| midnight.and_utc(), |start| start.with_timezone(&Utc))
}

/// Splits `app:name` and `app:"name with spaces"` tokens out of the search text.
/// Returns the remaining text (other tokens joined by single spaces) and the app terms.
fn split_app_filters(input: &str) -> (String, Vec<String>) {
    let mut rest: Vec<String> = Vec::new();
    let mut apps = Vec::new();
    let mut chars = input.chars().peekable();

    while chars.peek().is_some() {
        while chars.peek().is_some_and(|c| c.is_whitespace()) {
            chars.next();
        }
        let mut token = String::new();
        let mut in_quotes = false;
        while let Some(&c) = chars.peek() {
            if c == '"' {
                in_quotes = !in_quotes;
            } else if c.is_whitespace() && !in_quotes {
                break;
            }
            token.push(c);
            chars.next();
        }
        if token.is_empty() {
            continue;
        }

        let app_value = token
            .get(..4)
            .filter(|prefix| prefix.eq_ignore_ascii_case("app:"))
            .map(|_| &token[4..]);
        match app_value {
            Some(app) => {
                let app = app.trim_matches('"').trim();
                if !app.is_empty() {
                    apps.push(app.to_owned());
                }
            }
            None => rest.push(token),
        }
    }

    if apps.is_empty() {
        // No `app:` token: keep the text exactly as typed (whitespace matters for LIKE matching).
        return (input.to_owned(), apps);
    }

    (rest.join(" "), apps)
}

/// Keyword filter: ≥3 characters use FTS5 (trigram), 1–2 use LIKE, empty / blank does not filter.
#[derive(Debug, Clone, PartialEq, Eq)]
enum KeywordFilter {
    None,
    /// The `clipboard_items_fts MATCH ?` expression, with the prefix wildcard.
    Fts(String),
    /// The keyword with `% _ \` escaped; turned into `%<kw>%` over several columns downstream.
    Like(String),
}

impl KeywordFilter {
    /// FTS or LIKE by character count (not bytes). A CJK character counts as 1,
    /// matching trigram's 3-character threshold.
    ///
    /// Note: the threshold applies to **each whitespace-separated word**, not the whole string.
    /// The trigram index never matches
    /// tokens under 3 characters, and in FTS5 several tokens are ANDed, so a single short word
    /// makes the whole expression return nothing (e.g. `a b` becomes `"a"* "b"*`, both < 3).
    /// So FTS is used only when every word has ≥3 characters, otherwise LIKE.
    fn from_keyword(keyword: Option<&str>) -> Self {
        let Some(trimmed) = keyword.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::None;
        };

        let fts_viable = trimmed
            .split_whitespace()
            .all(|token| token.chars().count() >= 3);

        if fts_viable {
            if let Some(expr) = build_fts_expr(trimmed) {
                return Self::Fts(expr);
            }
        }

        Self::Like(escape_like(trimmed))
    }
}

/// Splits the user's keyword into an FTS5 prefix expression (`foo bar` -> `"foo"* "bar"*`).
/// Each word is double-quoted and escaped, so FTS5 syntax in the keyword is never an operator.
/// A blank keyword gives `None`.
fn build_fts_expr(keyword: &str) -> Option<String> {
    let expr = keyword
        .split_whitespace()
        .map(|token| format!("\"{}\"*", token.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ");

    (!expr.is_empty()).then_some(expr)
}

/// Escapes LIKE's special characters (`\ % _`), used with `ESCAPE '\\'` in the SQL.
fn escape_like(keyword: &str) -> String {
    let mut out = String::with_capacity(keyword.len());
    for ch in keyword.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Builds the query: filters (with the optional keyword match), order and paging.
/// Every bind takes an owned / Copy value, so `QueryBuilder` borrowing `q` causes no lifetime
/// trouble.
async fn fetch_items<'e>(
    executor: impl SqliteExecutor<'e>,
    q: &ClipboardItemQuery,
    search: SearchFilter,
) -> Result<Vec<ClipboardItem>> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new(LIST_SELECT_ITEM);
    qb.push(" WHERE 1 = 1");
    push_filter_clauses(&mut qb, q, &search);

    push_order_and_page(&mut qb, q);

    let items = qb
        .build_query_as::<ClipboardItem>()
        .fetch_all(executor)
        .await
        .context("failed to query clipboard items")?;
    Ok(items
        .into_iter()
        .map(ClipboardItem::with_valid_provenance)
        .collect())
}

/// The ids of the page [`query_items_page`] would return for `q`, in list order, without loading
/// the rows: ⌘ / Ctrl+A selects the cards of the whole view, not only the ones the list loaded.
pub async fn query_item_ids(pool: &SqlitePool, q: &ClipboardItemQuery) -> Result<Vec<String>> {
    let search = SearchFilter::new(q, &Local::now());
    let mut qb: QueryBuilder<Sqlite> =
        QueryBuilder::new("SELECT clipboard_items.id FROM clipboard_items");
    qb.push(" WHERE 1 = 1");
    push_filter_clauses(&mut qb, q, &search);
    push_order_and_page(&mut qb, q);

    let ids = qb
        .build_query_scalar::<String>()
        .fetch_all(pool)
        .await
        .context("failed to query clipboard item ids")?;
    Ok(ids)
}

/// Shares the chosen list order and page window between row and ID queries.
fn push_order_and_page(qb: &mut QueryBuilder<Sqlite>, q: &ClipboardItemQuery) {
    qb.push(" ORDER BY ");
    let sort = if q.copy_order {
        ClipboardItemSort::CreatedAt
    } else {
        qb.push("clipboard_items.is_pinned DESC, ");
        q.sort
    };
    match sort {
        ClipboardItemSort::CreatedAt => {
            qb.push("clipboard_items.created_at DESC");
        }
        ClipboardItemSort::UpdatedAt => {
            qb.push("clipboard_items.updated_at DESC, clipboard_items.created_at DESC");
        }
        ClipboardItemSort::UseCount => {
            qb.push("clipboard_items.use_count DESC, clipboard_items.created_at DESC");
        }
    }
    // Equal times (a backup import) must still give the rows and the ids the same order.
    qb.push(", clipboard_items.id DESC");

    qb.push(" LIMIT ").push_bind(q.limit);
    qb.push(" OFFSET ").push_bind(q.offset);
}

/// Counts the rows matching the same filters (no order / paging); shares [`push_filter_clauses`]
/// with [`fetch_items`].
async fn fetch_items_count<'e>(
    executor: impl SqliteExecutor<'e>,
    q: &ClipboardItemQuery,
    search: SearchFilter,
) -> Result<i64> {
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT COUNT(*) FROM clipboard_items");
    qb.push(" WHERE 1 = 1");
    push_filter_clauses(&mut qb, q, &search);

    let row: (i64,) = qb
        .build_query_as()
        .fetch_one(executor)
        .await
        .context("failed to count filtered clipboard items")?;
    Ok(row.0)
}

/// Appends the query's filters to `qb` (no ORDER BY / LIMIT / OFFSET), shared by the list and
/// the count.
fn push_filter_clauses(
    qb: &mut QueryBuilder<Sqlite>,
    q: &ClipboardItemQuery,
    search: &SearchFilter,
) {
    if !search.apps.is_empty() {
        // `app:` filters: OR between apps, AND with everything else. Matches the app name or id,
        // case-insensitively (SQLite LIKE is ASCII case-insensitive).
        qb.push(" AND clipboard_items.source_app_id IN (SELECT id FROM clipboard_apps WHERE ");
        for (index, app) in search.apps.iter().enumerate() {
            if index > 0 {
                qb.push(" OR ");
            }
            let pattern = format!("%{}%", escape_like(app));
            qb.push("name LIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '\\' OR id LIKE ")
                .push_bind(pattern)
                .push(" ESCAPE '\\'");
        }
        qb.push(")");
    }
    match &search.keyword {
        KeywordFilter::None => {}
        KeywordFilter::Fts(expr) => {
            // With the default order the unary `+` stops SQLite from looking up every match by
            // rowid and sorting them all: it walks `idx_clipboard_items_pinned_updated` in list
            // order and stops at the page size. Measured at 50k items: a common word goes from
            // 61 + 24 ms (page + count) to 12 + 14 ms; a rare word from ~0.1 to ~2 ms, since the
            // walk then reaches the end of the index. Other orders have no index, so the rowid
            // lookup stays the cheaper plan there.
            qb.push(if q.sort == ClipboardItemSort::UpdatedAt {
                " AND +clipboard_items.rowid IN (SELECT rowid FROM clipboard_items_fts WHERE clipboard_items_fts MATCH "
            } else {
                " AND clipboard_items.rowid IN (SELECT rowid FROM clipboard_items_fts WHERE clipboard_items_fts MATCH "
            })
            .push_bind(expr.clone())
            .push(")");
        }
        KeywordFilter::Like(kw) => {
            // The FTS index covers search_text / note; the LIKE fallback matches the same columns,
            // so 1–2 character words match the same fields as long ones.
            let pattern = format!("%{kw}%");
            qb.push(" AND (clipboard_items.search_text LIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '\\' OR clipboard_items.note LIKE ")
                .push_bind(pattern)
                .push(" ESCAPE '\\')");
        }
    }
    // group (UI tab) overrides an explicit kind / favorite; when None the explicit fields apply
    // (used by unit tests).
    let (effective_kind, effective_favorite) = match q.group {
        Some(ClipboardGroupFilter::All) => (None, None),
        Some(ClipboardGroupFilter::Text) => (Some(ClipboardKind::Text), None),
        Some(ClipboardGroupFilter::Image) => (Some(ClipboardKind::Image), None),
        Some(ClipboardGroupFilter::Files) => (Some(ClipboardKind::Files), None),
        Some(ClipboardGroupFilter::Favorite) => (None, Some(true)),
        None => (q.kind, q.favorite),
    };
    match q.type_filter {
        Some(type_filter) => push_type_filter(qb, type_filter),
        None => {
            if let Some(kind) = effective_kind {
                qb.push(" AND clipboard_items.kind = ").push_bind(kind);
            }
        }
    }
    if let Some(group_id) = &q.group_id {
        qb.push(
            " AND EXISTS (SELECT 1 FROM clipboard_item_groups AS item_groups \
             WHERE item_groups.item_id = clipboard_items.id AND item_groups.group_id = ",
        )
        .push_bind(group_id.clone())
        .push(")");
    }
    if let Some(favorite) = effective_favorite {
        qb.push(" AND clipboard_items.is_favorite = ")
            .push_bind(favorite);
    }
    if let Some(pinned) = q.pinned {
        qb.push(" AND clipboard_items.is_pinned = ")
            .push_bind(pinned);
    }
    if let Some(created) = search.created {
        // Bound as `DateTime<Utc>`, so the value has the RFC 3339 `+00:00` shape every writer
        // stores and the TEXT comparison orders by time.
        qb.push(" AND clipboard_items.created_at >= ")
            .push_bind(created.start);
        if let Some(end) = created.end {
            qb.push(" AND clipboard_items.created_at < ").push_bind(end);
        }
    }
}

/// Appends the SQL for a content-type chip. Links and colors are text items with that `sub_kind`;
/// the text type excludes them.
fn push_type_filter(qb: &mut QueryBuilder<Sqlite>, type_filter: ClipboardTypeFilter) {
    let (kind, sub_kind) = type_filter.parts();
    qb.push(" AND clipboard_items.kind = ").push_bind(kind);
    if let Some(sub_kind) = sub_kind {
        qb.push(" AND clipboard_items.sub_kind = ")
            .push_bind(sub_kind);
    } else if type_filter == ClipboardTypeFilter::Text {
        qb.push(" AND (clipboard_items.sub_kind IS NULL OR clipboard_items.sub_kind NOT IN (")
            .push_bind(ClipboardTypeFilter::Link.parts().1)
            .push(", ")
            .push_bind(ClipboardTypeFilter::Color.parts().1)
            .push("))");
    }
}

#[cfg(test)]
mod tests;
