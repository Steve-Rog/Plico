# UI polish audit (2026-11-13, Mac)

Goal (user): a UI cared for "down to the smallest detail, Apple-style", keeping the Plico identity
(coral accent on ink / paper, tinted glass cards per type; Trellis task
`.trellis/tasks/11-11-design-polish`). "Apple level" here means craft: 4 px rhythm, optical
alignment, one type scale, consistent radii / hairlines / materials, every state designed,
short interruptible motion, reduced motion, light / dark parity, AA contrast, visible focus.

## How it was looked at

The pages were rendered in the built-in browser against a mocked Tauri
(`scripts/qa/mock-tauri/`, see its `setup.ts`; dev server, so a page only gets the CSS of the modules it loaded: check class-generation findings against `dist/`): fake cards of every type, pinboards, apps; light and
dark; macOS and Windows platform flag; over a desktop-like gradient so the glass reads. Sizes and
colors below were **measured in the DOM** (`getBoundingClientRect` / computed style), contrast
computed with the WCAG formula. Limits: no native vibrancy / acrylic, no real window motion, no
traffic lights, no Windows WebView2. Anything that depends on those is marked **(eye)**: the user
checks it on the release build.

```bash
pnpm exec vite --port 1420
# then open http://localhost:1420/scripts/qa/mock-tauri/?route=/&theme=dark
# routes: /  /preview?item=image|long|code|files  /text-editor  /context-menu  /preference  /onboarding
# flags:  theme=light|dark  platform=macos|windows  empty=1  lang=en-US  wallpaper=0
```

Ranking: **P0** visible at a glance / broken, **P1** visible on a second look or in a common
state, **P2** detail work. Effort S / M / L.

## 1. Shelf

### P0

| # | Defect | Where | Why it is off | Fix | Effort |
|---|---|---|---|---|---|
| S1 | ✅ slice 1 · **Classes kept only in `.ts` files are not generated.** Seen first as a top bar with 20 px pills and 16 px buttons in the dev preview, but that was **dev only**: the release CSS already had those classes from other `.tsx` files. In the release build three classes were really missing: `i-lucide:badge-check` (last onboarding step icon blank), `bg-ant-warning` and `w-3/5` (storage meter in Preferences). | `uno.config.ts`, `Group/classes.ts`, `Onboarding/steps.ts`, `Preference/utils/storageUsage.ts` | UnoCSS scans only `.tsx`-like files unless a `.ts` file carries `/* @unocss-include */`. | `uno.config.ts` scans every `.ts` under this checkout's `src/`. | S |
| S2 | ✅ slice 2 · **Three coral rims mean three different things.** Pinned card = coral border + glow; multi-selected = 3 px coral outline flush on the card; highlighted = coral ring 5 px outside. A pinned card at rest reads as "selected", and a pinned + highlighted card shows two rings. | `.shelf-card-pinned`, `ShelfCard` `outline-ant-primary`, `.shelf-ring` | One accent must have one meaning. | Selection owns coral: the ring (single) and the same ring shape per card (multi, with the check badge). Pinned drops the coral rim and keeps only the pin badge (or a neutral hairline). | S |
| S3 | ✅ slice 3 · **First card is 20 px narrower than the others** (264 vs 284 px). | `List/index.tsx` slot `w-75 … pl-5` for index 0 (also `ListPlaceholder`) | The leading inset is taken out of the card instead of being added to the slot, so the first card, the most looked at, is a different shape. | First slot `w-80` (300 + 20) or a Virtuoso `Header` spacer of `w-5`; same in the placeholder. | S |
| S4 | ✅ slice 3 · **Card footer text fails contrast**: `text-ant-tertiary` measured 2.9:1 (light) / 3.8:1 (dark) on the card glass; needs 4.5:1 at 12 px. Search placeholder ("Cerca...") ~1.7:1. | `ShelfCard` footer, `SearchInput` | WCAG AA. | Footer `text-ant-secondary` (5.4 / 6.1:1); placeholder one step darker through the input's `classNames` slot. | S |

### P1

