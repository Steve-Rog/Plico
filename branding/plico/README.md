# Plico — Gather. Recall.

Brand identity kit for macOS and Windows. The master follows the approved concept: a rounded
graphite tile, a folded peach-cream sheet, coral orange and a lower tail that fades into the
background. Every file of the kit lives in `branding/plico/`.

![Plico brand board](preview/brand-board.png)

## Contents

| Path | Contents |
| --- | --- |
| `svg/plico-master.svg` | Editable 1024 × 1024 master; curves and gradients, no bitmaps |
| `svg/` | Dark, light, flat, transparent mark, black/white mono, two wordmarks and two lockups |
| `icons/png/{dark,light}/` | 12 RGBA PNGs per theme: 16, 20, 24, 32, 40, 48, 64, 96, 128, 256, 512, 1024 px |
| `icons/macos/Plico.iconset/` | 10 representations: 16, 32, 128, 256, 512 pt at 1× and 2× |
| `icons/macos/plico.icns` | ICNS container with 11 PNG representations, up to 1024 px |
| `icons/windows/plico.ico` | 9 frames: 16, 20, 24, 32, 40, 48, 64, 128, 256 px |
| `icons/tray/` | 22 transparent PNGs, black/white at 16, 18, 20, 22, 24, 32, 36, 40, 44, 48, 64 px; 2 ICOs with 7 frames |
| `favicon/` | SVG, ICO 16/32/48, PNG 16/32/48/192/512, apple-touch 180, manifest |
| `tokens/` | Source palette as JSON, CSS variables and a TypeScript constant with semantic themes |
| `preview/` | 1600 × 1200 SVG/PNG board, its template and an offline HTML page |
| `GUIDELINES.md` | Construction, colors, typography, spacing, correct use and integration |
| `scripts/` | Export, verification and pinned dependencies |
| `manifest.json` | Size and SHA-256 of every file in the kit, except the manifest itself |

`plico-master.svg`, the two `plico-wordmark-*.svg`, `tokens/palette.json` and
`preview/board-template.svg` are the graphic sources; every other graphic asset is generated. To
look at the kit, open `preview/index.html` or `preview/brand-board.png`.

## Where the app uses it

- App icons: `pnpm build:icon` (`scripts/buildIcon.ts`) runs `tauri icon` on
  `src-tauri/assets/logo.png` (the 1024 px dark PNG) and then copies `icons/windows/plico.ico` and
  `icons/macos/plico.icns` into `src-tauri/icons/`.
- In-app logo and favicon: `public/logo.png` (512 px dark PNG) and `public/favicon.ico`.
- Tray: macOS uses `src-tauri/assets/tray-mac.ico` (`icons/tray/plico-black.ico` as a template
  image); Windows uses the frames in `src-tauri/assets/tray/`, built from `svg/plico-mark.svg` by
  `scripts/assets/build-tray-icons.ps1`.
- Accent colors: `src/constants/brand.ts` mirrors `tokens/palette.json`.

When an asset of the kit changes, regenerate the kit and then copy it to those places again.

## Regenerating

With Python 3.9 or later, from the repository root:

```sh
python3 -m venv /tmp/plico-brand-venv
/tmp/plico-brand-venv/bin/python -m pip install -r branding/plico/scripts/requirements.txt
/tmp/plico-brand-venv/bin/python branding/plico/scripts/export.py
/tmp/plico-brand-venv/bin/python branding/plico/scripts/verify.py
```

From another folder, use absolute paths to the scripts. On Windows use `py -m venv .venv-plico`
and `.venv-plico\Scripts\python.exe` instead of `/tmp/plico-brand-venv/bin/python`. Keep the
virtual environment outside the kit folder and never commit it.

resvg and Pillow are pinned so the icons are reproducible. The exporter needs no Node, Tauri, API
key, network access or `iconutil`; the network is only needed to install the dependencies the
first time. It writes only inside the kit folder. The board captions use the system Arial, so
their rendering can vary between machines; the master, icons and wordmarks depend on no installed
font.

Optional native ICNS check on macOS:

```sh
iconutil -c iconset branding/plico/icons/macos/plico.icns -o /tmp/Plico-check.iconset
```

## Using the tokens

Import `tokens/palette.css` in material that should follow the brand. Primitive tokens use the
`--plico-` prefix; the semantic aliases are turned on by `data-plico-theme="dark"` or `"light"`.
The TypeScript file exports `plico` and the `PlicoColor` type. The kit does not inject these
tokens into the app by itself.

## Checks

See `VALIDATION.md` for the checks that were run on the kit and their limits.
