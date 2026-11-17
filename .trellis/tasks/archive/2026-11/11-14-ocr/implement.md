# Implement — OCR

1. Migration `0006_ocr_text.sql`; model fields; `SELECT_ITEM` / `LIST_SELECT_ITEM`; repo
   functions `next_ocr_candidate`, `store_ocr_result`; tests (migration columns, search finds
   OCR text by FTS and LIKE, `updated_at` unchanged, files compose names + text).
2. Settings `clipboard.ocr.enabled` (Rust + TS types + defaults).
3. `clipboard/ocr/` worker + macOS engine + Windows engine; wake from `persist_and_notify`;
   concealed → sensitive in the watcher.
4. `CopyText` action (view, menu, i18n Rust), command `copy_clipboard_item_text`, registered.
5. Frontend: types, command, event patch, menu handler, Preferences switch, locales.
6. Gates: `pnpm lint`, `pnpm exec tsc --noEmit`, `pnpm test`, `node scripts/qa/check-i18n.mjs`,
   `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`.
7. Release build in the worktree, throwaway data copy, check by hand + CPU/RAM during backfill;
   user tries it.
8. Reviews: cs-rust-reviewer, cs-react-reviewer, cs-security-auditor; fix.
9. Docs: PASTE-PARITY row, ROADMAP section + Windows PC checks. Rebase on main, PR.

Rollback: revert the commits before release. Once 0006 has run on a data folder, an older build
refuses to start on it (`sqlx` reports the applied migration it does not know), like after any
migration: going back needs a build that keeps 0006.
