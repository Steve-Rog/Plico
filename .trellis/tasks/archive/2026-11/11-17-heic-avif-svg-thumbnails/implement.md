# Implement: HEIC / AVIF / SVG file thumbnails

Run on the Mac. Follow AGENTS.md and the `zio` closing steps. Branch `claude/heic-avif-svg-thumbnails`
from `main`. PR as **draft** while iterating, `gh pr ready` once (CI minutes are billed and may be
blocked by billing: then say so, do not debug it). Merge only with the user's yes.

## Steps

1. **Read first**: `file_thumbnail.rs`, `view.rs` (card path + Space preview payload),
   `ocr/source.rs`, `trash.rs` callers of `is_supported`; ROADMAP "File cards get thumbnails
   too" (measurement method).
2. **SVG** (`cs-rust-backend`, `cs-security`): add `resvg` / `usvg` / `tiny-skia`; render with the
   options of design.md; tests: simple SVG → PNG ≤ 300 px, SVG with `<script>`, external
   `<image href="file:///…">` and `http://` href (nothing loaded, still renders or fails cleanly),
   huge viewBox, not-XML `.svg`.
3. **macOS ImageIO**: HEIC / HEIF / AVIF thumbnail from bytes, max 300 px, orientation, 64 MP cap;
   tests create fixtures at test time (`sips -s format heic …` from a PNG the test writes; skip the
   AVIF test if `sips` cannot write AVIF on this macOS, and say so) under `cfg(target_os =
   "macos")`.
4. **Dispatch + view**: per-platform `is_supported`; OCR scope decision (R6); remove the
   `allow_file` card fallback; Windows TODO + follow-up Trellis task stub
   (`task.py create "WIC thumbnails for HEIC and AVIF on Windows" --slug wic-heic-avif-thumbnails`).
5. **Gates**: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib`,
   `pnpm exec biome check src`, `pnpm tsc`, `pnpm test`, `node scripts/qa/check-i18n.mjs`.
6. **Verify** (`cs-verify`): `df -h /` before; back up the user's running bundle
   `src-tauri/target/release/bundle/macos/Plico.app` to `/tmp`; `scripts/build-mac-app.sh`;
   throwaway data copy (memory `plico-throwaway-data-copy`: fake HOME, rewrite
   `prod/storage.json` `dataDir`, `open -n --env HOME=…`, confirm with `lsof`); make test files in
   `/tmp` (HEIC / AVIF via `sips`, SVGs incl. the hostile ones), copy each in Finder or with
   `osascript` file-copy to the pasteboard, check cards (computer use: `app_*` for windows, the
   shelf needs full-screen control — ask first); `footprint` of WebContent after walking ~20 cards
   (AC4). Then quit the test instance by PID, restore the bundle, delete `/tmp` files and the copy,
   `df -h /` after. If the user's own Plico runs, never quit it by bundle id; say when you
   relaunch it.
7. **Review**: `cs-review` + `cs-rust-reviewer` and `cs-security-auditor` in parallel (new parser
   of untrusted files); fix findings.
8. **Docs**: ROADMAP (new section + "File cards get thumbnails too" open list + M6 row), PRD checks,
   `.trellis/spec/backend/clipboard-pipeline.md` note on the decoder dispatch.
9. Commit (Conventional Commits), push, PR draft → ready, ask the user to merge.

## Rollback points

- Step 2 alone (SVG) is shippable; step 3 alone too; step 4 (removing `allow_file`) needs 2 + 3.

## Risky spots

- ImageIO / CoreGraphics FFI (ownership of CF objects: release everything, no leaks per card).
- SVG hostile inputs (parser limits, external hrefs).
- Dropping `allow_file`: a format that `is_image_path` accepts but no decoder handles must fall
  back to the icon, never to a broken image.