| # | Defect | Where | Why | Fix | Effort |
|---|---|---|---|---|---|
| S5 | ✅ slice 4 · Empty state is antd's generic `Empty` image: a dark grey blob on dark glass, off-brand; the text gives no next step. | `List/ListEmpty.tsx` | Empty states are first impressions. | Own glyph (lucide `clipboard`, `text-ant-secondary`, 32 px) + title "Nessun elemento" + hint "Copia qualcosa con ⌘C: comparirà qui" (Ctrl+C on Windows); search / filter variants keep their own text plus a "Cancella filtri" link. i18n ×3. | S |
| S6 | ✅ slice 2 · Multi-select count pill sits on top of the card footers (`bottom-1`), covers "1600 × 1040", appears with no transition, is solid coral unlike the glass pills. | `List/index.tsx` | Overlaps content; different material. | Put it in the top bar (right of the tabs, glass pill) or float it centered above the cards with 8 px clearance; 150 ms fade/scale, `motion-reduce` none. | S |
| S7 | Top bar overflows hard when narrow: type icons and pinboards are clipped mid-glyph, no fade or "more". | `Group/index.tsx` center strip | Clipped glyphs look broken on 13" screens / scaled displays. | Mask the edges with a 16 px fade (`mask-image`) and keep the existing overflow menu visible; re-check after S1, which makes the strip wider. | M |
| S8 | ✅ slice 4 · Loading state is a centered antd `Spin` that is replaced by cards (layout jump). | `List/index.tsx` | No layout shift on open. | Render 4–6 `ListPlaceholder` cards (already exists) instead of `Spin`, with a soft shimmer that respects reduced motion. | S |
| S9 | ✅ slice 3 · Header icon sits 4 px from the card's right edge (`pr-2` + `translate-x-1`) while the title sits 12 px from the left; pin badge pokes outside the icon. | `ShelfCard` header | Optical asymmetry. | Same 12 px inset both sides (`px-3`, drop the translate); badge inside the icon's bounds (`-top-1 -right-1`). | S |
| S10 | ✅ slice 3 · Email card: host in bold 16 px + address in coral 12 px; coral reads as a link / error and is the selection color. | `ShelfCardBody` url/email branch | Accent overuse. | Address `text-ant-text` `text-sm`, host `text-ant-secondary`; same layout as link cards without preview (top aligned, not vertically centered). | S |
| S11 | Cards are 284 × 270, not square (PRD says square). | slot `w-75`, shelf 340 px | 14 px off reads as "almost square". | Either card width 270 (`w-71.5` slot) or accept and update the PRD; user decides by eye. | S |
| S12 | ✅ slice 2 · Number badges (⌘ held) cover the app icon with a 36 px coral tile; the 9 badges + header shortcut chips appear at once with no transition. | `KeyHint` in `ShelfCard` | Heavy; Paste uses a small badge on the corner. | 20 px pill on the icon's corner (like the pin badge), 120 ms fade. **(eye)** | S |

### P2

| # | Defect | Fix |
|---|---|---|
| S13 | ✅ slice 3 · "Cerca..." uses three dots, not "…" (all three locales). | Use the ellipsis character. |
| S14 | Code copied from editors shows in the proportional font, so indentation collapses visually. | Monospace (`font-mono text-xs`) when the text looks like code (≥ 2 lines with leading indentation or `{`/`;` line ends); pure frontend heuristic. |
| S15 | Type label "HTML" / "RTF" is jargon on the card header. | Show "Testo formattato"; keep HTML / RTF in the preview header. |
| S16 | ✅ slice 8 · `* { outline: none }` in `global.scss` removes the browser focus ring everywhere; Preferences draws its own, the shelf top bar buttons do not (to confirm with Tab on the release build). | Remove the global rule; add `focus-visible:outline-2 outline-ant-primary outline-offset-2` to the shelf buttons (search keeps the quiet look). |
| S17 | Hairlines: panel border 1 px white 55 % plus inset highlight; cards border + inset highlight + 2 shadows. At 2× the top edge reads as a double line. **(eye)** | Keep one: the inset highlight on cards, the border on the panel. |
| S18 | Pinboard dots in the card header use `ring-1` in white, which glows on dark glass. | Ring in `--ant-color-bg-base` at 60 %. |

