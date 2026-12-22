//! Applying an imported backup to the live data: merge into the current history, or replace it
//! (overwrite, with the watcher paused); the frontend is notified either way.

use super::*;
use crate::db::models::{SourceDeviceId, SourceDeviceName};

/// Merge import: adds the backup's items, pinboards, apps and icons that are not already there,
/// copies only missing resource files, then applies the backup's settings.
pub(super) async fn merge_import(
    app: &AppHandle,
    pool: &SqlitePool,
    root: &Path,
    _options: &ImportHistoryBackupOptions,
) -> Result<ImportHistoryBackupResult> {
    let db_path = root.join(DB_ARCHIVE_DIR).join(DB_FILENAME);
    let backup_pool = open_backup_db(&db_path).await?;
    let outcome = merge_history(pool, &backup_pool).await?;
    let resources = root.join(RESOURCES_ARCHIVE_DIR);
    let imported_resources =
        copy_dir_missing(&resources, &crate::core::paths::resources_dir(app)?)?;
    emit_clipboard_imported(app);

    let settings_path = root.join(CONFIG_ARCHIVE_DIR).join(SETTINGS_FILENAME);
    let patch = read_json_file(&settings_path)?;
    let next = app
        .state::<crate::settings::SettingsStore>()
        .update_from_backup(patch)?;
    crate::settings::apply_all(app, &next);
    crate::settings::emit_updated(app, &next);

    Ok(ImportHistoryBackupResult {
        strategy: BackupImportStrategy::Merge,
        imported_items: outcome.imported_items,
        skipped_items: outcome.skipped_items,
        imported_resources,
        imported_settings: true,
        requires_restart: false,
    })
}

/// Overwrite import: replaces the live database and resources with the backup's (watcher paused,
/// database pool reopened), then applies its settings.
pub(super) async fn overwrite_import(
    app: &AppHandle,
    db: &crate::db::DatabaseState,
    root: &Path,
    _options: &ImportHistoryBackupOptions,
) -> Result<ImportHistoryBackupResult> {
    let db_src = root.join(DB_ARCHIVE_DIR).join(DB_FILENAME);
    disable_imported_pinboard_rules(&db_src).await?;
    let _edits = crate::clipboard::image_edit::suspend(app).await;
    let app_for_db = app.clone();
    db.close_and_replace(|| {
        let app = app_for_db.clone();
        let db_src = db_src.clone();
        async move {
            replace_live_database(&app, &db_src)?;
            crate::db::init(&app).await
        }
    })
    .await?;

    let resources_src = root.join(RESOURCES_ARCHIVE_DIR);
    let resources_result = if resources_src.exists() {
        crate::core::paths::resources_dir(app).and_then(|dst| replace_dir(&resources_src, &dst))
    } else {
        Ok(())
    };

    // Deleted items waiting for undo belong to the replaced history: an undo must not put them
    // into the imported one. Their files go unless the imported history uses them too.
    crate::clipboard::finalize_pending(app).await;
    // An old backup brings the residue of its own deletions; the next launch tries again on failure.
    if let Err(err) = crate::db::erase::clean_residue(&db.pool().await).await {
        log::warn!("erase the residue of the imported history failed: {err}");
    }
    if let Err(err) = crate::db::recheck::uncover_false_tokens(&db.pool().await).await {
        log::warn!("recheck the sensitive items of the imported history failed: {err}");
    }
    refresh_apps_registry(app).await;
    emit_clipboard_imported(app);
    resources_result?;

    let settings_path = root.join(CONFIG_ARCHIVE_DIR).join(SETTINGS_FILENAME);
    let next = app
        .state::<crate::settings::SettingsStore>()
        .replace_from_file(&settings_path)?;
    crate::settings::apply_all(app, &next);
    crate::settings::emit_updated(app, &next);

    Ok(ImportHistoryBackupResult {
        strategy: BackupImportStrategy::Overwrite,
        imported_items: 0,
        skipped_items: 0,
        imported_resources: 0,
        imported_settings: true,
        requires_restart: false,
    })
}

