# HEIC / AVIF / SVG file thumbnails

## Goal

A files card holding one HEIC, AVIF or SVG file shows a small thumbnail like JPEG / PNG cards do,
and the shelf never loads the user's original file into the WebView any more (M6 leftover, ROADMAP
"File cards get thumbnails too" → "Not done / open"). Decisions taken with the user on 2026-11-17.

## Background (from the code, 2026-11-17)

- `src-tauri/src/clipboard/file_thumbnail.rs`: 300 px PNG thumbnails of one-image files cards,
  decoded with the `image` crate (`SUPPORTED_EXTENSIONS`: png apng jpg jpeg gif webp bmp ico tif
  tiff), one decode at a time (`DECODE_GATE`), source ≤ 256 MiB and ≤ 64 MP, read from one open
  handle, cached as `resources/clipboard-images/file-thumbnails/<p[..2]>/<p>-<v>.png`, swept with
  history cleanup / "Pulisci cache" / launch.
- `src-tauri/src/clipboard/view.rs:130-149`: for a supported extension the card gets the cached
  thumbnail path (or none until the queue makes it); for any other image extension (HEIC, AVIF,
  SVG…) it **grants the original via `asset_protocol_scope().allow_file` and hands the original
  path to the card**, so the WebView decodes the whole file. Measured on JPEG before the
  thumbnails: WebContent 286 MB after walking 22 file cards vs 118 MB with thumbnails.
- `is_supported` is also used by OCR (`ocr/source.rs:48`) and by the trash (`trash.rs:241`).
- macOS frameworks already linked through `objc2-*` crates; `image` has no HEIC / AVIF / SVG
  decoders.

## Requirements

- R1 macOS: HEIC / HEIF and AVIF files get a thumbnail made by the system (ImageIO), with the same
  limits, cache naming, orientation, one-at-a-time gate and cleanup as today.
- R2 SVG on both platforms: rendered to a 300 px PNG by a Rust renderer, never by the WebView;
  scripts, external files and network references are never loaded.
- R3 No original in the WebView (user, 2026-11-17): when no thumbnail can be made (unsupported on
  this platform, no system codec, too big, broken, gone) the card shows the file icon, as JPEG /
  PNG cards already do. The `allow_file` fallback in `view.rs` is removed.
- R4 Windows (user, 2026-11-17): HEIC / AVIF via WIC is **not** in this task; on Windows those
  files show the file icon, with an explicit TODO pointing at a follow-up task to do on the PC.
  SVG works on Windows too (R2, shared code).
- R5 The Space preview keeps working as it does today for these files (check it; it is not the
  card path).
- R6 OCR keeps its current scope unless a HEIC / AVIF thumbnail source makes it free (decide in the
  design; do not widen OCR silently).

## Acceptance Criteria

- [x] AC1 macOS: a copied HEIC, AVIF and SVG file each show a thumbnail on the shelf card and the
      list card; the cache holds three PNGs; light and dark.
- [x] AC2 A broken HEIC, a fake `.svg`, an SVG with a script / an external `<image href>` / a huge
      viewBox: file icon or a safe thumbnail, no network access, no crash, logs name the item id
      only.
- [x] AC3 No card path ever points at the original (code: no `allow_file` for cards; app: the
      card `src` is a cache PNG).
- [x] AC4 WebContent memory after walking ~20 HEIC / SVG cards is in the range of the JPEG run
      (≈120 MB, `footprint`), measured on a throwaway data copy.
- [x] AC5 Rust tests: SVG render + limits + no external loads; HEIC / AVIF on macOS (fixture files
      created at test time with `sips` or embedded small fixtures); unsupported → no file.
- [ ] AC6 Gates green (fmt, clippy `-D warnings`, cargo test, biome, tsc, Vitest, i18n), release
      build checked on macOS; Windows: compiles (on the PC or CI), SVG thumbnail and HEIC icon seen.

## Out of scope

- WIC (Windows HEIC / AVIF): follow-up task on the PC.
- Thumbnails for videos, PDFs or other documents; multi-file cards.
- Clipboard images (not files) in these formats.

## Results (2026-11-17, Mac)

- AC1: shelf (light) and list window (dark) show thumbnails for 8 HEIC, 2 AVIF, 1 `.HEIF` and 10
  SVG files; the cache held 24 PNGs (1.5 MB) for 24 decodable files.
- AC2: `<script>` / `onload` / external http and `file://` `<image>` / CSS `@import` and `url()`
  SVG: safe thumbnail, no request reached a local HTTP listener; 10⁸-unit viewBox: 300 px
  thumbnail; random-bytes `.svg` and broken `.heic`: file icon; the log names the item id only.
- AC3: no `allow_file` in the code; `lsof` shows no original open in Plico or WebContent.
- AC4: WebContent `footprint` 150 MB peak, 121 MB at rest after walking 26 cards (JPEG run 118 MB).
- AC5: 25 new Rust tests (SVG render, limits, hostile hrefs, depth, `<use>` bomb, entity bomb,
  huge pattern tile, costly filters, dashes, markers, parse errors without file content; HEIC /
  AVIF from `sips` fixtures, skipped where `sips` cannot write them; renamed JPEG refused; SVG
  over 4 MiB not read; crash marker), 2 changed.
- Review: `cs-rust-reviewer` (approve with fixes) and `cs-security-auditor` (2 high, 1 medium
  availability findings: entity expansion, pattern tiles, costly filters) fixed; after the fixes
  the same 26 files went through `ensure` headless with the same result (not re-run in the app).
- AC6: macOS gates green and release build checked; **Windows open** (compile on CI / PC, SVG
  thumbnail and HEIC file row to see there). WIC: task `11-17-wic-heic-avif-thumbnails`.
- R6 decision: OCR keeps its scope (`is_decoded_by_image_crate`); HEIC OCR would be a new source.
- R5: the Space preview of a files item lists names and icons only; it never loaded the image.

## Windows check (2026-11-20, PC)

Merged as PR #44 (`7863364`). On the PC: fmt, clippy `-D warnings`, `cargo test --lib` (374),
biome, tsc, Vitest (111), i18n; debug build on the `dev` data dir: SVG and PNG file cards show
thumbnails, a hostile SVG renders without any request to a local listener, a fake `.svg` and a
random-bytes `.heic` keep their icon. Windows HEIC / AVIF thumbnails stay with task
`11-17-wic-heic-avif-thumbnails`.
