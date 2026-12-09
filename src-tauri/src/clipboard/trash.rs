//! Undo buffer for deleted clipboard items (Paste-style "undo delete").
//!
//! A deleted row is kept in memory for [`UNDO_WINDOW`]; its image file (if any) is only removed
//! from disk when the window expires, so a restore brings back the full item. The buffer is
//! intentionally in-memory: on a normal exit [`finalize_pending`] commits pending deletions. After a
//! crash or kill inside the window, the image file of a deleted item stays on disk as an orphan.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::Context;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};

use super::storage::ImageStore;
use super::watcher::CLIPBOARD_UPDATED_EVENT;
use crate::core::sync::LockExt;
use crate::core::{AppError, Result};
use crate::db::items::{
    delete_item, find_item_by_content_hash, find_item_by_id, insert_item, toggle_item_favorite,
    toggle_item_pinned, update_item_note,
};
use crate::db::models::{ClipboardItem, ClipboardKind, ClipboardSubKind};
use crate::db::DatabaseState;
use crate::settings::{Content, SettingsStore};

/// How long a deleted item can be restored.
pub const UNDO_WINDOW: Duration = Duration::from_secs(10);

/// Most recent deletions first out; bounded so a burst of deletes cannot grow memory forever.
const MAX_ENTRIES: usize = 20;

struct Entry {
    token: u64,
    item: ClipboardItem,
}

/// Shared (Tauri `State`) buffer of recently deleted items.
#[derive(Default)]
pub struct DeletedItems {
    entries: Mutex<Vec<Entry>>,
    next_token: AtomicU64,
}

impl DeletedItems {
    /// Stores a deleted item and returns the token used to expire it. When the buffer is full the
    /// oldest entry is evicted and returned so the caller can finalise it (remove its files).
    pub fn push(&self, item: ClipboardItem) -> (u64, Option<ClipboardItem>) {
        let token = self.next_token.fetch_add(1, Ordering::Relaxed);
        let mut entries = self.lock();
        let evicted = (entries.len() >= MAX_ENTRIES).then(|| entries.remove(0).item);
        entries.push(Entry { token, item });

        (token, evicted)
    }

    /// Takes the most recently deleted item (undo).
    pub fn take_last(&self) -> Option<ClipboardItem> {
        self.lock().pop().map(|entry| entry.item)
    }

    /// Takes the entry with `token` if it is still pending (expiry path).
    pub fn take(&self, token: u64) -> Option<ClipboardItem> {
        let mut entries = self.lock();
        let index = entries.iter().position(|entry| entry.token == token)?;

        Some(entries.remove(index).item)
    }

    /// Empties the buffer and returns every pending item (shutdown path).
    pub fn drain(&self) -> Vec<ClipboardItem> {
        self.lock().drain(..).map(|entry| entry.item).collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        // A poisoned lock only means another thread panicked mid-push/pop; the Vec is still valid.
        self.entries.lock_or_recover()
    }
}

/// Deletes an item but keeps it restorable for [`UNDO_WINDOW`]; the image file (if any) is removed
/// only when the window expires and no other item still uses it.
/// `in_favorite_view` is whether the delete comes from the Favorites view, for the
/// "favorites only in Favorites" rule. A protected item is refused with a user-readable error.
pub async fn delete_with_undo(
    app: &AppHandle,
    db: &DatabaseState,
    id: &str,
    in_favorite_view: bool,
) -> Result<()> {
    let _history = super::image_edit::lock_history(app).await;
    let pool = db.pool().await;
    let item = find_item_by_id(&pool, id).await?;
    if let Some(item) = &item {
        let content = app.state::<SettingsStore>().snapshot().clipboard.content;
        if !is_deletable(item, &content, in_favorite_view) {
            return Err(AppError::Clipboard(
                crate::i18n::text(crate::i18n::commands::Key::DeleteProtected).to_owned(),
            ));
        }
    }
    let removed_image = delete_item(&pool, id).await?;
    let Some(item) = item else {
        if let Some(file_name) = removed_image {
            remove_image_file(app, &file_name);
        }
        return Ok(());
    };

    if item.kind == ClipboardKind::Image {
        super::image_edit::invalidate_deleted(app, id).await;
    }
    let trash = app.state::<DeletedItems>();
    let (token, evicted) = trash.push(item);
    if let Some(evicted) = evicted {
        finalize(app, &pool, &evicted).await;
    }

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(UNDO_WINDOW).await;
        let expired = app.state::<DeletedItems>().take(token);
        if let Some(expired) = expired {
            let _history = super::image_edit::lock_history(&app).await;
            let pool = app.state::<DatabaseState>().pool().await;
            finalize(&app, &pool, &expired).await;
        }
    });

    Ok(())
}