pub(super) struct MergeOutcome {
    pub(super) imported_items: u64,
    pub(super) skipped_items: u64,
}

pub(super) async fn open_backup_db(path: &Path) -> Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);

    Ok(SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .with_context(|| format!("failed to open backup database at {path:?}"))?)
}

pub(super) async fn merge_history(
    current: &SqlitePool,
    backup: &SqlitePool,
) -> Result<MergeOutcome> {
    let mut tx = current
        .begin_with("BEGIN IMMEDIATE")
        .await
        .context("failed to begin import")?;
    merge_groups(&mut tx, backup).await?;
    merge_apps(&mut tx, backup).await?;
    merge_file_type_icons(&mut tx, backup).await?;
    let outcome = merge_items(&mut tx, backup).await?;
    merge_item_groups(&mut tx, backup).await?;
    tx.commit().await.context("failed to commit import")?;

    Ok(outcome)
}

pub(super) async fn merge_groups(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    backup: &SqlitePool,
) -> Result<()> {
    // Backups made before pinboard colors existed have no `color` column.
    let (has_color,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM pragma_table_info('clipboard_groups') WHERE name = 'color'",
    )
    .fetch_one(backup)
    .await
    .context("failed to inspect backup groups")?;
    let select = if has_color > 0 {
        "SELECT id, name, icon, color, is_hidden, sort_order, created_at, updated_at \
         FROM clipboard_groups"
    } else {
        "SELECT id, name, icon, NULL, is_hidden, sort_order, created_at, updated_at \
         FROM clipboard_groups"
    };

    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<String>,
            bool,
            i64,
            DateTime<Utc>,
            DateTime<Utc>,
        ),
    >(select)
    .fetch_all(backup)
    .await
    .context("failed to read backup groups")?;

    for row in rows {
        sqlx::query(
            "INSERT OR IGNORE INTO clipboard_groups \
             (id, name, icon, color, is_hidden, sort_order, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(row.0)
        .bind(row.1)
        .bind(row.2)
        .bind(row.3)
        .bind(row.4)
        .bind(row.5)
        .bind(row.6)
        .bind(row.7)
        .execute(&mut **tx)
        .await
        .context("failed to import group")?;
    }

    Ok(())
}

/// Pinboard memberships: from `clipboard_item_groups` when the backup has it, otherwise from the
/// legacy single `group_id` column. Rows whose item or pinboard is not in the current DB are skipped.
pub(super) async fn merge_item_groups(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    backup: &SqlitePool,
) -> Result<()> {
    let (has_table,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'clipboard_item_groups'",
    )
    .fetch_one(backup)
    .await
    .context("failed to inspect backup pinboard memberships")?;
    // Items are matched by content hash: an item deduplicated against an existing one keeps the
    // current DB's id, so the backup's own item id cannot be used to find it.
    let select = if has_table > 0 {
        "SELECT i.content_hash, g.group_id FROM clipboard_item_groups g \
         JOIN clipboard_items i ON i.id = g.item_id"
    } else {
        "SELECT content_hash, group_id FROM clipboard_items WHERE group_id IS NOT NULL"
    };
    let rows: Vec<(String, String)> = sqlx::query_as(select)
        .fetch_all(backup)
        .await
        .context("failed to read backup pinboard memberships")?;

    let now = Utc::now();
    let mut skipped = 0usize;
    for (content_hash, group_id) in rows {
        let inserted = sqlx::query(
            "INSERT OR IGNORE INTO clipboard_item_groups (item_id, group_id, created_at, updated_at) \
             SELECT i.id, g.id, ?, ? FROM clipboard_items i, clipboard_groups g \
             WHERE i.content_hash = ? AND g.id = ?",
        )
        .bind(now)
        .bind(now)
        .bind(&content_hash)
        .bind(&group_id)
        .execute(&mut **tx)
        .await
        .context("failed to import pinboard membership")?
        .rows_affected();
        if inserted == 0 {
            skipped += 1;
        }
    }
    if skipped > 0 {
        log::info!(
            "backup import: {skipped} pinboard memberships skipped (already set or unknown)"
        );
    }

    Ok(())
}

