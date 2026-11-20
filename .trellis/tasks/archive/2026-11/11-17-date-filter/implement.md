# Implement: date filter chip

Run on the Mac. Follow AGENTS.md and the `zio` closing steps. Open the PR as **draft** while
iterating, `gh pr ready` once at the end (CI minutes are billed; the Actions may still be blocked
by billing — then say so, do not debug it).

## Steps

1. **Rust** (`cs-rust-backend`)
   - `db/models.rs`: `ClipboardDateFilter`, `ClipboardItemQuery.date_filter`.
   - `db/items.rs`: `date_bounds` (pure, generic over `TimeZone`), filter in the shared builder.
   - Tests: wire names; bounds for each period with `FixedOffset` and with a DST day
     (`chrono-tz` is not a dependency: build the DST case with two `FixedOffset`s around the
     switch, or test the local-date arithmetic separately); stored-format comparison; a query
     test with items at today / yesterday / −5 d / −20 d combined with a type filter and an
     `app:` token; count = page length.
   - Gate: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`.
2. **Frontend** (`cs-frontend`, `cs-i18n`)
   - Types + option constants; `clipboardViewState.dateFilter`; `List/index.tsx` query;
     `FilterChips.tsx` group + chip + `removeLastFilterChip` order; `ListEmpty.tsx`.
   - Read how type / app chips are reset on hide / open and do the same.
   - Texts in it-IT / en-US / zh-CN; Vitest for `removeLastFilterChip`.
   - Gate: `pnpm exec biome check src`, `pnpm tsc`, `pnpm test`,
     `node scripts/qa/check-i18n.mjs`.
3. **Verify** (`cs-verify`): `df -h /` before; back up
   `src-tauri/target/release/bundle/macos/Plico.app` (the user's running build) to `/tmp`;
   `scripts/build-mac-app.sh`; throwaway data copy (memory `plico-throwaway-data-copy`: copy
   `~/Library/Application Support/app.plico` under a fake HOME, rewrite `prod/storage.json`
   `dataDir`, launch with `open -n --env HOME=…`, check `lsof`); seed items with `created_at`
   today / yesterday / −5 d / −20 d directly in the copy's DB while that instance is stopped;
   check AC1–AC5 in the app (computer use: Preferences / menus with `app_*`, the shelf needs
   full-screen control — ask first). Then quit the test instance by PID, restore the backed-up
   bundle, delete the `/tmp` copy, `df -h /` after.
4. **Review** (`cs-review` + `cs-rust-reviewer`, `cs-react-reviewer` in parallel); fix findings.
5. **Docs**: ROADMAP "Next" item 4, PASTE-PARITY row "Filter by date" (🟡 macOS / ✅ after the PC),
   this task's prd.md checks; spec note in `.trellis/spec/backend/database-and-storage.md` if the
   bounds format is a new contract.
6. Commit (Conventional Commits), push, PR draft → ready; merge only with the user's yes.

## Rollback points

- After step 1 (Rust only, field unused by the frontend): safe alone.
- Step 2 depends on step 1's wire names.

## Risky spots

- Time-zone / DST arithmetic (`date_bounds`).
- String comparison of timestamps: only valid while every writer uses the same RFC 3339 shape.
