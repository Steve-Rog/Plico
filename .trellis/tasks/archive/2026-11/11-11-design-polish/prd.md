# Design polish with the Plico identity

## Decisions (user, 2026-11-11)
- Style: Plico identity (coral accent, warm graphite/ink surfaces), not a Paste clone.
- Scope: shelf + Preferences (onboarding follows through the shared theme).

## Done in the first pass
- Ant Design theme tokens from `branding/plico/tokens` (`src/constants/brand.ts`,
  `useAppTheme.ts`): coral primary on ink/graphite in dark, deep coral (#AD3D26) on paper in light,
  ink text on coral buttons, system font stack.
- Text on accent backgrounds uses `text-ant-bg-base` (ink on coral, paper on deep coral).
- Shelf panel: ink / paper glass with a warm rim and a soft drop shadow.
- Cards: rounder (16 px), larger shadow, thinner coral selection ring, coral number badges.

- Card headers colored by content type (`TYPE_HEADER_COLORS`, user request 2026-11-11), all with
  white text at WCAG AA; replaces the color sampled from the source app icon.

- Second pass: adaptive text size in text cards (short texts larger, `SHORT_TEXT_CHARS` /
  `MEDIUM_TEXT_CHARS`), filled search field and 28 px top-bar buttons in the shelf, coral storage
  meter in Preferences (warning / error colors kept).

- Third pass, variant C "tinted glass" chosen from the design study (2026-11-11): glass shelf panel
  (more translucent), cards as glass tinted with their type color (`.shelf-card`, `--card-tint`),
  selected pills as coral-tinted glass with glow (`.shelf-pill-active`), frosted chips and search
  field (`.shelf-glass`), translucent text drag preview on macOS (72% background).

- Square shelf cards (user request 2026-11-11): fixed `w-75` slot (284 px card) matching the card
  height left by the 340 px shelf; one card fewer fits. An `aspect-square` slot was tried and
  dropped: content widened cards and the virtual list measured them wrong.

- Native glass (user choice 2026-11-14, variant B of docs/SHELF-GLASS.md): the shelf was muddy
  because nothing blurred the desktop on macOS. Now a native `.hudWindow` material sits behind the
  panel (Windows: acrylic kept active), cards keep their type-tinted glass over an opaque floor
  (white 72 % / slate 68 %) and lose their CSS blur.

## Acceptance Criteria
- [x] Shelf and Preferences show the Plico colors in dark mode (checked by eye, 2026-11-11).
- [x] Light mode looked at (2026-11-11): paper/white surfaces, deep coral accents, type colors readable.
- [x] User happy with the look (variant C, 2026-11-11).
- [x] Variant C checked over a colorful wallpaper, in light mode and while dragging (user, macOS,
  release build of `3574109`, 2026-11-13).
- [x] Native glass (variant B) checked by the user on macOS over a busy, a white and a dark page
  (release build, 2026-11-14).
- [x] Windows acrylic of the native glass checked on the PC (docs/SHELF-GLASS.md §6): user,
  2026-11-16, ROADMAP "Resume here — Windows" rows 2 and 3.

## Apple-level polish pass (2026-11-13)
- Audit of every surface in `docs/UI-POLISH.md`, worked through in slices the user looks at one
  by one (light and dark, macOS release build).
- Slice 1: UnoCSS scans `src/**/*.ts` (onboarding icon and storage meter colors were missing).
- Slice 2: coral means selection only (pinned = badge, multi-select rings, count in the top bar,
  number badges on the icon corner).
- Slice 3: card geometry and AA contrast; copy sound replaced by a short soft tick (user pick by
  ear, 2026-11-14, after rejecting a water drop).
- Slice 4: designed empty state, placeholder cards while loading, preview skeleton.
- Slice 5: Space preview with the shelf's materials, word wrap, localized sizes, honest file meta.
- Slice 6: calmer Preferences (no counters, row icons or redundant captions; named controls).
- Slice 7: editor Save only when changed and a readable measure; even onboarding cards.

## Closed 2026-11-17

Both platforms done.