pub(super) async fn merge_apps(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    backup: &SqlitePool,
) -> Result<()> {
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<String>,
            String,
            DateTime<Utc>,
            DateTime<Utc>,
        ),
    >(
        "SELECT id, name, icon_file, platform, created_at, updated_at FROM clipboard_apps"
    )
    .fetch_all(backup)
    .await
    .context("failed to read backup apps")?;

    for mut row in rows {
        // A crafted backup could name any path as the icon: keep the app, drop the icon.
        if row
            .2
            .as_deref()
            .is_some_and(|name| !crate::clipboard::is_hash_png_name(name))
        {
            log::warn!(
                "backup app {} has an invalid icon file name, icon dropped",
                row.0
            );
            row.2 = None;
        }
        sqlx::query(
            "INSERT OR IGNORE INTO clipboard_apps \
             (id, name, icon_file, platform, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(row.0)
        .bind(row.1)
        .bind(row.2)
        .bind(row.3)
        .bind(row.4)
        .bind(row.5)
        .execute(&mut **tx)
        .await
        .context("failed to import app")?;
    }

    Ok(())
}

pub(super) async fn merge_file_type_icons(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    backup: &SqlitePool,
) -> Result<()> {
    let rows = sqlx::query_as::<_, (String, String, String, DateTime<Utc>, DateTime<Utc>)>(
        "SELECT cache_key, platform, icon_file, created_at, updated_at FROM file_type_icons",
    )
    .fetch_all(backup)
    .await
    .context("failed to read backup file type icons")?;

    for row in rows {
        // Only a cache: a row with an invalid icon file name is not worth keeping.
        if !crate::clipboard::is_hash_png_name(&row.2) {
            log::warn!("backup file type icon {} skipped: invalid file name", row.0);
            continue;
        }
        sqlx::query(
            "INSERT OR IGNORE INTO file_type_icons \
             (cache_key, platform, icon_file, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(row.0)
        .bind(row.1)
        .bind(row.2)
        .bind(row.3)
        .bind(row.4)
        .execute(&mut **tx)
        .await
        .context("failed to import file type icon")?;
    }

    Ok(())
}

pub(super) async fn merge_items(
    tx: &mut sqlx::Transaction<'_, Sqlite>,
    backup: &SqlitePool,
) -> Result<MergeOutcome> {
    const SELECT_WITH_PROVENANCE: &str =
        "SELECT id, kind, sub_kind, group_id, source_app_id, content, content_hash, search_text, \
         summary, file_types, size, width, height, use_count, is_favorite, is_pinned, is_sensitive, platform, note, \
         created_at, updated_at, source_device_id, source_device_name \
         FROM clipboard_items ORDER BY created_at ASC";
    const SELECT_LEGACY: &str =
        "SELECT id, kind, sub_kind, group_id, source_app_id, content, content_hash, search_text, \
         summary, file_types, size, width, height, use_count, is_favorite, is_pinned, is_sensitive, platform, note, \
         created_at, updated_at, NULL AS source_device_id, NULL AS source_device_name \
         FROM clipboard_items ORDER BY created_at ASC";

    let provenance_columns: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('clipboard_items') \
         WHERE name IN ('source_device_id', 'source_device_name')",
    )
    .fetch_one(backup)
    .await
    .context("failed to inspect backup item provenance columns")?;
    let query = if provenance_columns == 2 {
        SELECT_WITH_PROVENANCE
    } else {
        SELECT_LEGACY
    };
    let rows = sqlx::query_as::<_, BackupItemRow>(query)
        .fetch_all(backup)
        .await
        .context("failed to read backup items")?;

    let mut imported_items = 0;
    let mut skipped_items = 0;
    for row in rows {
        // An image row names its file in `content`; anything but `<hash>.png` could point
        // outside the image folder, and an unknown kind would not decode in the list, so such a
        // row is not imported at all. Not counted as skipped: the toast calls those duplicates.
        let importable = match row.kind.as_str() {
            "text" | "files" => true,
            "image" => crate::clipboard::is_hash_png_name(&row.content),
            _ => false,
        };
        if !importable {
            log::warn!(
                "backup item {} dropped: unknown kind or invalid image file name",
                row.id
            );
            continue;
        }
        let exists: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM clipboard_items WHERE kind = ? AND content_hash = ? LIMIT 1",
        )
        .bind(row.kind.as_str())
        .bind(row.content_hash.as_str())
        .fetch_optional(&mut **tx)
        .await
        .context("failed to check duplicate item")?;
        if exists.is_some() {
            skipped_items += 1;
            continue;
        }

        sqlx::query(
            "INSERT OR IGNORE INTO clipboard_items \
             (id, kind, sub_kind, group_id, source_app_id, content, content_hash, search_text, \
              summary, file_types, size, width, height, use_count, is_favorite, is_pinned, is_sensitive, platform, note, \
              created_at, updated_at, source_device_id, source_device_name) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(row.id)
        .bind(row.kind)
        .bind(row.sub_kind)
        .bind(row.group_id)
        .bind(row.source_app_id)
        .bind(row.content)
        .bind(row.content_hash)
        .bind(row.search_text)
        .bind(row.summary)
        .bind(row.file_types)
        .bind(row.size)
        .bind(row.width)
        .bind(row.height)
        .bind(row.use_count)
        .bind(row.is_favorite)
        .bind(row.is_pinned)
        .bind(row.is_sensitive)
        .bind(row.platform)
        .bind(row.note)
        .bind(row.created_at)
        .bind(row.updated_at)
        .bind(row.source_device_id)
        .bind(row.source_device_name)
        .execute(&mut **tx)
        .await
        .context("failed to import item")?;
        imported_items += 1;
    }

    Ok(MergeOutcome {
        imported_items,
        skipped_items,
    })
}

