# Clipboard Pipeline

## Capture Flow

The main capture flow is:

```text
OS clipboard change
  -> clipboard::watcher
  -> clipboard::read::ClipboardReader
  -> clipboard::payload::ClipboardPayload
  -> clipboard::ingest::build_item_with_settings
  -> db::items::upsert_item
  -> clipboard://updated
  -> React list fetches enriched item/page
```

The EcoPaste import (`core::legacy_import`) reuses the same
`build_item_with_settings` and `persist_and_notify` path, so imported and
captured items share dedupe, source-app upsert, copy sound, and event semantics.

Reference files:
- `src-tauri/src/clipboard/watcher.rs`
- `src-tauri/src/clipboard/read.rs`
- `src-tauri/src/clipboard/payload.rs`
- `src-tauri/src/clipboard/ingest.rs`
- `src-tauri/src/db/items/` (`mod.rs` insert / dedup, `search.rs`, `ocr.rs`, `cleanup.rs`)
- `src-tauri/src/commands/clipboard.rs`

## Transient Clipboard Read Failures

On Windows, a clipboard change notification can arrive while another listener
briefly holds the clipboard open. The watcher must treat a reader `Err` as
transient and retry within a bounded window before dropping that update. The
current policy performs one initial read followed by delays of 15 ms, 35 ms,
and 75 ms (four attempts and at most 125 ms total delay).

`read_with_retry` returns immediately for both `Ok(Some(payload))` and
`Ok(None)`. Only `Err` is retried, and an exhausted sequence is returned to the
existing watcher error branch so it emits one final warning rather than one
warning per attempt.

```rust
read_with_retry(&CLIPBOARD_READ_RETRY_DELAYS, || {
    reader.read_with_capture(capture_settings)
})
```

Tests must assert the attempt count for immediate success, transient recovery,
empty content, and exhaustion. Use zero-duration delays in unit tests; native
clipboard contention belongs in ignored desktop-session tests or manual Windows
validation with another clipboard listener enabled.

## Payload and Storage Semantics

`ClipboardPayload` is a typed read result, not a database model. The read layer
only classifies one copy as text, image, or files based on the user-configured
capture order.

`build_item_with_settings` decides persisted fields:

- Text `content` is the selected source representation: HTML source, RTF source,
  or plain text.
- Text `search_text` is the OS plain text representation for FTS and plain paste.
- Text `summary` is a trimmed, capped list preview.
- Plain text subtypes (`url`, `email`, `color`, `path`) are detected in Rust by
  `clipboard/detect.rs`.
- Images are stored as PNG resources; the database `content` is the image file
  name.
- Files store newline-separated paths in `content` and compact file kind markers
  in `file_types`.

Do not parse HTML/RTF, infer color safety, or split file entries in React when a
command can return a prepared field. `ClipboardItem` already includes
`fileEntries`, `filesPreviewKind`, `colorPreview`, `availableActions`,
`displayCreatedAt`, `imageThumbnailPath`, and source app icon paths after command
enrichment.

## Dedupe and Reuse

`db::items::content_hash` hashes `"<kind>:<content>"` with blake3. `upsert_item`
checks this hash:

- New content inserts a row.
- Existing content increments `use_count`, refreshes `updated_at`, and returns
  `deduplicated = true`.

Metadata edits such as notes, favorites, pins, and groups must not refresh
`updated_at`; that timestamp means "content was reused." This is called out in
`db::items::update_item_group` and the project rules.

## Loop Suppression

Writing history back to the system clipboard would normally trigger the watcher.
`clipboard::write` calls `WritebackGuard::suppress` before writing, and the
watcher calls `should_skip` after rebuilding the item hash. The guard stores
content hashes with a short TTL, not a global boolean, so a real unrelated copy
is not swallowed.

If writeback behavior changes, keep the hash computed by the write path aligned
with the hash the watcher will compute after reading the OS clipboard.

Reference files:
- `src-tauri/src/clipboard/write.rs`
- `src-tauri/src/clipboard/guard.rs`

## Sensitive Content

Secret detection lives in `clipboard/secrets.rs` and is applied during ingest.
Settings can skip saving secrets or save them with `is_sensitive = true`.
List and preview commands apply redaction based on the current settings before
returning payloads.

React should display `isSensitive` and render the provided text. It should not
try to run its own secret detector.

