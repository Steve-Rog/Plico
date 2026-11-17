# Design — OCR

## Storage (migration `0006_ocr_text.sql`)
```sql
ALTER TABLE clipboard_items ADD COLUMN ocr_text TEXT;
ALTER TABLE clipboard_items ADD COLUMN ocr_status TEXT
    CHECK (ocr_status IS NULL OR ocr_status IN ('done', 'skipped', 'failed'));
CREATE INDEX idx_clipboard_items_ocr_pending ON clipboard_items (created_at DESC)
    WHERE ocr_status IS NULL AND kind IN ('image', 'files');
```
- `ocr_status NULL` = not looked at yet (new captures, existing rows, imported rows): the queue.
- The worker claims a row (`failed`) before the engine sees it; the result replaces it. A native
  crash therefore leaves the image `failed` instead of crashing every launch.
- `done`: recognized (`ocr_text` NULL when no text); `skipped`: sensitive / too big / not a local
  image file / text with a secret; `failed`: the engine failed (after two retries, 5 s and 30 s:
  Vision fails at once while macOS prepares its models the first time).
- Search: the FTS table indexes `search_text` + `note` (0001/0005), so recognition writes the
  text into `search_text` too: image → `search_text = ocr_text`; files → the file names (as at
  capture) + `\n` + `ocr_text`. The `AFTER UPDATE OF search_text` trigger re-indexes the row.
  No FTS rebuild, no trigger change. `ocr_text` is the clean copy for "Copy text".
- `updated_at` is never touched (metadata, AGENTS.md).
- Backup merge / EcoPaste import insert explicit columns: new rows get `ocr_status NULL` and are
  recognized again. Overwrite restore runs migrations on the restored DB like today.

## Rust
- `clipboard/ocr/mod.rs`: worker thread `clipboard-ocr` (low priority: macOS QoS utility via
  `pthread_set_qos_class_self_np`, Windows `THREAD_PRIORITY_BELOW_NORMAL`). Loop: when enabled,
  take the newest pending row (`db::items::next_ocr_candidate`), decide (sensitive / size / file
  check), recognize, store (`db::items::store_ocr_result`), emit `clipboard://ocr-updated
  { id, availableActions }`; pause between backfill items. Idle → waits on a wake signal
  (`OcrQueue::wake`, called after each capture and when the setting turns on), with a periodic
  timeout. A crash in the engine (panic) marks that row failed and keeps going. Engine
  unavailable (no Vision class / no Windows OCR language) → stop until restart, rows stay NULL.
- `clipboard/ocr/macos.rs`: `VNImageRequestHandler initWithData` (PNG bytes) +
  `VNRecognizeTextRequest` accurate, language correction on, `automaticallyDetectsLanguage` when
  available, languages = app language first (`it-IT` / `en-US` / `zh-Hans` + `zh-Hant`), then the
  system's preferred languages, filtered by `supportedRecognitionLanguages`; lines joined by `\n`;
  each image in an `autoreleasepool`.
- `clipboard/ocr/windows.rs`: `OcrEngine::TryCreateFromLanguage(app language)` if supported,
  else `TryCreateFromUserProfileLanguages`; `StorageFile::GetFileFromPathAsync` →
  `BitmapDecoder` → `SoftwareBitmap` Bgra8, scaled with `BitmapTransform` to
  `OcrEngine::MaxImageDimension`; `RecognizeAsync().get()` on the worker thread (MTA); lines
  joined by `\n`.
- Input to the engines is always PNG bytes (`ocr/source.rs`): image items = Plico's own stored PNG
  (bounded read); files items = the single user image, only when local (absolute path, no
  `\\server` path, not an iCloud / OneDrive placeholder), decoded by the `image` crate with limits
  (no HEIC), scaled to 4096 px, re-encoded as PNG, so OS decoders never parse a user file.
- Vision `performRequests` runs inside `objc2::exception::catch`.
- Limits: ≤ 40 MP, ≤ 40 MB file; text cut to 32 000 characters; spaces Windows OCR puts between
  CJK characters are removed.
- A concealed copy that dedups onto an existing row makes it sensitive and drops its OCR text.
- `insert_item` writes `ocr_text` / `ocr_status`, so an undone delete keeps them.
- Privacy: `is_sensitive` rows → `skipped`; `contains_secret(text)` → `skipped` without text;
  watcher: a concealed copy recorded because `ignore_concealed = false` gets `is_sensitive = 1`.
- Settings: `clipboard.ocr.enabled` (default true, serde default → old settings files load).
- Model: `ClipboardItem.ocr_text` (`#[sqlx(default)]`, not serialized), `has_ocr_text` derived for
  the list (`ocr_text IS NOT NULL` in `LIST_SELECT_ITEM`, which no longer sends the image
  `search_text`). `ClipboardAction::CopyText` / `ClipboardMenuAction::CopyText` for image / files
  items with text, label from `i18n/clipboard_menu`.
- Command `copy_clipboard_item_text(id)`: writes `ocr_text` as plain text with the writeback
  guard (not captured again); hides after copy like Copy.

## Frontend
- `ClipboardAction` gains `copyText`; `useItemActions` handles it (toast "Testo copiato").
- `TAURI_COMMAND.COPY_CLIPBOARD_ITEM_TEXT`, `TAURI_EVENT.CLIPBOARD_OCR_UPDATED`; the list patches
  `availableActions` of that card in place (no reload per backfilled image).
- Preferences: "Riconosci il testo nelle immagini" switch next to link previews.
- i18n it-IT / en-US / zh-CN.

## Risks
- Windows code compiled only by CI; OCR needs a language pack with OCR (most Windows 11 installs
  have the display language's). PC checks in ROADMAP.
- Vision RAM: models stay loaded after use; measured during backfill.