#[derive(sqlx::FromRow)]
pub(super) struct BackupItemRow {
    id: String,
    kind: String,
    sub_kind: Option<String>,
    group_id: Option<String>,
    source_app_id: Option<String>,
    content: String,
    content_hash: String,
    search_text: Option<String>,
    summary: Option<String>,
    file_types: Option<String>,
    size: Option<i64>,
    width: Option<i64>,
    height: Option<i64>,
    use_count: i64,
    is_favorite: bool,
    is_pinned: bool,
    is_sensitive: bool,
    platform: String,
    note: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    #[sqlx(try_from = "SourceDeviceId")]
    source_device_id: Option<String>,
    #[sqlx(try_from = "SourceDeviceName")]
    source_device_name: Option<String>,
}

/// Disables rules before the extracted database can become live. Older backups have no table.
async fn disable_imported_pinboard_rules(path: &Path) -> Result<()> {
    use sqlx::{ConnectOptions, Connection, SqliteConnection};

    // Write directly to the staged main file, which is the only file carried into the live DB.
    let options = SqliteConnectOptions::new()
        .filename(path)
        .journal_mode(SqliteJournalMode::Delete)
        .disable_statement_logging();
    let mut conn = SqliteConnection::connect_with(&options)
        .await
        .context("failed to open staged backup database")?;
    let rules_schema: Option<String> = sqlx::query_scalar(
        "SELECT type FROM sqlite_master WHERE name = 'automatic_pinboard_rules' COLLATE NOCASE",
    )
    .fetch_optional(&mut conn)
    .await
    .context("failed to inspect staged backup database")?;

    if let Some(schema_type) = rules_schema {
        if schema_type != "table" {
            return Err(anyhow!("invalid automatic pinboard rules table").into());
        }
        let has_triggers: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'trigger' \
             AND tbl_name = 'automatic_pinboard_rules' COLLATE NOCASE)",
        )
        .fetch_one(&mut conn)
        .await
        .context("failed to inspect staged automatic pinboard rule triggers")?;
        if has_triggers {
            return Err(anyhow!("invalid automatic pinboard rules table").into());
        }

        sqlx::query("UPDATE automatic_pinboard_rules SET enabled = 0 WHERE enabled = 1")
            .execute(&mut conn)
            .await
            .context("failed to disable imported automatic pinboard rules")?;
        let any_enabled: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM automatic_pinboard_rules WHERE enabled = 1)",
        )
        .fetch_one(&mut conn)
        .await
        .context("failed to verify disabled automatic pinboard rules")?;
        if any_enabled {
            return Err(anyhow!("staged backup contains enabled automatic pinboard rules").into());
        }
    }

    conn.close()
        .await
        .context("failed to close staged backup database")?;
    Ok(())
}

