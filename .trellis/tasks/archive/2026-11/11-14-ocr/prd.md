# PRD — OCR: searchable text in copied images

Paste-parity row "Text recognition (OCR) in images, searchable" (`docs/PASTE-PARITY.md`, P2).

## Goal
Text inside copied images becomes searchable with type-to-search, and can be copied as text,
like Paste. Local and offline only.

## Requirements
1. Every captured image item gets its text recognized by the OS engine: macOS Vision
   (`VNRecognizeTextRequest`), Windows `Windows.Media.Ocr`. No network, no new cloud dependency.
2. A files item that is exactly one image file (the card shows the image) gets the same.
3. Recognition never slows a copy: it runs on a background worker at low priority, after the item
   is stored. Huge images are skipped (cap on pixels and bytes).
4. Recognized text is found by the existing search (FTS5 trigram for words ≥ 3 characters, LIKE
   for shorter ones), in every view and filter, like any other searchable text.
5. Image items with recognized text get a "Copy text" action in the context menu (macOS native
   menu and the Windows menu webview), which writes the text as plain text to the clipboard.
6. Existing images are recognized lazily (backfill): newest first, low priority, resumable across
   restarts, paced so CPU stays low; new copies go first.
7. Privacy: images marked sensitive are never recognized; a concealed (password-manager) copy that
   the user chose to record is marked sensitive; recognized text that contains a key or token is
   not stored.
8. Recognition languages follow the app language and the system languages (it-IT, en-US, zh-CN).
9. On by default; one switch in Preferences turns it off (no new recognition; text already found
   stays searchable).
10. Data contract: a new migration (`0006_*`), released migrations untouched; backup export /
    import, overwrite restore and the EcoPaste import keep working (imported images are
    recognized again by the backfill).

## Acceptance
- Copy a screenshot with text → after a moment, typing a word from it finds the card.
- Right-click → "Copia testo" puts the text on the clipboard as plain text.
- A sensitive image (concealed copy recorded) is not recognized.
- Existing images get recognized over time without the Mac getting busy (CPU / RAM measured).
- Gates: biome, tsc, Vitest, i18n check, cargo fmt / clippy -D warnings / cargo test --lib with
  tests for the migration and the search.
- Windows: compiles in CI; PC checks listed in `docs/ROADMAP.md`.

## Out of scope
- Showing the recognized text in the card or preview; selectable text over the image.
- OCR of PDFs or multi-file items; translation; QR/barcodes.

## Closed 2026-11-17

macOS: checked 2026-11-14 (ROADMAP "OCR: text in copied images"). Windows: checked by the user
on 2026-11-16 (row 6: backfill, search by a word, "Copia testo", Chinese text, online-only file
skipped). Both platforms done.
