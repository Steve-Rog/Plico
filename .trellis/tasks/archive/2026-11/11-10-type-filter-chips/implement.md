# Implement — type filter chips

1. Rust: `ClipboardTypeFilter`, `type_filter` in query, SQL mapping, unit tests per type (text excludes
   url/color). Commit `feat: filter clipboard items by content type including links and colors`.
2. TS types + view state (`typeFilter`, `appFilter`), keyword composition with `app:"…"`.
3. `FilterChips` + filter dropdown in the search bar; Backspace removal; i18n (it, en, zh).
4. Remove category buttons from `Group.tsx`; map open-selection setting; empty-state texts.
   Commit `feat: paste-style type and app filter chips in the shelf search bar`.
5. Gates (biome src, tsc, i18n, fmt, clippy, cargo test); release build; check by hand on macOS
   (needs the user: agent has no access to Plico); PASTE-PARITY "Filter by type" and app chip → ✅/🟡.