/// Whether the delete-protection settings allow deleting `item`: pinned items and favorites each
/// follow their own switch, and favorites may be limited to the Favorites view. The shelf hides
/// the delete action with the same rule; this check is the one that decides.
pub(crate) fn is_deletable(
    item: &ClipboardItem,
    content: &Content,
    in_favorite_view: bool,
) -> bool {
    if item.is_pinned && !content.delete_pinned_items {
        return false;
    }
    if !item.is_favorite {
        return true;
    }
    if !content.delete_favorite_items {
        return false;
    }

    !content.delete_favorite_items_only_in_favorite_group || in_favorite_view
}

/// Commits every pending deletion (removes their image files and link previews). Called once on
/// app exit so a quit inside the undo window does not leave deleted data on disk.
pub async fn finalize_pending(app: &AppHandle) {
    // Not managed when setup stopped early (failed data migration): nothing is pending then.
    let (Some(trash), Some(database)) = (
        app.try_state::<DeletedItems>(),
        app.try_state::<DatabaseState>(),
    ) else {
        return;
    };

    let pending = trash.drain();
    if pending.is_empty() {
        return;
    }

    let pool = database.pool().await;
    for item in &pending {
        finalize(app, &pool, item).await;
    }
}

/// Restores the most recently deleted item. Returns the id now shown for it, or `None` when
/// nothing is restorable. If the same content was copied again meanwhile, that copy is kept.
pub async fn restore_last(app: &AppHandle, pool: &SqlitePool) -> Result<Option<String>> {
    let Some(mut item) = app.state::<DeletedItems>().take_last() else {
        return Ok(None);
    };

    let group_ids: Vec<String> = item
        .group_ids
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();

    let restored_id = match find_item_by_content_hash(pool, &item.content_hash).await? {
        Some(existing) => {
            merge_into_existing(pool, &existing, &item, &group_ids).await?;
            existing.id
        }
        None => {
            // The pinboard or source app may have been deleted meanwhile; drop dangling references.
            if let Some(source_app_id) = &item.source_app_id {
                if !app_exists(pool, source_app_id).await? {
                    item.source_app_id = None;
                }
            }
            if let Some(legacy_group_id) = &item.group_id {
                if !group_exists(pool, legacy_group_id).await? {
                    item.group_id = None;
                }
            }

            insert_item(pool, &item).await?;
            // Memberships were removed by the cascade on delete; bring back those still valid.
            crate::db::groups::add_item_groups(pool, &item.id, &group_ids).await?;
            item.id
        }
    };

    if let Err(err) = app.emit(
        CLIPBOARD_UPDATED_EVENT,
        serde_json::json!({ "restored": restored_id }),
    ) {
        log::warn!("emit {CLIPBOARD_UPDATED_EVENT} after restore failed: {err}");
    }

    Ok(Some(restored_id))
}

async fn app_exists(pool: &SqlitePool, id: &str) -> Result<bool> {
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM clipboard_apps WHERE id = ?)")
            .bind(id)
            .fetch_one(pool)
            .await
            .context("failed to check source app")?;

    Ok(exists)
}

async fn group_exists(pool: &SqlitePool, id: &str) -> Result<bool> {
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM clipboard_groups WHERE id = ?)")
            .bind(id)
            .fetch_one(pool)
            .await
            .context("failed to check pinboard")?;

    Ok(exists)
}

/// The same content was copied again during the undo window: keep that copy and carry over what
/// the deleted item had (pinboards, favorite, pin, note) so nothing is lost.
async fn merge_into_existing(
    pool: &SqlitePool,
    existing: &ClipboardItem,
    deleted: &ClipboardItem,
    group_ids: &[String],
) -> Result<()> {
    crate::db::groups::add_item_groups(pool, &existing.id, group_ids).await?;

    if deleted.is_favorite && !existing.is_favorite {
        toggle_item_favorite(pool, &existing.id).await?;
    }
    if deleted.is_pinned && !existing.is_pinned {
        toggle_item_pinned(pool, &existing.id).await?;
    }
    if existing.note.is_none() && deleted.note.is_some() {
        update_item_note(pool, &existing.id, deleted.note.as_deref()).await?;
    }

    Ok(())
}

/// Commits a deletion: removes the image file (or a files item's image thumbnail) unless another
/// item now uses the same content, and a link's preview unless another item still has the link.
async fn finalize(app: &AppHandle, pool: &SqlitePool, item: &ClipboardItem) {
    if item.sub_kind == Some(ClipboardSubKind::Url) {
        super::link_preview::forget(app, pool, &item.content).await;
        return;
    }
    let file_thumbnail = (item.kind == ClipboardKind::Files)
        .then(|| super::file_thumbnail::single_path(&item.content))
        .flatten()
        .filter(|path| super::file_thumbnail::may_have_thumbnail(path));
    match item.kind {
        ClipboardKind::Text => return,
        ClipboardKind::Files if file_thumbnail.is_none() => return,
        _ => {}
    }

    if item.kind == ClipboardKind::Image {
        match find_item_by_id(pool, &item.id).await {
            Ok(None) => super::image_edit::clear_copies(app, [item.id.clone()].into()).await,
            Ok(Some(_)) => {}
            Err(_) => log::warn!("image edit: could not check for a restored card before cleanup"),
        }
    }

    match find_item_by_content_hash(pool, &item.content_hash).await {
        Ok(Some(_)) => {}
        Ok(None) => match file_thumbnail {
            Some(path) => remove_file_thumbnail(app, &item.id, path),
            None => remove_image_file(app, &item.content),
        },
        Err(err) => log::warn!("check content reuse before delete failed: {err}"),
    }
}