`clipboard/card_text.rs` gives a card two short excerpts on demand:
`preview_clipboard_item_as` (the result of a "Paste as" format; refused for a
sensitive item while redaction is on) and `read_sensitive_clipboard_item` (the
clear text of a sensitive card, for an explicit user gesture and from the shelf
window only, also with redaction on). A preview has its own conversion slot, so
it never makes a paste answer `Busy`.

## File Card Thumbnails

A files item with exactly one image file shows a 300 px PNG thumbnail made by
`clipboard/file_thumbnail.rs`, never the user's original: the asset protocol
serves only Plico's resources dir and no code grants a user file
(`allow_file`). The decoder is chosen by extension (`Decoder::for_path`):

| Extension | Decoder | Source limit |
|---|---|---|
| png apng jpg jpeg gif webp bmp ico tif tiff | `image` crate (format from the bytes) | 256 MiB, 64 MP |
| svg | `resvg` (`file_thumbnail/svg.rs`), both platforms | 4 MiB, 8 MiB after entities, depth 128, `check_tree` limits |
| heic heif avif | ImageIO on macOS (`file_thumbnail/image_io.rs`); Windows: none yet (WIC TODO) | 64 MiB, 64 MP |

- `is_supported(path)` is per platform and drives `view.rs`, trash and sweeps;
  an image file the platform cannot thumbnail is a plain file row
  (`filesPreviewKind = list`). OCR asks `is_decoded_by_image_crate` instead.
- Every decoder reads from the one handle opened after the `metadata` checks,
  bounded by its limit; nothing reopens the path.
- SVG is untrusted: all `<image>` hrefs are refused, `resvg` is built without
  text, fonts, raster decoders or svgz, and the `usvg` / `resvg` / `simplecss` /
  `tiny_skia` log targets are off in `lib.rs` because they echo file content.
- An allocation failure aborts the process, so SVG input is bounded before
  anything big is allocated: entity expansion is estimated before parsing, and
  `svg::check_tree` limits nodes, pattern tile size, dashes and costly filter
  primitives before `resvg::render`. A new resvg feature or version needs the
  same review (resvg itself bounds only layers and filter regions).
- `ensure` writes `<thumb>.pending` around the decode and refuses a version whose
  marker survived (a crash), so one bad file cannot crash every launch.
- ImageIO accepts only the `public.heic` / `public.heif` / `public.avif` types,
  so a renamed file never reaches another system decoder.
- Errors carry no path; callers log the item id only.

## Source Applications and Icons

The watcher captures the frontmost app before reading the clipboard because
foreground state can change by the time async persistence runs. Source apps are
materialized through `AppIconStore` and `AppsRegistry`, then upserted into
`clipboard_apps`. App upsert failure logs a warning and clears `source_app_id`
instead of dropping the clipboard item.

Source app IDs are platform-specific:

- macOS: bundle id.
- Windows: executable path.

On Windows the watcher reads only the identity in the callback
(`app_identity::from_window`: exe path, AUMID, and the host when the window belongs to
`ApplicationFrameHost.exe`). Name and icon are read later by
`AppsRegistry::source_app`, once per app and run, before the app row is stored.

A packaged app has its version in the path (`WindowsApps\<package>`), and so does an app
installed by Squirrel (`<App>\app-1.2.3\<App>.exe`). Ids are stored as they are and
compared only through `db::pinboard_rules::app_match_key`, which drops the version.
Never compare Windows ids with `==` for an exclusion or a rule. A live copy also
matches an exclusion or a rule made for its host.

An exe the user picks by hand (`add_app_from_path`) gets the id of the exe that owns
the windows. At the root of a Squirrel app (`Update.exe` next to `app-<version>`
folders), `<App>.exe` is a stub: it becomes the same file in the newest version folder
that has it. `Update.exe`, a root exe no version folder has, a version folder that
leads out of the root through a link, and a root that cannot be listed are refused.
Ids already stored are never rewritten.

The command layer resolves icon file names into absolute paths for React.

## Tests

Clipboard logic has focused Rust tests for pure parsing, ingestion, storage,
loop suppression, and repository behavior. Real system clipboard round trips are
marked `#[ignore = "touches the real system clipboard; ..."]` in
`clipboard/read.rs`, `clipboard/write.rs`, and `clipboard/watcher.rs`. Run those
ignored tests only in a desktop session when changing native clipboard behavior.
