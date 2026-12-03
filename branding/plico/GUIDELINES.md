# Plico · Brand guidelines

Version 1.0 — 10 November 2026

## Idea and construction

Plico gathers what you copy and makes it easy to find again. The mark is a wide sheet / ribbon
folded into an S: a peach-cream top face, an orange middle fold, a coral lower return. The tail
turns back to the left and fades into the graphite background. Do not add arrows, clipboards or
extra sheets to the mark.

The master is a vector reconstruction of the approved Plico concept, refined during review. It
keeps the curves and proportions of the concept without the photographic grain of the render. The
final shadow uses real transparency, not an opaque black triangle. Gradients stay editable, with
no embedded images or raster filters.

## Assets and backgrounds

| Use | Asset |
| --- | --- |
| App, Dock, taskbar, main marketing | `svg/plico-master.svg` / dark PNGs |
| Light backgrounds, restrained presentations | `svg/plico-light.svg` / light PNGs |
| Mark without the tile, on graphite | `svg/plico-mark.svg` |
| Print, vinyl, a single ink | `svg/plico-mono-black.svg` or `plico-mono-white.svg` |
| Small sizes or reproductions without gradients | `svg/plico-flat.svg` |
| Menu bar / system tray | `icons/tray/` with the transparent glyph |
| Full logo with the name | `svg/plico-lockup-light.svg` on light; `plico-lockup-dark.svg` on dark |

The light / dark suffixes of wordmarks and lockups name the **target background**. The main app
icon stays dark even in a light interface. The light variant is deliberately monochrome to avoid
cream on cream.

The fading tail is a detail of the color master. The monochrome variants leave it out: they must
read as two shapes separated by a small gap, without relying on light. The tray glyph is framed
tighter than the app icon to make better use of the few pixels available.

## Proportions and space

Master canvas 1024 × 1024. Tile from (64, 64) to (960, 960), radius 232. The outer margin is
transparent. Do not add a second tile or a second rounded mask to exports that already have one.

Leave at least 1/8 of the tile width as clear space around the logo in editorial material. Do not
scale the standalone mark below 16 px; use the PNG of the exact size. For the wordmark with the
mark, the recommended minimum width is 152 px. The tagline is optional: leave it out when it no
longer reads.

Do not distort, rotate or mirror the logo. Do not change the ratio between cream and coral. Do not
add outlines, glows or extra drop shadows. Do not make the tail opaque black: it must fade into
the background. On photos, use the dark tile or a monochrome variant with enough contrast.

## Palette and contrast

| Color | HEX | Role |
| --- | --- | --- |
| Ink | `#141519` | Deep background, text on light |
| Graphite | `#202126` | Dark surfaces |
| Cream | `#FFE4D2` | Top face of the mark |
| Peach | `#EFC5AD` | Cream curve |
| Coral | `#FF9563` | Orange fold, accent on dark |
| Coral shadow | `#EE5E35` | Ribbon return |
| Paper | `#F6F3EF` | Light background, text on dark |
| Accent light | `#AD3D26` | Links and text accents on light |

`tokens/palette.json` is the source of the CSS / TS tokens. The SVG master also keeps the
intermediate gradient tints, editable in its `defs`. When a main color changes, update both the
master and the palette and regenerate.

Brand colors are not automatically accessible text colors. Use the semantic tokens: dark text on
Paper, Paper on Ink; Coral with Ink as button text; Accent light with white text.
`scripts/verify.py` checks at least 4.5:1 for the declared semantic text and accent pairs. Avoid
white text on the light coral of the logo.

## Typography and voice

Product name: **Plico**; PLICO is allowed in titles and brand references. Tagline:
**Gather. Recall.**

The included wordmark is dedicated vector lettering with no font dependency. It is not a
distributable font. In material and in the interface use a system sans: SF Pro on macOS, Segoe UI
on Windows; `system-ui, -apple-system, "Segoe UI", sans-serif` on the web. No Apple or Microsoft
font is shipped in the kit.

Restrained hierarchy: semibold titles, regular text, tabular numbers. Plenty of space, one coral
accent at a time. The voice is short, useful and precise; avoid promises about sync, AI or
security that are not actually implemented.

## Mac, Windows and web

- macOS: the ICNS and the iconset include Retina representations up to 1024 px. The menu bar uses
  the black glyph as a template image (the app sets the template flag).
- Windows: multi-frame ICO from 16 to 256 px. The system tray uses the dedicated white / black
  files depending on the taskbar background; check the normal and high-contrast states in the app
  before a release.
- Web: use the SVG favicon, ICO and PNG fallbacks, the apple-touch icon and the manifest. Manifest
  paths are relative to the favicon folder: copy the whole folder or adapt them together.

`README.md` lists where the app picks up each asset.