/// Removes the thumbnails of a deleted files item's image file; reads only Plico's folder.
fn remove_file_thumbnail(app: &AppHandle, id: &str, path: &str) {
    if let Err(err) = super::file_thumbnail::remove(&app.state::<ImageStore>(), path) {
        log::warn!("remove file thumbnail of deleted item {id} failed: {err}");
    }
}

fn remove_image_file(app: &AppHandle, file_name: &str) {
    if let Err(err) = app.state::<ImageStore>().remove(file_name) {
        log::warn!("remove deleted image {file_name} failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::{ClipboardKind, Platform};

    fn item(id: &str) -> ClipboardItem {
        let ts = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
        ClipboardItem {
            id: id.to_owned(),
            kind: ClipboardKind::Text,
            sub_kind: None,
            group_id: None,
            source_app_id: None,
            content: id.to_owned(),
            content_hash: id.to_owned(),
            search_text: None,
            summary: None,
            file_types: None,
            size: None,
            width: None,
            height: None,
            use_count: 1,
            is_favorite: false,
            is_pinned: false,
            is_sensitive: false,
            platform: Platform::Windows,
            note: None,
            created_at: ts,
            updated_at: ts,
            source_app_name: None,
            group_ids: None,
            source_app_icon_file: None,
            source_app_icon_path: None,
            image_thumbnail_path: None,
            file_entries: None,
            files_preview_kind: None,
            available_actions: Vec::new(),
            color_preview: None,
            display_created_at: String::new(),
            link_preview: None,
            ocr_text: None,
            ocr_status: None,
            has_ocr_text: false,
            code_language: None,
            code_language_name: None,
            code_lines: None,
        }
    }

    fn rules(favorites: bool, pinned: bool, favorites_only_in_view: bool) -> Content {
        Content {
            delete_favorite_items: favorites,
            delete_pinned_items: pinned,
            delete_favorite_items_only_in_favorite_group: favorites_only_in_view,
            ..Content::default()
        }
    }

    fn flagged(is_favorite: bool, is_pinned: bool) -> ClipboardItem {
        ClipboardItem {
            is_favorite,
            is_pinned,
            ..item("x")
        }
    }

    #[test]
    fn ordinary_items_are_always_deletable() {
        assert!(is_deletable(
            &flagged(false, false),
            &rules(false, false, true),
            false
        ));
    }

    #[test]
    fn pinned_items_follow_their_switch() {
        assert!(!is_deletable(
            &flagged(false, true),
            &rules(true, false, false),
            true
        ));
        assert!(is_deletable(
            &flagged(false, true),
            &rules(false, true, true),
            false
        ));
    }

    #[test]
    fn favorites_follow_their_switch_and_the_view_rule() {
        let favorite = flagged(true, false);
        assert!(!is_deletable(&favorite, &rules(false, true, false), true));
        assert!(is_deletable(&favorite, &rules(true, false, false), false));
        assert!(!is_deletable(&favorite, &rules(true, false, true), false));
        assert!(is_deletable(&favorite, &rules(true, false, true), true));
    }

    #[test]
    fn a_pinned_favorite_needs_both_switches() {
        let item = flagged(true, true);
        assert!(!is_deletable(&item, &rules(true, false, false), true));
        assert!(!is_deletable(&item, &rules(false, true, false), true));
        assert!(is_deletable(&item, &rules(true, true, false), false));
    }

    #[test]
    fn undo_returns_most_recent_first() {
        let trash = DeletedItems::default();
        trash.push(item("a"));
        trash.push(item("b"));

        assert_eq!(trash.take_last().unwrap().id, "b");
        assert_eq!(trash.take_last().unwrap().id, "a");
        assert!(trash.take_last().is_none());
    }

    #[test]
    fn expired_token_is_removed_once() {
        let trash = DeletedItems::default();
        let (token, _) = trash.push(item("a"));

        assert_eq!(trash.take(token).unwrap().id, "a");
        assert!(trash.take(token).is_none());
        assert!(trash.take_last().is_none());
    }

    #[test]
    fn drain_empties_the_buffer() {
        let trash = DeletedItems::default();
        trash.push(item("a"));
        trash.push(item("b"));

        let drained = trash.drain();

        assert_eq!(drained.len(), 2);
        assert!(trash.take_last().is_none());
    }

    #[test]
    fn evicts_oldest_when_full() {
        let trash = DeletedItems::default();
        for index in 0..MAX_ENTRIES {
            trash.push(item(&index.to_string()));
        }

        let (_, evicted) = trash.push(item("new"));

        assert_eq!(evicted.unwrap().id, "0");
    }
}