## 2. Space preview window

| # | P | Defect | Fix | Effort |
|---|---|---|---|---|
| V1 | ✅ slice 4 · P0 | While loading it shows "Caricamento / Visualizzatore" **and** the empty state "Nessun contenuto da mostrare" with the empty-box image at the same time. | Loading = header skeleton + content shimmer; empty text only when the payload really is empty. | S |
| V2 | ✅ slice 5 · P1 | Material differs from the shelf: opaque `bg-ant-container/95`, 8 px radius, antd border; the shelf and cards are glass with 16 px radii. | Same glass recipe as `.shelf-panel` (dark / light), `rounded-4`, the card's type tint as a 2 px top edge or header wash. **(eye)** | M |
| V3 | ✅ slice 5 · P1 | Image size written "1600 x 1040" (card says "1600 × 1040"); sizes "1.7 MB" with a dot in Italian. | `×` everywhere; `formatBytes` through `Intl.NumberFormat(i18n.language)`. | S |
| V4 | ✅ slice 5 · P1 | Files preview header "2 elementi / 2 elementi caricati" says the same thing twice; folders show a size. | Title = first file name (+ "e altri N"), subtitle = total size; folders show "Cartella". | S |
| V5 | ✅ slice 5 · P1 | The panel motion (motion/react) ignores reduced motion. | `MotionConfig reducedMotion="user"` at the page root. | S |
| V6 | ✅ slice 5 · P2 | Header right tag ("Immagine", "File") repeats the title. | Drop it, or show the source app icon instead. | S |
| V8 | ✅ slice 5 · P1 | Long text in the preview wraps mid-word ("dell / a riunione"): the soft wrap cuts by character count in a monospace font. | Wrap at word boundaries (CSS `overflow-wrap`, not a fixed char count), proportional font for prose. | S |
| V7 | P2 | Connector curve + two dots between card and panel. **(eye)** | User judges; if kept, 1.5 px stroke and dots 3 px. | S |

## 3. Text editor window

| # | P | Defect | Fix | Effort |
|---|---|---|---|---|
| E1 | ✅ slice 7 · P1 | "Salva" is a filled primary button even when nothing changed. | Disabled until the text differs from the original. | S |
| E2 | ✅ slice 7 · P1 | Lines run the full 960 px width (~110 characters). | Max measure ~72ch centered, or 24 px side padding at large widths. | S |
| E3 | ✅ (already there) · P2 | Monospace toggle `<>` has no pressed state or tooltip. | antd `Tooltip` + selected style (same `shelf-pill-active` language). | S |
| E4 | P2 | Opaque `bg-ant-container`, while it opens over the glass shelf. **(eye)** | Optional: same glass panel as the shelf. | S |

## 4. Context menu (Windows custom window; macOS uses the native menu)

| # | P | Defect | Fix | Effort |
|---|---|---|---|---|
| M1 | ✅ slice 7 · P1 | Delete accelerator shows the Mac glyph "⌫" on Windows. | Windows labels: "Canc" / "Backspace" through `formatShortcutDisplay`. | S |
| M2 | P2 | No icons, while the shelf top bar is icon-led; Windows 11 menus have 16 px icons. | Optional lucide icons, 16 px, `text-ant-secondary`. **(eye, PC)** | S |

## 5. Preferences