/// Replaces the current main database with the backup's and removes the old WAL / SHM sidecars.
pub(super) fn replace_live_database(app: &AppHandle, src: &Path) -> Result<()> {
    let dst = crate::db::db_path(app)?;
    copy_file_to(src, &dst)?;

    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", dst.display()));
        if sidecar.exists() {
            fs::remove_file(&sidecar).with_context(|| format!("failed to remove {sidecar:?}"))?;
        }
    }

    Ok(())
}

/// After an overwrite import, rebuilds the source-app memory cache from the new database.
pub(super) async fn refresh_apps_registry(app: &AppHandle) {
    let Some(registry) = app.try_state::<crate::clipboard::AppsRegistry>() else {
        return;
    };

    if let Err(err) = registry.load_from_db().await {
        log::warn!("refresh apps registry after backup overwrite failed: {err}");
    }
}

pub(super) fn copy_file_to(src: &Path, dst: &Path) -> Result<()> {
    let parent = dst
        .parent()
        .ok_or_else(|| anyhow!("target path has no parent"))?;
    fs::create_dir_all(parent).with_context(|| format!("failed to create {parent:?}"))?;
    fs::copy(src, dst).with_context(|| format!("failed to copy {src:?} to {dst:?}"))?;

    Ok(())
}

/// Copies files from `src` that do not exist yet under `dst`; returns how many were copied.
/// `symlink_metadata` does not follow links: an entry already there, even a dangling link, is
/// kept and never written through.
pub(super) fn copy_dir_missing(src: &Path, dst: &Path) -> Result<u64> {
    crate::core::fs::copy_dir_filtered(src, dst, &|relative| {
        fs::symlink_metadata(dst.join(relative)).is_err()
    })
}

/// Replaces `dst` with a copy of `src`.
pub(super) fn replace_dir(src: &Path, dst: &Path) -> Result<()> {
    if dst.exists() {
        fs::remove_dir_all(dst).with_context(|| format!("failed to remove {dst:?}"))?;
    }
    crate::core::fs::copy_dir(src, dst)?;

    Ok(())
}

