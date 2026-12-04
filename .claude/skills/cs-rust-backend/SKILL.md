---
name: cs-rust-backend
description: Implements and changes Plico's Rust / Tauri 2 backend — clipboard watcher and capture, SQLite (sqlx) storage and migrations, Tauri commands and events, windows/positioning, Windows keyboard hook, paste keystrokes, settings, i18n on the Rust side. Use for any work under src-tauri/, for new commands or settings, schema changes, or platform (Windows/macOS) integration.
---

# Plico Rust / Tauri backend

Adapted from affaan-m/ecc `rust-patterns` / `rust-reviewer` (MIT, see `THIRD_PARTY.md` at the repository root), specialised for this repo.

`AGENTS.md` (Rust rules) is already in context. Read the `docs/dev/backend/` page for the area you
touch: `clipboard-pipeline.md`, `database-and-storage.md`, `commands-and-events.md` or
`settings-window-platform.md`.

## Map

| Concern | Where |
|---|---|
| Clipboard watch → read → build item → dedupe → emit | `clipboard/watcher.rs`, `read.rs` (incl. `is_concealed`), `ingest.rs`, `guard.rs` |
| Write back + simulated paste | `clipboard/write.rs`, `keystroke/` (Windows: Shift+Insert via `SendInput`) |
| DB | `db/` (pool has `max_connections(1)`), `migrations/NNNN_*.sql` |
| Commands (thin) | `commands/*.rs`, registered in `lib.rs` `generate_handler!` |
| Shelf window | `window/position.rs` (`apply_bottom`), `window/windows.rs` (`apply_shelf_backdrop`, focusable=false), `window/preview.rs` |
| Windows keyboard hook | `keyboard/windows.rs` (nav keys, type-to-search, `SEARCH_TYPING`) |
| Settings | `settings/model.rs` (+ `src/types/settings.ts`) |
| User-visible Rust strings | `i18n/{it_it,en_us,zh_cn}/` |

## Rules

- **Schema**: new migration file per change; update every SELECT/INSERT/UPDATE/bind and test struct literal; handle old backups in `backup/merge.rs`. sqlx 0.9 rejects dynamic SQL strings — choose between static `&'static str` queries instead of `format!`.
- **Settings**: add field + `Default` (struct has `#[serde(default)]` so old files keep working) + TS type + preference schema + i18n.
- **Commands**: validate input, call a lower module, return `Result<T, AppError>` with a user-readable message; emit `domain://action` events; keep literals in Rust constants + `src/constants/`.
- **Hook code** (`WH_KEYBOARD_LL`): keep it fast and allocation-light, never block or touch the DB; pair consumed keydown/keyup; Windows silently removes slow hooks.
- **Threads**: the watcher runs on its own thread and owns platform clipboard handles; only `Send` data crosses into the async runtime. No `std::thread::sleep` / blocking IO inside async commands.
- **Errors**: no `unwrap()`/`expect()` on runtime paths; `anyhow::Context` for internal propagation; log with `log::warn!/error!` and keep going when a single clipboard event fails.
- **Platforms**: Windows code behind `#[cfg(target_os = "windows")]`, matching macOS behavior (or an explicit TODO) — the product must keep building on macOS.
- **Paste invariants**: never focus the shelf; hide (or resign key on macOS) before simulating paste; respect `WritebackGuard` so our own writes are not recorded.

## Done means

`cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test --lib` green, a unit test for new pure logic (placement math, parsing, normalisation), and the behavior checked in the running app via `cs-verify`.
