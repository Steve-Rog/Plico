# Shelf glass: why it looks muddy and how to fix it

Research and design options for the shelf material (November 2026). The problem: what lies
behind the bottom shelf bleeds into the cards and their text, so the shelf looks muddy and is hard
to read. Sections 1–4 describe the shelf before the fix; section 5 is what shipped.

## 1. The shelf before the fix

| Layer | macOS | Windows 11 |
| --- | --- | --- |
| Window | `transparent: true` (`tauri.conf.json`, `macOSPrivateApi`), NSPanel via `tauri-nspanel`, contentView layer radius 16 | `transparent: true`, non-focusable popup (`focusable: false` → `WS_EX_NOACTIVATE`) |
| Native material | **none** (`window/macos.rs` applies no vibrancy) | `Effect::Acrylic` (`window/windows.rs::apply_shelf_backdrop`) + DWM round corners |
| Panel (`.shelf-panel`) | paper `rgba(246,243,239,0.5)` / ink `rgba(20,21,25,0.42)` | same, flush (no frame) |
| Cards (`.shelf-card`) | type tint 32 → 10 % fading to white 55 % (light) / **white 5 %** (dark), `backdrop-filter: blur(18px) saturate(1.4)` | same |
| Chips, search (`.shelf-glass`) | white 45 % / 10 % | same |

**Root cause on macOS (verified in code).** Nothing blurs the desktop. CSS `backdrop-filter` in a
WKWebView only samples the page's own layers, never what lies behind the window, so the cards'
blur only blurs the flat panel tint. The result: the desktop shows through **sharp**, under a 42 %
ink or 50 % paper veil, and in dark mode the lower half of every card is only 5 % white on top of
that. Text sits on a sharp, busy picture with roughly half its contrast gone. The comment on
`.shelf-panel` ("the window's native blur shows through") is true only on Windows.

**Windows (hypothesis, to check on the PC).** On Windows 11 22H2+ `apply_acrylic` sets
`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW` (system Desktop Acrylic). DWM draws a system
backdrop as a flat solid fallback color while it considers the window inactive, and a
`WS_EX_NOACTIVATE` window is never active. PowerToys (microsoft/PowerToys#50494) and others hit
exactly this and fixed it by sending `WM_NCACTIVATE(TRUE)` to the window, which marks only the
frame / backdrop as active (no focus, no foreground change). So on the PC the shelf is probably
either flat (no bleed, but no glass either) or blurred only after a click; ROADMAP M3 already lists
"acrylic stays blurred while inactive" as open. The system backdrop ignores the tint color passed
to `apply_acrylic`; its tint follows the window's light / dark mode
(`DWMWA_USE_IMMERSIVE_DARK_MODE`, which Tauri's `setTheme` sets: `useAppTheme.ts` already calls
it). In a VM every backdrop is the fallback: check on real hardware.

## 2. How Apple keeps text legible on glass

**NSVisualEffectView** (macOS 10.10+) is the classic material. What matters for the shelf:

- `blendingMode = .behindWindow`: blurs what is behind the window (desktop, other apps). This is
  what the shelf lacks. `.withinWindow` would blur only our own content.
- `state`: `.followsWindowActiveState` (default) renders the *inactive* look (flat, desaturated)
  whenever the window is not key in an active app. Plico's shelf is a non-activating panel of an
  app that is never active, and it resigns key around pastes: it must be **`.active`**.
- Materials are semantic and adapt to the window's `NSAppearance` (light / dark, already synced by
  `setTheme`). Relevant ones, from thinnest to densest look:
  - `.popover` / `.menu`: light, bright blur with strong saturation (menus, popovers).
  - `.hudWindow`: dense, darker HUD blur; the most legible over busy pictures.
  - `.sidebar`: Finder-sidebar blur, medium.
  - `.underWindowBackground` / `.windowBackground`: near-opaque window chrome, little see-through.
  - `.fullScreenUI`: strong blur for full-screen overlays (Launchpad-like).
- `isEmphasized` only changes selection tinting in sidebars; not useful here.
- *Vibrancy* (text drawn by AppKit with `NSAppearance.vibrant*`, blending its color with the
  material) only applies to native views. Web text in a WKWebView cannot be vibrant; it is ordinary
  text over the material. That is why the content surfaces must carry the contrast.

