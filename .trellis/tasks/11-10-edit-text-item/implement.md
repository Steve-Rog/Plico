# Implement — edit text item
1. Rust: reuse `draft_plain_text`, `update_item_text`, command, action, hook Ctrl+E, i18n menu labels;
   tests (sub_kind change url→text, metadata and updated_at kept, html→plain, missing id / image
   rejected). Commit `feat: update the text of a clipboard item`.
2. Frontend: `TextEditModal`, menu action, shortcut, preview hint, locales. Commit
   `feat: edit text items from the menu, cmd+e and the preview`.
3. Gates, `scripts/build-mac-app.sh`, hand check on macOS by the user; PARITY "Edit text item".
