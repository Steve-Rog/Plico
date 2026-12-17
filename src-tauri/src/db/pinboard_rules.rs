//! Local rules for filing new clipboard captures in existing pinboards.

use anyhow::Context;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqliteExecutor, SqlitePool};
use uuid::Uuid;

use super::groups::{add_item_groups_in_tx, sync_legacy_group_id};
use super::models::{ClipboardItem, ClipboardTypeFilter, Platform};
use crate::clipboard::app_identity::package_key;
use crate::core::{AppError, Result};
use crate::i18n::commands::Key;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum RuleItemType {
    Any,
    Text,
    Link,
    Image,
    Files,
    Color,
}

impl From<ClipboardTypeFilter> for RuleItemType {
    fn from(filter: ClipboardTypeFilter) -> Self {
        match filter {
            ClipboardTypeFilter::Text => Self::Text,
            ClipboardTypeFilter::Link => Self::Link,
            ClipboardTypeFilter::Image => Self::Image,
            ClipboardTypeFilter::Files => Self::Files,
            ClipboardTypeFilter::Color => Self::Color,
        }
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PinboardRule {
    pub id: String,
    pub platform: Platform,
    pub app_key: String,
    pub item_type: RuleItemType,
    pub group_id: String,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinboardRuleInput {
    pub platform: Platform,
    pub app_key: String,
    pub item_type: RuleItemType,
    pub group_id: String,
    pub enabled: Option<bool>,
}

pub async fn list_rules(pool: &SqlitePool) -> Result<Vec<PinboardRule>> {
    Ok(sqlx::query_as(
        "SELECT id, platform, app_key, item_type, group_id, enabled, created_at, updated_at \
         FROM automatic_pinboard_rules ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await
    .context("failed to list automatic pinboard rules")?)
}

pub async fn create_rule(pool: &SqlitePool, input: PinboardRuleInput) -> Result<PinboardRule> {
    let now = Utc::now();
    let app_key = validate_input(&input)?;
    let result = sqlx::query_as(
        "INSERT INTO automatic_pinboard_rules \
         (id, platform, app_key, item_type, group_id, enabled, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
         RETURNING id, platform, app_key, item_type, group_id, enabled, created_at, updated_at",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(input.platform)
    .bind(app_key)
    .bind(input.item_type)
    .bind(&input.group_id)
    .bind(input.enabled.unwrap_or(true))
    .bind(now)
    .bind(now)
    .fetch_one(pool)
    .await;
    result.map_err(rule_write_error)
}

pub async fn update_rule(
    pool: &SqlitePool,
    id: &str,
    input: PinboardRuleInput,
) -> Result<PinboardRule> {
    let app_key = validate_input(&input)?;
    let result = sqlx::query_as(
        "UPDATE automatic_pinboard_rules SET platform = ?, app_key = ?, item_type = ?, \
         group_id = ?, enabled = COALESCE(?, enabled), updated_at = ? WHERE id = ? \
         RETURNING id, platform, app_key, item_type, group_id, enabled, created_at, updated_at",
    )
    .bind(input.platform)
    .bind(app_key)
    .bind(input.item_type)
    .bind(&input.group_id)
    .bind(input.enabled)
    .bind(Utc::now())
    .bind(id)
    .fetch_one(pool)
    .await;
    result.map_err(rule_write_error)
}

pub async fn delete_rule(pool: &SqlitePool, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM automatic_pinboard_rules WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await
        .context("failed to delete automatic pinboard rule")?;
    Ok(())
}

/// Files the effective history row using the app and type of the new capture. `app_ids` are the
/// source and, when another app hosts its window, the host. The transaction also protects the
/// sensitivity check and legacy group mirror from concurrent writes.
pub(crate) async fn file_capture(
    pool: &SqlitePool,
    id: &str,
    item: &ClipboardItem,
    platform: Platform,
    app_ids: &[&str],
    content_allows_filing: impl FnOnce() -> bool,
    is_live: impl FnOnce() -> bool,
) -> Result<bool> {
    if item.is_sensitive {
        return Ok(false);
    }

    let item_type = RuleItemType::from(ClipboardTypeFilter::for_contents(item.kind, item.sub_kind));
    let app_keys: Vec<String> = app_ids
        .iter()
        .map(|id| app_match_key(platform, id))
        .collect();
    // With no matching rules (the default), a copy never needs a second writer lock.
    let matching = matching_group_ids(pool, platform, &app_keys, item_type).await?;
    if matching.is_empty() || !content_allows_filing() {
        return Ok(false);
    }

    let mut tx = pool
        .begin_with("BEGIN IMMEDIATE")
        .await
        .context("failed to start automatic pinboard filing")?;
    if !is_live() {
        return Ok(false);
    }

    let can_file: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM clipboard_items \
         WHERE id = ? AND content_hash = ? AND is_sensitive = 0)",
    )
    .bind(id)
    .bind(&item.content_hash)
    .fetch_one(&mut *tx)
    .await
    .context("failed to check the item to file")?;
    if !can_file {
        return Ok(false);
    }

    // Read again under the lock: a rule deleted in between is not applied.
    let groups = matching_group_ids(&mut *tx, platform, &app_keys, item_type).await?;

    let filed = add_item_groups_in_tx(&mut tx, id, &groups).await?;
    if filed {
        sync_legacy_group_id(&mut tx, id).await?;
    }
    tx.commit()
        .await
        .context("failed to commit automatic pinboard filing")?;
    Ok(filed)
}

/// The pinboards of the enabled rules for one of `app_keys` (match keys) and this type, each once.
/// Compared here and not in SQL, which cannot fold the version in the path of an app.
async fn matching_group_ids<'e>(
    executor: impl SqliteExecutor<'e>,
    platform: Platform,
    app_keys: &[String],
    item_type: RuleItemType,
) -> Result<Vec<String>> {
    let rules: Vec<(String, String)> = sqlx::query_as(
        "SELECT app_key, group_id FROM automatic_pinboard_rules \
         WHERE enabled = 1 AND platform = ? AND item_type IN ('any', ?) ORDER BY created_at, id",
    )
    .bind(platform)
    .bind(item_type)
    .fetch_all(executor)
    .await
    .context("failed to find automatic pinboard rules")?;

    let mut group_ids: Vec<String> = Vec::new();
    for (app_key, group_id) in rules {
        if app_keys.contains(&app_match_key(platform, &app_key)) && !group_ids.contains(&group_id) {
            group_ids.push(group_id);
        }
    }

    Ok(group_ids)
}

/// Normalizes Windows path syntax without resolving it on disk. Keep picker casing in storage
/// for looking up the display name and icon in the app registry.
fn normalize_app_key(platform: Platform, key: &str) -> String {
    if platform == Platform::Macos {
        return key.to_owned();
    }

    let path = key.replace('/', "\\");
    if path
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(r"\\?\UNC\"))
    {
        return format!(r"\\{}", &path[8..]);
    }
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
}

/// What two ids of the same app have in common: for auto-filing, the exclusion check and the app
/// picker. On Windows it ignores ASCII case (as the unique index of the rules does), path syntax
/// and the version in the path of a Store or Squirrel app. Only for comparing: published history,
/// rules and settings keep their ids.
pub(crate) fn app_match_key(platform: Platform, key: &str) -> String {
    let mut key = normalize_app_key(platform, key);
    if platform == Platform::Windows {
        key.make_ascii_lowercase();
        key = package_key(&key);
    }
    key
}

/// Rejects invalid command arguments before persisting a rule. The app ID can outlive an app row.
fn validate_input(input: &PinboardRuleInput) -> Result<String> {
    let app_key = normalize_app_key(input.platform, &input.app_key);
    if app_key.trim().is_empty() || app_key.len() > 4096 || app_key.chars().any(char::is_control) {
        return Err(AppError::user(Key::PinboardRuleInvalidApp));
    }
    Ok(app_key)
}

/// Turns repository conflicts into localized command errors without echoing application paths.
fn rule_write_error(error: sqlx::Error) -> AppError {
    let key = match &error {
        sqlx::Error::RowNotFound => Key::PinboardRuleMissing,
        sqlx::Error::Database(err) if err.is_unique_violation() => Key::PinboardRuleDuplicate,
        sqlx::Error::Database(err) if err.is_foreign_key_violation() => {
            Key::PinboardRuleMissingGroup
        }
        _ => {
            return anyhow::Error::new(error)
                .context("failed to save automatic pinboard rule")
                .into()
        }
    };
    AppError::user(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::{build_item, ClipboardPayload, ImageStore, TextPayload};
    use crate::db::apps::upsert_app;
    use crate::db::groups::{
        delete_group, insert_group, item_group_ids, toggle_item_group, update_group,
    };
    use crate::db::items::{find_item_by_id, upsert_item};
    use crate::db::models::{ClipboardApp, ClipboardGroup, ClipboardKind, ClipboardSubKind};
    use crate::db::test_support::memory_pool;

    const FIREFOX: &str = "org.example.Firefox";
    const CHROME: &str = "org.example.Chrome";

    async fn board(pool: &SqlitePool, id: &str) {
        let now = Utc::now();
        insert_group(
            pool,
            &ClipboardGroup {
                id: id.into(),
                name: id.into(),
                icon: String::new(),
                color: None,
                is_hidden: false,
                sort_order: 0,
                created_at: now,
                updated_at: now,
            },
        )
        .await
        .unwrap();
    }

    fn rule(app_key: &str, item_type: RuleItemType, group_id: &str) -> PinboardRuleInput {
        PinboardRuleInput {
            platform: Platform::Macos,
            app_key: app_key.into(),
            item_type,
            group_id: group_id.into(),
            enabled: Some(true),
        }
    }

    async fn app(pool: &SqlitePool, id: &str) {
        let now = Utc::now();
        upsert_app(
            pool,
            &ClipboardApp {
                id: id.into(),
                name: id.into(),
                icon_file: None,
                platform: Platform::Macos,
                created_at: now,
                updated_at: now,
            },
        )
        .await
        .unwrap();
    }

    fn item(content: &str) -> ClipboardItem {
        let dir = tempfile::tempdir().unwrap();
        let store = ImageStore::for_test(dir.path().join("images"));
        build_item(
            &store,
            &ClipboardPayload::Text(TextPayload {
                text: content.to_owned(),
                html: None,
                rtf: None,
                editor_mode: None,
            }),
        )
        .unwrap()
        .unwrap()
    }

    #[tokio::test]
    async fn duplicates_follow_the_live_source_and_can_refile_a_removed_card() {
        let pool = memory_pool().await;
        board(&pool, "work").await;
        app(&pool, FIREFOX).await;
        app(&pool, CHROME).await;
        create_rule(&pool, rule(CHROME, RuleItemType::Link, "work"))
            .await
            .unwrap();

        for (first, second, url) in [
            (FIREFOX, CHROME, "https://example.test/one"),
            (CHROME, FIREFOX, "https://example.test/two"),
        ] {
            let mut original = item(url);
            original.source_app_id = Some(first.into());
            upsert_item(&pool, &original, original.updated_at)
                .await
                .unwrap();

            let mut repeated = item(url);
            repeated.source_app_id = Some(second.into());
            let result = upsert_item(&pool, &repeated, repeated.updated_at)
                .await
                .unwrap();
            assert!(result.deduplicated);
            assert_eq!(result.id, original.id);
            let filed = file_capture(
                &pool,
                &result.id,
                &repeated,
                Platform::Macos,
                &[second],
                || true,
                || true,
            )
            .await
            .unwrap();
            assert_eq!(filed, second == CHROME);
            let saved = find_item_by_id(&pool, &result.id).await.unwrap().unwrap();
            assert_eq!(saved.source_app_id.as_deref(), Some(first));
            assert_eq!(
                saved.updated_at,
                repeated.updated_at.max(original.updated_at)
            );
            assert_eq!(saved.group_id.as_deref(), filed.then_some("work"));
            if filed {
                assert!(!toggle_item_group(&pool, &result.id, "work").await.unwrap());
                assert!(file_capture(
                    &pool,
                    &result.id,
                    &repeated,
                    Platform::Macos,
                    &[second],
                    || true,
                    || true,
                )
                .await
                .unwrap());
            }
        }
    }

    #[tokio::test]
    async fn inspects_content_only_when_a_rule_matches() {
        let pool = memory_pool().await;
        board(&pool, "work").await;
        let item = item("https://example.test/confirm");
        upsert_item(&pool, &item, item.updated_at).await.unwrap();

        assert!(!file_capture(
            &pool,
            &item.id,
            &item,
            Platform::Macos,
            &[CHROME],
            || panic!("content check ran without any matching rule"),
            || true
        )
        .await
        .unwrap());

        create_rule(&pool, rule(CHROME, RuleItemType::Link, "work"))
            .await
            .unwrap();
        let checked = std::cell::Cell::new(false);
        assert!(!file_capture(
            &pool,
            &item.id,
            &item,
            Platform::Macos,
            &[CHROME],
            || {
                checked.set(true);
                false
            },
            || true
        )
        .await
        .unwrap());
        assert!(checked.get());
        assert!(item_group_ids(&pool, &item.id).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn all_types_choose_the_same_groups_as_the_type_chips() {
        let pool = memory_pool().await;
        for (item_type, group_id) in [
            (RuleItemType::Any, "everything"),
            (RuleItemType::Text, "text"),
            (RuleItemType::Link, "link"),
            (RuleItemType::Image, "image"),
            (RuleItemType::Files, "files"),
            (RuleItemType::Color, "color"),
        ] {
            board(&pool, group_id).await;
            create_rule(&pool, rule(CHROME, item_type, group_id))
                .await
                .unwrap();
        }
        // Overlapping Any and Link rules to the same board are safe and idempotent.
        create_rule(&pool, rule(CHROME, RuleItemType::Link, "everything"))
            .await
            .unwrap();

        for (kind, sub_kind, expected) in [
            (ClipboardKind::Text, None, "text"),
            (ClipboardKind::Text, Some(ClipboardSubKind::Html), "text"),
            (ClipboardKind::Text, Some(ClipboardSubKind::Url), "link"),
            (ClipboardKind::Text, Some(ClipboardSubKind::Color), "color"),
            (ClipboardKind::Image, None, "image"),
            (ClipboardKind::Files, None, "files"),
        ] {
            let mut item = item("fixture text");
            item.kind = kind;
            item.sub_kind = sub_kind;
            crate::db::items::insert_item(&pool, &item).await.unwrap();
            assert!(file_capture(
                &pool,
                &item.id,
                &item,
                Platform::Macos,
                &[CHROME],
                || true,
                || true
            )
            .await
            .unwrap());
            assert!(!file_capture(
                &pool,
                &item.id,
                &item,
                Platform::Macos,
                &[CHROME],
                || true,
                || true
            )
            .await
            .unwrap());
            let mut groups = item_group_ids(&pool, &item.id).await.unwrap();
            groups.sort();
            let mut expected = ["everything", expected];
            expected.sort();
            assert_eq!(groups, expected);
        }
    }

    #[tokio::test]
    async fn skips_sensitive_or_stale_captures() {
        let pool = memory_pool().await;
        board(&pool, "work").await;
        create_rule(&pool, rule(CHROME, RuleItemType::Any, "work"))
            .await
            .unwrap();

        for (stored_sensitive, incoming_sensitive, live) in [
            (true, false, true),
            (false, true, true),
            (false, false, false),
        ] {
            let mut item = item("synthetic capture");
            item.is_sensitive = stored_sensitive;
            crate::db::items::insert_item(&pool, &item).await.unwrap();
            item.is_sensitive = incoming_sensitive;
            assert!(!file_capture(
                &pool,
                &item.id,
                &item,
                Platform::Macos,
                &[CHROME],
                || true,
                || live
            )
            .await
            .unwrap());
            assert!(item_group_ids(&pool, &item.id).await.unwrap().is_empty());
        }
    }

    #[tokio::test]
    async fn skips_if_the_effective_card_changed_since_capture() {
        let pool = memory_pool().await;
        board(&pool, "work").await;
        create_rule(&pool, rule(CHROME, RuleItemType::Any, "work"))
            .await
            .unwrap();
        let captured = item("original fixture");
        upsert_item(&pool, &captured, captured.updated_at)
            .await
            .unwrap();
        sqlx::query("UPDATE clipboard_items SET content = ?, content_hash = ? WHERE id = ?")
            .bind("edited fixture")
            .bind("edited-hash")
            .bind(&captured.id)
            .execute(&pool)
            .await
            .unwrap();

        assert!(!file_capture(
            &pool,
            &captured.id,
            &captured,
            Platform::Macos,
            &[CHROME],
            || true,
            || true,
        )
        .await
        .unwrap());
        assert!(item_group_ids(&pool, &captured.id)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn editing_conditions_preserves_the_disabled_state() {
        let pool = memory_pool().await;
        board(&pool, "work").await;
        let mut input = rule(CHROME, RuleItemType::Link, "work");
        input.enabled = Some(false);
        let disabled = create_rule(&pool, input).await.unwrap();
        let mut edit = rule(CHROME, RuleItemType::Text, "work");
        edit.enabled = None;
        let edited = update_rule(&pool, &disabled.id, edit).await.unwrap();

        assert!(!edited.enabled);
        assert_eq!(edited.item_type, RuleItemType::Text);
    }

    #[tokio::test]
    async fn manages_rules_with_board_lifecycle_and_windows_path_aliases() {
        let pool = memory_pool().await;
        board(&pool, "work").await;
        let mut input = rule(r"C:\Test\Browser.exe", RuleItemType::Link, "work");
        input.platform = Platform::Windows;
        input.enabled = Some(false);
        let created = create_rule(&pool, input).await.unwrap();
        let mut alias = rule(r"\\?\c:\test\BROWSER.EXE", RuleItemType::Link, "work");
        alias.platform = Platform::Windows;
        assert!(
            create_rule(&pool, rule(CHROME, RuleItemType::Any, "removed"))
                .await
                .is_err()
        );
        let item = item("https://example.test");
        upsert_item(&pool, &item, item.updated_at).await.unwrap();
        assert!(!file_capture(
            &pool,
            &item.id,
            &item,
            Platform::Windows,
            &[&alias.app_key],
            || true,
            || true,
        )
        .await
        .unwrap());

        let updated = update_rule(&pool, &created.id, alias).await.unwrap();
        assert_eq!(created.created_at, updated.created_at);
        assert!(updated.enabled);
        let mut duplicate = rule("C:/TEST/browser.exe", RuleItemType::Link, "work");
        duplicate.platform = Platform::Windows;
        assert!(create_rule(&pool, duplicate).await.is_err());
        update_group(&pool, "work", "Renamed", "", None, false)
            .await
            .unwrap();
        assert!(file_capture(
            &pool,
            &item.id,
            &item,
            Platform::Windows,
            &[&created.app_key],
            || true,
            || true,
        )
        .await
        .unwrap());
        assert_eq!(list_rules(&pool).await.unwrap()[0].group_id, "work");
        delete_group(&pool, "work").await.unwrap();
        assert!(list_rules(&pool).await.unwrap().is_empty());
        assert!(item_group_ids(&pool, &item.id).await.unwrap().is_empty());
        assert!(find_item_by_id(&pool, &item.id).await.unwrap().is_some());
        assert_eq!(
            app_match_key(Platform::Windows, r"\\?\UnC\test\App.exe"),
            r"\\test\app.exe"
        );
    }

    #[tokio::test]
    async fn a_rule_follows_a_packaged_app_after_an_update_and_covers_its_host() {
        let old = r"C:\Program Files\WindowsApps\Calc_1.0.0.0_x64__8wekyb3d8bbwe\Calc.exe";
        let new = r"C:\Program Files\WindowsApps\Calc_2.0.0.0_x64__8wekyb3d8bbwe\Calc.exe";
        let other = r"C:\Program Files\WindowsApps\Notes_2.0.0.0_x64__8wekyb3d8bbwe\Calc.exe";
        let host = r"C:\Windows\System32\ApplicationFrameHost.exe";
        let pool = memory_pool().await;
        // Two rules that differ only by version can exist: the index compares whole paths.
        for (app_id, group_id) in [(old, "app"), (new, "app"), (old, "older"), (host, "hosted")] {
            if group_id != "app" || app_id == old {
                board(&pool, group_id).await;
            }
            let mut input = rule(app_id, RuleItemType::Any, group_id);
            input.platform = Platform::Windows;
            create_rule(&pool, input).await.unwrap();
        }

        for (index, (app_ids, expected)) in [
            (vec![new], vec!["app", "older"]),
            (vec![new, host], vec!["app", "hosted", "older"]),
            (vec![other], vec![]),
        ]
        .into_iter()
        .enumerate()
        {
            let item = item(&format!("synthetic capture {index}"));
            upsert_item(&pool, &item, item.updated_at).await.unwrap();
            let filed = file_capture(
                &pool,
                &item.id,
                &item,
                Platform::Windows,
                &app_ids,
                || true,
                || true,
            )
            .await
            .unwrap();

            assert_eq!(filed, !expected.is_empty());
            let mut groups = item_group_ids(&pool, &item.id).await.unwrap();
            groups.sort();
            assert_eq!(groups, expected);
        }
    }

    #[tokio::test]
    async fn a_rule_follows_an_app_with_a_folder_per_version_after_an_update() {
        let old = r"C:\Users\test\AppData\Local\Chat\app-1.0.9\Chat.exe";
        let new = r"C:\Users\test\AppData\Local\Chat\app-1.0.10\Chat.exe";
        let other = r"C:\Users\test\AppData\Local\ChatBeta\app-1.0.9\Chat.exe";
        let pool = memory_pool().await;
        board(&pool, "chat").await;
        let mut input = rule(old, RuleItemType::Any, "chat");
        input.platform = Platform::Windows;
        create_rule(&pool, input).await.unwrap();

        for (app_id, expected) in [(new, vec!["chat"]), (other, vec![])] {
            let item = item(&format!("synthetic capture from {app_id}"));
            upsert_item(&pool, &item, item.updated_at).await.unwrap();
            let filed = file_capture(
                &pool,
                &item.id,
                &item,
                Platform::Windows,
                &[app_id],
                || true,
                || true,
            )
            .await
            .unwrap();

            assert_eq!(filed, !expected.is_empty());
            assert_eq!(item_group_ids(&pool, &item.id).await.unwrap(), expected);
        }
        // Only the comparison folds the version: the stored rule keeps its path.
        assert_eq!(list_rules(&pool).await.unwrap()[0].app_key, old);
    }

    #[tokio::test]
    async fn failure_rolls_back_filing_without_undoing_history_capture() {
        let pool = memory_pool().await;
        board(&pool, "work").await;
        create_rule(&pool, rule(CHROME, RuleItemType::Any, "work"))
            .await
            .unwrap();
        let item = item("synthetic capture");
        upsert_item(&pool, &item, item.updated_at).await.unwrap();
        sqlx::query(
            "CREATE TRIGGER reject_mirror BEFORE UPDATE OF group_id ON clipboard_items \
                     BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
        )
        .execute(&pool)
        .await
        .unwrap();

        assert!(file_capture(
            &pool,
            &item.id,
            &item,
            Platform::Macos,
            &[CHROME],
            || true,
            || true
        )
        .await
        .is_err());
        assert!(find_item_by_id(&pool, &item.id).await.unwrap().is_some());
        assert!(item_group_ids(&pool, &item.id).await.unwrap().is_empty());
    }
}