**Liquid Glass** (macOS 26+, available here: macOS 27.0.1): `NSGlassEffectView` with
`contentView`, `cornerRadius`, `tintColor`, `style` (`.regular` / `.clear`), and
`NSGlassEffectContainerView` for groups. Apple says to put content *inside* `contentView` so AppKit
can apply its legibility treatment, and not to use the glass view as a sibling behind content
(WWDC25 "Build an AppKit app with the new design"). Liquid Glass is meant for the *control layer*
floating over content (toolbars, sidebars, search bars), with a lensing, lighter blur; a shelf full
of cards is content. Using it would mean reparenting Tauri's WKWebView into a glass view's
`contentView`, under `tauri-nspanel`'s class swap and wry's own layout: high risk for a look that
is by design *more* see-through. Kept as a later experiment, not recommended now.

**What the apps the user knows do (from their UI, not their code):**

- **Paste**: blurred, saturated material behind the whole shelf; **cards are opaque** (white /
  graphite) with a solid colored header. The busy wallpaper never reaches the text.
- **Raycast**: a dense material plus a strong tint: the window reads as ~90 % solid; only a hint
  of the wallpaper's color comes through.
- **Spotlight / Control Center**: heavy blur + saturation + a tint layer; text is either vibrant
  (native) or on opaque-enough tiles (Control Center modules).

The common rule: **strong native blur + saturation + a tint layer, and content surfaces opaque
enough that contrast does not depend on what is behind.** See-through is for the frame, not for
the text.

## 3. Tauri options

- `WebviewWindow::set_effects(EffectsBuilder::new().effect(Effect::HudWindow)
  .state(EffectState::Active).radius(16.0).build())`. On macOS Tauri calls
  `window_vibrancy::apply_vibrancy` (window-vibrancy 0.6, already in the tree): an
  `NSVisualEffectView` with `.behindWindow`, the given state and corner radius, added to the
  window's content view **below** the webview, autoresizing. No new dependency.
  - **NSPanel**: `to_panel` swaps the window's class but keeps its content view, so the effect
    view survives; apply it in `setup_clipboard_panel` after the panel is configured.
  - **Rounded corners**: `set_corner_radius(16)` on the panel only rounds the content layer (no
    `masksToBounds`), so the effect view needs its own radius (`.radius(16.0)`, same value as
    `rounded-4` on `.shelf-panel`).
  - **Slide motion**: the effect view is part of the window and moves with it; the window server
    re-blurs live, so the native slide (`macos_slide.rs`) is unaffected. The fade (Reduce motion,
    screen below) fades the window's alpha, material included.
  - **Theme**: the material follows the window's appearance, which `setTheme` already sets.
  - **Cost**: one composited blur by the window server, cheaper than 6–8 CSS `backdrop-filter`
    cards; with a native material the cards' CSS blur is useless (it blurs a flat surface) and can
    go, which also answers the M6 "per-card blur cost" item.
- Windows: `Effect::Acrylic` (Desktop Acrylic, see-through, blurred), `Effect::Mica` (samples only
  the *wallpaper*, opaque-looking, meant for main windows; no see-through of other apps),
  `Effect::Tabbed` (Mica Alt, darker). `EffectState` is macOS-only. For a transient overlay like
  the shelf Acrylic is the right one; it needs the `WM_NCACTIVATE(TRUE)` fix above to stay blurred
  while not active.

## 4. Design options

Plico identity to keep: coral / deep coral accent on
ink (dark) / paper (light), cards tinted by content type (`--card-tint` from
`TYPE_HEADER_COLORS`), coral-glass pills, frosted chips.

### A. Native material + denser tint + solid-ish cards (recommended)

Native `.hudWindow` (or `.popover`) material behind the whole panel, `.active`; panel tint ink
~0.55 / paper ~0.6 on top so the brand color dominates the wallpaper's; cards ~90–94 % opaque
paper / graphite with the type tint kept as a header-to-body gradient over that solid base; no CSS
`backdrop-filter` on cards; chips and search ~70 %.

- Busy wallpaper: text always on a near-solid surface; the frame shows a soft blur of the
  wallpaper's colors only. Bright / white page: the paper tint keeps the frame calm; dark page: ink.
