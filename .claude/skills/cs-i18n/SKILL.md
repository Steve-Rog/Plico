---
name: cs-i18n
description: Keeps Plico translations complete and consistent in Italian (default), English and Simplified Chinese. Use whenever adding or changing user-visible text in src/ or src-tauri/src/i18n, adding a setting, or when the user reports untranslated or awkward Italian text.
---

# Translations (it-IT · en-US · zh-CN)

Adapted from affaan-m/ecc `i18n-sync` (MIT, see `THIRD_PARTY.md` at the repository root).

- Frontend: `src/locales/{it-IT,en-US,zh-CN}/*.json`, namespaces registered in `src/i18n/index.ts`. Default language `it-IT`.
- Rust (tray, context menu, command errors): `src-tauri/src/i18n/{it_it,en_us,zh_cn}/*.rs`, dispatched by `Language` in `i18n/{tray,commands,clipboard_menu}.rs`.
- Language enum: `settings/model.rs` (`Language`, `from_system_locale` maps `it*` → `ItIT`), TS `Language` type and `src/constants/languages.ts`.

## Rules

1. Add every new key to **all three** locales in the same change. Run:
   ```bash
   node scripts/qa/check-i18n.mjs
   ```
   It fails on any missing or extra key.
2. Italian glossary (keep consistent):
   | EN | IT |
   |---|---|
   | clipboard window / shelf | barra degli appunti |
   | group / pinboard | raccolta |
   | favorite | preferito |
   | note (as card title) | titolo · "Rinomina" |
   | pin to top | fissa in cima |
   | records / items | elementi |
   | paste as plain text | incolla come testo semplice |
   | preferences | impostazioni |
3. Italian style: imperative and short in buttons ("Salva", "Incolla"), natural sentences in descriptions, no anglicisms when a common Italian word exists, `…` for ellipsis.
4. Plurals use i18next suffixes (`_one` / `_other`).
5. Keep placeholders (`{{count}}`, `{{group}}`) identical across languages.
