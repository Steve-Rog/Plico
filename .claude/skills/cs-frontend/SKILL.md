---
name: cs-frontend
description: Builds and changes Plico's React UI so it looks and behaves like Paste for macOS. Use for any work in src/ (shelf, cards, top bar, pinboard tabs, preview, preferences, onboarding), for visual polish, animations, theming, keyboard interaction in the shelf, or when the user says the UI is not "like Paste".
---

# Plico frontend (Paste fidelity)

Adapted from addyosmani/agent-skills `frontend-ui-engineering` and affaan-m/ecc `react-performance` (MIT, see `THIRD_PARTY.md` at the repository root).

`AGENTS.md` (frontend rules) is already in context. Read the `docs/dev/frontend/` page for what
you touch (start at its `index.md`), and the `docs/PASTE-PARITY.md` row of the feature.

## The Paste reference (what "done" looks like)

- **Shelf**: full-width strip at the bottom of the cursor's monitor, translucent (acrylic / vibrancy), rounded corners, slides up in ~200 ms. Never takes focus from the app you paste into.
- **Top bar**: search on the left; pinboards as tabs in the centre (name + colored dot, "Clipboard history" first); actions on the right.
- **Cards** (~240×260): header tinted with the source app color holding type label, relative time ("2 min ago") and a large app icon; body is a big preview (text ~9 lines, image fills, color = full swatch with hex chip, link = host + URL, files = icons + names); footer with "123 characters" / "1920 × 1080" / "3 files". Selected card = thick accent outline. Ctrl held → number badges 1–9.
- **Keyboard**: type to search immediately, ←/→ move, Enter paste, Shift+Enter plain text, Space hold = preview above the shelf, Esc close, Ctrl+1…9 quick paste.

When unsure, prefer Paste's behavior over the original EcoPaste behavior, but keep the old vertical list working when position ≠ `bottom`.

## Where things live

| Area | File |
|---|---|
| Shelf layout + entrance animation | `src/pages/Clipboard/index.tsx`, `.shelf-panel` in `src/styles/global.scss` |
| Cards | `src/pages/Clipboard/components/cards/ShelfCard.tsx`, `TYPE_HEADER_COLORS` in `src/constants/brand.ts` |
| List / keyboard / paste | `src/pages/Clipboard/components/List/index.tsx` (Virtuoso `horizontalDirection` when shelf) wiring the hooks in `pages/Clipboard/hooks/` (`useShelfKeyboard`, `useItemActions`, `useShelfSelection`, ...); key map in `lib/shelfKeymap.ts` |
| Search + type-to-search | `Header.tsx`, `SearchInput.tsx` (`typedValue`) |
| Pinboard tabs | `components/Group/` (`PinboardTab.tsx`, `classes.ts` `SHELF_TAB_CLASS`), `components/ClipboardGroupModal` |
| Settings UI | `src/pages/Preference/config/preferenceSchema.ts` |

## Rules

- On Windows the shelf WebView receives **no keyboard events**: keys arrive from the Rust hook as `keyboard://nav` events (`useKeyboardEvent`). Typed characters come as `{ key: "Unidentified", text }`. On macOS keys reach the WebView directly — keep both paths working.
- Styling: UnoCSS + antd tokens only (`text-ant-*`, `bg-ant-*`); semantic font sizes; wind4 spacing (`w-63`, not `w-[252px]`). Data colors (app color, pinboard color, color swatches) may use inline `style`. Put anything else non-token in `global.scss` with a comment.
- Stable references for objects passed to Virtuoso / memoized children; never remount the list to restart an animation (use the Web Animations API on a ref).
- Every visible string goes through i18n with keys in `it-IT`, `en-US`, `zh-CN` (`cs-i18n`).
- Accessibility: real `<button>`s, `aria-selected` on cards, `alt` on images.

## Workflow

1. State the Paste behavior you are matching.
2. Implement in thin slices; run `pnpm exec biome check --write src && pnpm tsc`.
3. Build and look at it: `cs-verify` (screenshot the shelf with `scripts/qa/showcase.ps1`; check light and dark theme).
4. Update `docs/PASTE-PARITY.md` when a row changes status.