- Identity: kept (tint per type, coral pills); cards read like Paste's, the frame like macOS.
- Cost: S (one Rust call per platform + CSS values). Risk: low; window-vibrancy is Tauri's own
  path. Windows: same CSS; acrylic needs the `WM_NCACTIVATE` fix, checked on the PC.

### B. Native material + tinted glass cards with a contrast floor

Same native material; cards stay glass but with an opaque floor (e.g. paper 75 % / graphite 70 %
under the tint) so the bottom of a card is never thinner than the floor; keep a light CSS blur.

- Busy wallpaper: blurred colors still move under the cards, readable but livelier; dark text on a
  bright red / blue wallpaper patch is the weakest case. White / dark pages: fine.
- Identity: the most "glass" of the three, closest to the earlier design-polish direction.
- Cost: S. Risk: medium for legibility (depends on the wallpaper); CSS blur cost stays.

### C. Opaque panel, subtle gradient, no see-through

No native material; the panel is solid ink / paper with a soft vertical gradient and the warm rim;
cards as today but over a solid base.

- Legibility: best and predictable everywhere. Identity: coral and type tints stay, but the shelf
  no longer feels like part of the desktop (no glass at all).
- Cost: XS (CSS only), no platform risk, same on both platforms; loses the Paste / macOS feel.

**Recommendation: A**, with the material (`.hudWindow` vs `.popover`) picked by eye; B as the
fallback if A feels too flat; C only if native materials misbehave on one platform.

## 5. Prototype and decision

A test-only lab (`PLICO_GLASS_LAB=1`, ⌃⌥⌘G) cycled the shelf through A · hudWindow, A · popover,
B · hudWindow, C and today's look on a release build, over a colorful busy page, a white page and a
dark page. **B was chosen**: the glassy one.

Lab caveat, found afterwards: with the Tauri version used in the lab, the first macOS material
stayed under later variants after `set_effects(None)`. B was seen as designed
(`.hudWindow` + B's CSS); "A · popover", "C" and "today" had `.hudWindow` under them too, so
popover vs hudWindow was never really compared. The lab code is gone; the shipped code applies the
material once. Tauri 2.12.7 clears macOS effects when passed `None` and replaces existing effects
when applying new ones.

What shipped (variant B):

- macOS: `window/macos.rs::apply_hud_material`: `.hudWindow`, state `.active`, radius
  16 (`CLIPBOARD_PANEL_CORNER_RADIUS`, also the panel's corner radius), applied once in
  `setup_clipboard_panel`. Paste Stack and the text editor use the same material with radius 14
  and their own CSS tints. Both floating windows use an opaque background on Windows.
- Windows: `window/windows.rs::keep_shelf_backdrop_active`: `WM_NCACTIVATE(TRUE)` through
  `DefWindowProcW` on the window's thread after each show (called directly, not sent, because tao
  turns a received `WM_NCACTIVATE` into a focus event); `backdrop_subclass_proc`, a window subclass
  installed with the acrylic, lets each real deactivation through (tao still sees the focus loss)
  and then marks the backdrop active again, so editing in the shelf or opening the text editor
  does not leave it flat. Known gap: changing Plico's theme while the shelf is open runs tao's own
  title-bar refresh (`DefWindowProcW` TRUE then FALSE, past the subclass): flat until the next
  show.
- CSS: `.shelf-panel` paper 0.5 / ink 0.46; `.shelf-card` type tint (30 → 10 % light, 42 → 12 %
  dark) over an opaque floor (white 0.72 / slate `#292A30` 0.68); the cards' `backdrop-filter`
  removed (it only blurred the flat panel). Chips and search unchanged.

## 6. Windows checks on the PC (after the implementation)

1. Shelf open without clicking it: acrylic blurred (not a flat color), light and dark theme.
2. After typing to search, after a paste with the shelf pinned, after the text editor closes: still
   blurred.
3. Cards and text readable over a busy wallpaper, a white page and a dark page.
4. No change in focus behavior: the target app keeps focus, paste lands there; no title-bar or
   frame flash when the shelf opens (the `WM_NCACTIVATE` call paints the non-client area); with
   Settings → Personalization → Colors → "Show accent color on title bars and window borders" on,
   no accent border around the shelf.
5. If the acrylic is still flat: log `keep shelf acrylic active failed`, then try sending the
   message once after `DwmFlush`, or Mica / Tabbed as a fallback (opaque-looking, wallpaper only).
