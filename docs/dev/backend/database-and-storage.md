# Database and Storage

## SQLite Access

The app owns one active SQLite pool through `DatabaseState`. Commands call
`db.pool().await` to clone the current pool. This indirection matters because
backup overwrite import and storage directory switching can close and replace
the active pool atomically.

Reference files:
- `src-tauri/src/db/init.rs`
- `src-tauri/src/db/state.rs`
- `src-tauri/src/storage/` (usage, `relocate.rs` data folder move, `cache_clean.rs`)
- `src-tauri/src/backup/` (`mod.rs` entry points, `container.rs` file format, `merge.rs` import)

Do not create a fresh pool in normal commands. Repository functions accept
`&SqlitePool` and return `crate::core::Result<T>`.

## Migrations and Models

Migrations live in `src-tauri/migrations/`:

- `0001_init.sql`: `clipboard_groups`, `clipboard_apps`, `clipboard_items`,
  `file_type_icons`, and the `clipboard_items_fts` FTS5 table with its triggers.
- `0002_group_color.sql`: `clipboard_groups.color`.
- `0003_item_groups.sql`: `clipboard_item_groups` (an item in several pinboards).
- `0004_link_previews.sql`: `link_previews`.
- `0005_list_order_index.sql`: the list order index; the FTS update trigger fires
  only when `search_text` or `note` change.
- `0006_ocr_text.sql`: `clipboard_items.ocr_text` / `ocr_status` and the pending
  OCR index.
- `0008_copy_order_index.sql`: copy-time ordering for the temporary history view.

The app has shipped a stable release line, so schema changes must be expressed
as new migrations with an explicit upgrade path. When changing schema, update all
of these together:

- SQL migrations.
- `src-tauri/src/db/models.rs`.
- Repository `SELECT`, `INSERT`, `UPDATE`, `bind`, and `query_as` calls.
- TypeScript mirrors in `src/types/`.
- Tests that construct model literals.

`sqlx::query` and `query_as` are the local style. Avoid `query!` macros because
this project does not maintain offline sqlx metadata.

## Erasing Deleted Content

Deleted content must not stay readable in `clipboard.db`, its WAL or a backup (`db/erase.rs`):

- every connection to the live database uses `db::init::connect_options` (`secure_delete = ON`);
- the FTS5 `secure-delete` option is on. It is far too slow for many rows: a bulk delete runs
  between `erase::begin_bulk` and `erase::finish_bulk` in one transaction;
- call `erase::truncate_wal` once a deletion is final;
- `erase::clean_residue` cleans a database from before this once (`PRAGMA user_version`), in the
  background at startup, before a backup export and after an overwrite import.

## Timestamp Semantics

All tables have `created_at` and `updated_at` as `TEXT NOT NULL`.

For `clipboard_items`, `updated_at` means the content was reused or deduped.
Do not update it for metadata-only edits:

- `toggle_item_favorite` and `toggle_item_pinned` return state without changing
  `updated_at`.
- `update_item_note` and `update_item_group` preserve recent-use ordering.
- `increment_item_use_count` is the path that refreshes `updated_at`.

This distinction feeds the default `updatedAtDesc` sort used by the clipboard
list.

## Search and Pagination

List search is owned by `db::items::query_items_page`:

- Keywords with 3 or more characters use FTS5 trigram search.
- Keywords with 1 or 2 characters use escaped `LIKE` across `search_text` and
  `note`.
- UI tab filters are represented by `ClipboardGroupFilter` and override explicit
  `kind`/`favorite` fields.
- Ordinary views order pinned items first. The temporary copy-order view orders
  by creation time and ID and keeps pins at their chronological positions.
- The query returns `(items, total)`, and commands return `hasMore` as
  `offset + list.len() < total`.

React should not approximate `hasMore` with page size or reimplement short-keyword
search.

The date chip (`ClipboardItemQuery.date_filter`) filters `created_at` with bounds from
`date_bounds`: local calendar days of `Local::now()` at query time, each local midnight resolved
on its own (DST-safe). The bounds are bound as `DateTime<Utc>`, so sqlx writes the same RFC 3339
`+00:00` text every writer stores and the TEXT comparison orders by time. Keep every
`created_at` writer on `DateTime<Utc>` binds; a value in another shape (e.g. SQLite `datetime()`)
would compare wrongly.

## Repository Tests

Use `db::test_support::memory_pool()` for repository tests. It creates a
single-connection in-memory SQLite pool, enables foreign keys, and runs the real
migrations. This catches contracts such as `clipboard_groups` deletion setting
`clipboard_items.group_id` to `NULL`.

Examples:
- `src-tauri/src/db/items/` (`tests.rs` next to each part; `ClipboardItem::fixture` builds
  test rows)
- `src-tauri/src/db/groups.rs`
- `src-tauri/src/db/apps.rs`

## Resource Paths

`core::paths` is the single entry for persistent roots:

- `app_data_dir` resolves the environment-specific data root.
- `db_dir`, `resources_dir`, `config_dir`, and `state_dir` derive semantic
  subdirectories.
- Dev and release data are separated by `dev/` and `prod/`.
- A bootstrap `storage.json` can point at a custom data root with an
  `.ecopaste-storage.json` identity file. The identity filename and the legacy
  container name `EcoPasteData` are published data: keep accepting them (new
  custom roots are created under `PlicoData`).
- The bundle identifier (`app.plico`, `core::APP_IDENTIFIER`, checked against the
  Tauri configs by a test) decides `app_local_data_dir`. Changing it moves every
  user's data; it needs a migration like `core::legacy_migration`, which copies
  `com.ayangweb.eco-paste/<env>` once, before setup resolves any path: staging
  folder + rename, database through `VACUUM INTO` (opened `immutable` when no WAL
  exists so the old folder gets no new files), old folder never written.

The `asset:` protocol only serves the resources dir (`core::paths::allow_asset_scope`). A file the
user copied that a card shows as its image preview is allowed one file at a time, when the card is
built (`clipboard::view::allow_file_image_preview`). Never widen the scope to a whole directory
outside the data root.

Do not resolve `app_local_data_dir` independently in feature modules. Leaf file
names remain owned by the modules that write them, such as `settings.json`,
`clipboard.db`, and image/icon stores.

External image editors work on copies in `<app_data_dir>/edits`, outside the asset scope.
Copies are removed when the edit session ends or their source card is deleted. Startup and hourly
maintenance sweep abandoned copies older than 24 hours. Backups and storage moves omit these
copies.
The Windows uninstaller's option to delete application data includes the default data root.
Removing a custom root separately also removes its `edits` directory.

## Storage Switching and Backups

`storage/relocate.rs` can move the data root while the app is running. It pauses
the clipboard watcher, copies known content directories, replaces the database
pool through `DatabaseState::close_and_replace`, rebases settings and resource
stores, emits `settings://updated`, and emits a clipboard import refresh. Folder copies and
walks run on `spawn_blocking`; `commands/storage.rs` only forwards.

`backup/` exports `.plicobak` packages (and still imports `.ecopastebak`) in two modes:

- Plain mode: ZIP payload.
- Encrypted mode: the `ECOPASTEBAK1` container inherited from EcoPaste, with Argon2id and
  XChaCha20Poly1305.

The backup receive flow uses a pending slot when the preference window has been
destroyed, mirroring the preference-highlight pending-slot pattern in
`window/mod.rs`. Do not emit directly to a possibly rebuilding preference
window.