| # | P | Defect | Fix | Effort |
|---|---|---|---|---|
| ✅ slice 6 · P1 | ✅ slice 6 · P0 | Switches have no accessible name (screen readers read "switch, on"). | `aria-labelledby` on each control pointing to its row title. | S |
| ✅ slice 6 · P2 | ✅ slice 6 · P1 | Selected sidebar item has a coral bar on its **right** edge inside the pill. | Fill only (tinted coral at 12 %, text `text-ant-text`), no bar. | S |
| P3 | ✅ slice 6 · P1 | Noise: "12 impostazioni" pill in the header, "8 elementi" pill in every group header, the group title repeats the tab name, one 16 px icon per row. | Drop the counters, drop the group header when a tab has one group, drop row icons (keep the sidebar ones). | M |
| P4 | ✅ slice 6 · P1 | Every row has a caption, most saying "Se disattivato, …". | Keep captions only where the effect is not obvious; rewrite the rest (cs-i18n, ×3 locales). | M |
| P5 | P2 | Unit addons mix case ("Giorni", "elementi", "ore") and widths. | Lowercase units, same input width. | S |
| P6 | ✅ slice 6 · P2 | Icon-only buttons in Dati (open / change / reset folder) have no visible label. | Tooltip on each; reset as text button. | S |
| P7 | P2 | Storage meter "341 MB / 1.0 GB": decimal point in Italian, and the 1 GB scale is arbitrary. | Locale number; show only the used size + a bar relative to the disk or no bar. | S |
| P8 | P2 | The page fades in slowly (still at ~50 % after 2–3 s in the browser pane). **(eye)** | Check on the release build; target ≤ 200 ms. | S |
| P9 | P2 | Sidebar logo top-left may sit under the traffic lights. **(eye)** | Check on macOS. | S |

## 6. Onboarding

| # | P | Defect | Fix | Effort |
|---|---|---|---|---|
| O1 | ✅ slice 7 · P1 | Feature card titles wrap ("Cattura / automatica", "Ricerca / istantanea") next to their icon while "Riuso veloce" fits: three cards with different title heights and body baselines. | Icon above the title (stacked), titles on one line, equal card heights. | S |
| O2 | P2 | Large empty band between the cards and the CTA. | Center the block vertically, or move the CTA under the cards. | S |

## 7. Cross-cutting

- **Type scale.** Shelf uses 12 / 14 / 16 / 18 px; Preferences 12 / 14 / 16 / 20. Fine, but weights
  vary (titles 600, preview header 500). Keep: 18 / 600 window titles, 16 / 600 card titles,
  14 / 400 body, 12 / 400 meta. Line-height 1.35 (`leading-snug`) for card text, 1.5 for prose.
- **Radii.** Cards 16, ring 21 (16 + 5, concentric: correct), shelf panel 16, preview 8, editor 8,
  menu 8, Preferences cards 8. Proposal: 16 for floating panels (shelf, preview, editor), 8–10
  inside windows.
- **Motion.** Shelf open is native (window moves) **(eye)**; cards cascade 240 ms with
  `motion-reduce` ✓; ring slide respects reduced motion ✓; preview does not (V5).
- **Localization of numbers.** `formatBytes` and the "×" / "x" mix (V3, P7).

## Proposed slices (one commit each, user looks after each)

1. ✅ **UnoCSS scans `src/**/*.ts`** (S1): onboarding icon and storage meter colors.
2. ✅ **One meaning for coral** (S2, S6, S12): selection ring language for single and multi, pinned
   badge only, count pill moved.
3. ✅ **Card geometry and contrast** (S3, S4, S9, S10, S13; S11 square cards: user decides by eye) + a softer copy sound (user request).
4. ✅ **Empty and loading states** (S5, S8, V1).
5. ✅ **Preview window** (V2–V6, V8; P7's decimal mark too).
6. ✅ **Preferences calm-down** (P1–P4, P6; P7 decimals in slice 5; P5 unit case left).
7. ✅ **Editor + onboarding + menu details** (E1, E2, O1, M1; E3 was already there; O2, E4, M2 left).
8. ✅ **Focus rings and hairlines** (S16, S17, S18): coral `:focus-visible` ring for keyboard focus
   only (none on mouse focus or text fields), single hairline edge on the shelf panel and cards
   (the inset top highlight drew a double line). Copy sound: macOS plays the system sound
   "Bottle" through `NSSound` (user's pick by ear, 2026-11-14; no Apple file in the repo); Windows
   keeps the soft tick until it is picked on the PC.

Windows (acrylic, WebView2, context menu window) cannot be seen on the Mac: slices stay
platform-neutral; ROADMAP lists what the PC must look at.
