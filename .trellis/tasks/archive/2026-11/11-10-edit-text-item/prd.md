# Edit the text of a clipboard item

## Goal

Fix a copied text in place (typo, trim, change a value) without copying it again, like Paste.

## Decisions (user, 2026-11-10)

- Entry points: right-click menu "Modifica testo", shortcut ⌘E (macOS) / Ctrl+E (Windows) on the
  selected card, and the same shortcut while the Space preview is open (the preview shows the hint).
  The preview window lets clicks through by design (it must not take focus), so it gets no button.
- Rich text (HTML/RTF) becomes plain text when saved; the editor says so before saving.

## Requirements

- Editor: modal like the note editor, multi-line, prefilled with the item's plain text; Save /
  Cancel; ⌘Enter / Ctrl+Enter saves, Esc cancels. Empty text cannot be saved.
- Only text items (`kind = text`); not images or files.
- Saving updates content, search text, summary, size, content hash and the recognised type (link,
  color, email, path) — the edited item lands in the right type chip.
- The item keeps its place: `updated_at`, favorite, pinned, pinboards, note, source app unchanged.
- Sensitive items: editing allowed, item stays sensitive.
- The shelf refreshes the card; search finds the new text, not the old one.
- Works on Windows with the non-focusable shelf (the editor's textarea gets focus like the note
  editor) and on macOS.
- Texts in it-IT, en-US, zh-CN.

## Acceptance Criteria

- [x] Menu item and ⌘E/Ctrl+E open the editor for text items only; ⌘E from the open preview too.
      (macOS: ⌘E from the Space preview checked by the user 2026-11-17; Windows: Ctrl+E, row 4.)
- [x] Saving a URL into plain text (or the reverse) moves it between Link and Testo (Rust test).
- [x] Order, favorite, pinned, pinboards, note unchanged after save (Rust test).
- [x] HTML item saved as plain text, with the warning shown before. (Rich-text banner checked on
      macOS, ROADMAP "Text editor window above the shelf".)
- [x] Rust tests for the update; gates green; editor save checked by hand on macOS by the user (2026-11-10).

## Out of scope

- Editing images or files, keeping rich formatting, undo history of edits, a clickable preview.

## Closed 2026-11-17

Windows: the editor window checked by the user on 2026-11-16 (ROADMAP "Resume here — Windows",
row 4). Both platforms done.
