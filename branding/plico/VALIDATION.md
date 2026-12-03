# Kit checks

Run on 10 November 2026, after polishing the fading tail and the monochrome silhouettes.

| Check | Result / evidence |
| --- | --- |
| SVG | Valid XML, unique IDs per document, gradient references resolved, no embedded raster, script or remote resource |
| PNG | 63 images decoded; real sizes checked, including every multi-size name, the Retina iconset and apple-touch 180 |
| Windows ICO | Every frame decoded: app 9, tray 7 per theme, favicon 3 |
| macOS ICNS | Valid header and lengths; 11 PNG chunks decoded and sizes checked per type; native decoding with iconutil succeeded |
| Palette | Valid JSON, consistent CSS / TS values; semantic text/background, muted/background, accent/background and on-accent/accent pairs >= 4.5:1 |
| Export | Full script run with pinned dependencies; a re-export compared by SHA-256 with no change on the same machine |
| Preview | SVG/PNG board and lockups rasterized and inspected; shape, tail, light variant, mono and 16–64 px samples checked |
| Review | Independent reviews of assets, native formats and security; PNG resizing, the tail removal in the flat variant and the preview texts / palette fixed |
| Inventory | `manifest.json` holds bytes and SHA-256 of every file in the kit except itself; `verify.py` checks it is complete and current |

These checks cover the kit on its own. ICO decoding is verified with Pillow. How the icons look in
the running app (Windows taskbar and tray states, macOS Dock and menu bar) is checked when the app
changes, not by these scripts.

The preview is a visual comparison, not a pixel-exact match with the initial render: the master
is vector and leaves out the photographic grain. Icons and wordmarks do not depend on fonts; only
the editorial text of the board can vary with the installed fonts.