pub(super) fn emit_clipboard_imported(app: &AppHandle) {
    crate::clipboard::emit_updated(app, crate::clipboard::ClipboardUpdated::imported(true));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init::MIGRATOR;
    use crate::db::models::Platform;
    use crate::db::pinboard_rules::{create_rule, list_rules, PinboardRuleInput, RuleItemType};
    use sqlx::migrate::Migrate;
    use sqlx::{Connection, SqliteConnection};

    async fn add_enabled_rule(pool: &SqlitePool, group: &str) {
        sqlx::query(
            "INSERT INTO clipboard_groups (id, name, icon, is_hidden, sort_order, created_at, updated_at) \
             VALUES (?, ?, '', 0, 0, ?, ?)",
        )
        .bind(group)
        .bind(group)
        .bind(Utc::now())
        .bind(Utc::now())
        .execute(pool)
        .await
        .unwrap();
        create_rule(
            pool,
            PinboardRuleInput {
                platform: Platform::Macos,
                app_key: "org.example.Browser".into(),
                item_type: RuleItemType::Link,
                group_id: group.into(),
                enabled: Some(true),
            },
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn archive_keeps_history_provenance_on_merge_and_overwrite() {
        use crate::db::items::{find_item_by_id, insert_item};
        use crate::db::models::ClipboardItem;
        use crate::db::test_support::memory_pool;

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let sources = BackupSourcePaths {
            db_path: root.join("clipboard.db"),
            resources_dir: root.join("resources"),
            settings_path: root.join("settings.json"),
        };
        fs::create_dir(&sources.resources_dir).unwrap();
        fs::write(&sources.settings_path, b"{}").unwrap();
        let live = SqlitePoolOptions::new()
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(&sources.db_path)
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Wal),
            )
            .await
            .unwrap();
        MIGRATOR.run(&live).await.unwrap();
        let item = ClipboardItem {
            source_device_id: Some("ab".repeat(32)),
            source_device_name: Some("Original display name".into()),
            ..ClipboardItem::fixture("received-item")
        };
        insert_item(&live, &item).await.unwrap();
        let invalid = ClipboardItem {
            source_device_id: Some("invalid-id".into()),
            source_device_name: Some("Invalid\nname".into()),
            ..ClipboardItem::fixture("invalid-provenance")
        };
        insert_item(&live, &invalid).await.unwrap();
        let malformed = ClipboardItem::fixture("malformed-provenance");
        insert_item(&live, &malformed).await.unwrap();
        sqlx::query(
            "UPDATE clipboard_items SET source_device_id = x'00', source_device_name = CAST(x'ff' AS TEXT) \
             WHERE id = ?",
        )
        .bind(&malformed.id)
        .execute(&live)
        .await
        .unwrap();

        let payload = root.join("payload.zip");
        let target = root.join("history.plicobak");
        let manifest = BackupManifest {
            format_version: FORMAT_VERSION,
            app_name: "Plico".into(),
            app_version: "0.0.0".into(),
            exported_at: Utc::now(),
            platform: "macos".into(),
            encryption: ManifestEncryption::None,
            item_count: 3,
            text_count: 3,
            image_count: 0,
            files_count: 0,
            resource_bytes: 0,
        };
        checkpoint_database(&live).await.unwrap();
        write_payload_zip(&sources, &payload, &manifest, &target).unwrap();
        write_container(&target, &payload, BackupExportMode::Plain, None).unwrap();
        live.close().await;
        let extracted = extract_payload_zip(read_backup_payload(&target, None).unwrap()).unwrap();
        validate_extracted_payload(extracted.path()).unwrap();
        let staged = extracted.path().join(DB_ARCHIVE_DIR).join(DB_FILENAME);

        let archive = open_backup_db(&staged).await.unwrap();
        let merged = memory_pool().await;
        let outcome = merge_history(&merged, &archive).await.unwrap();
        assert_eq!(outcome.imported_items, 3);
        archive.close().await;
        for id in [&invalid.id, &malformed.id] {
            let invalid_fields: (Option<String>, Option<String>) = sqlx::query_as(
                "SELECT source_device_id, source_device_name FROM clipboard_items WHERE id = ?",
            )
            .bind(id)
            .fetch_one(&merged)
            .await
            .unwrap();
            assert_eq!(invalid_fields, (None, None));
        }

        disable_imported_pinboard_rules(&staged).await.unwrap();
        let restored_path = root.join("restored.db");
        fs::copy(staged, &restored_path).unwrap();
        let restored = SqlitePoolOptions::new()
            .connect_with(SqliteConnectOptions::new().filename(restored_path))
            .await
            .unwrap();
        MIGRATOR.run(&restored).await.unwrap();

        for pool in [merged, restored] {
            let imported = find_item_by_id(&pool, &item.id).await.unwrap().unwrap();
            assert_eq!(imported.source_device_id, item.source_device_id);
            assert_eq!(imported.source_device_name, item.source_device_name);
            for id in [&invalid.id, &malformed.id] {
                let sanitized = find_item_by_id(&pool, id).await.unwrap().unwrap();
                assert!(sanitized.source_device_id.is_none());
                assert!(sanitized.source_device_name.is_none());
            }
            pool.close().await;
        }
    }

    #[tokio::test]
    async fn merge_preserves_local_rules_and_ignores_imported_rules() {
        let current = crate::db::test_support::memory_pool().await;
        let backup = crate::db::test_support::memory_pool().await;
        add_enabled_rule(&current, "local").await;
        add_enabled_rule(&backup, "imported").await;

        merge_history(&current, &backup).await.unwrap();

        let rules = list_rules(&current).await.unwrap();
        assert_eq!(rules.len(), 1);
        assert!(rules[0].enabled);
        assert_eq!(rules[0].group_id, "local");
        assert_eq!(
            crate::db::groups::list_groups(&current)
                .await
                .unwrap()
                .len(),
            2
        );
    }

    #[tokio::test]
    async fn overwrite_prepares_a_main_file_with_every_rule_disabled() {
        let dir = tempfile::tempdir().unwrap();
        let stage = dir.path().join("extracted.db");
        let options = SqliteConnectOptions::new()
            .filename(&stage)
            .journal_mode(SqliteJournalMode::Wal)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        add_enabled_rule(&pool, "work").await;
        pool.close().await;

        disable_imported_pinboard_rules(&stage).await.unwrap();

        let restored = dir.path().join("restored.db");
        fs::copy(stage, &restored).unwrap();
        let restored = SqlitePoolOptions::new()
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(&restored)
                    .journal_mode(SqliteJournalMode::Wal),
            )
            .await
            .unwrap();
        let rules = list_rules(&restored).await.unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].group_id, "work");
        assert!(!rules[0].enabled);
        restored.close().await;
    }

    #[tokio::test]
    async fn overwrite_rejects_unexpected_triggers_on_rules_before_updating() {
        let dir = tempfile::tempdir().unwrap();
        let stage = dir.path().join("extracted.db");
        let options = SqliteConnectOptions::new()
            .filename(&stage)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .connect_with(options.clone())
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        add_enabled_rule(&pool, "work").await;
        sqlx::query(
            "CREATE TRIGGER unexpected_rule_trigger AFTER UPDATE ON automatic_pinboard_rules \
                     BEGIN SELECT 1; END",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool.close().await;

        assert!(disable_imported_pinboard_rules(&stage).await.is_err());
        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await
            .unwrap();
        assert!(list_rules(&pool).await.unwrap()[0].enabled);
        pool.close().await;
    }

    #[tokio::test]
    async fn older_backup_stays_readable_and_gains_an_empty_rules_table() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.db");
        let options = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let mut conn = SqliteConnection::connect_with(&options).await.unwrap();
        conn.ensure_migrations_table("_sqlx_migrations")
            .await
            .unwrap();
        for migration in MIGRATOR.iter().filter(|migration| migration.version < 9) {
            conn.apply("_sqlx_migrations", migration).await.unwrap();
        }
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO clipboard_items (id, kind, content, content_hash, platform, created_at, updated_at) \
             VALUES ('legacy-text', 'text', 'example', 'example-hash', 'macos', ?, ?)",
        )
        .bind(now)
        .bind(now)
        .execute(&mut conn)
        .await
        .unwrap();
        conn.close().await.unwrap();

        disable_imported_pinboard_rules(&path).await.unwrap();

        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        assert!(list_rules(&pool).await.unwrap().is_empty());
        let item = crate::db::items::find_item_by_id(&pool, "legacy-text")
            .await
            .unwrap()
            .unwrap();
        assert!(item.source_device_id.is_none());
        assert!(item.source_device_name.is_none());
        pool.close().await;
    }
}
