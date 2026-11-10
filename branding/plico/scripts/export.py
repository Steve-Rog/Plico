#!/usr/bin/env python3
"""Export the PLICO identity from its editable SVG master; no product writes."""
import copy
import hashlib
import io
import json
import re
from pathlib import Path
import struct
import xml.etree.ElementTree as ET

import resvg_py
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
NS = '{http://www.w3.org/2000/svg}'
ET.register_namespace('', NS[1:-1])
SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256, 512, 1024]


def write(path, data):
    """Write only within this identity's directory."""
    target = ROOT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(data.encode() if isinstance(data, str) else data)


def svg_bytes(root):
    return ET.tostring(root, encoding='utf-8', xml_declaration=False)


def raster(svg, size):
    root = ET.fromstring(svg)
    root.set('width', str(size))
    root.set('height', str(size))
    return resvg_py.svg_to_bytes(svg_string=svg_bytes(root).decode())


def variant(master, *, mono=None, tile=True):
    """Flatten fold faces for monochrome, preserving the two ribbon silhouettes."""
    root = copy.deepcopy(master)
    if not tile:
        root.remove(root.find(f'{NS}g[@id="tile-background"]'))
    if mono:
        for group in root.findall(f'.//{NS}g'):
            for path in list(group):
                if path.tag != f'{NS}path':
                    continue
                if path.get('id', '').endswith('-front'):
                    path.set('fill', mono)
                    if path.get('id') == 'coral-front':
                        path.set('d', 'M431 274L520 309C531 313 537 319 537 328V406C537 423 532 432 516 442L494 454C482 461 475 463 462 457L285 387C273 382 267 376 267 363C267 349 281 341 300 332Z')
                    if path.get('id') == 'cream-front':
                        path.set('d', 'M267 353V249C267 230 274 219 293 210L458 144C482 133 497 141 497 174V203C497 228 488 241 464 250L300 322C280 331 267 338 267 353Z')
                else:
                    group.remove(path)
    return root


def ico(svg, sizes):
    """Store a genuine multi-frame ICO; Pillow supplies Windows mask metadata."""
    source = Image.open(io.BytesIO(raster(svg, 256))).convert('RGBA')
    out = io.BytesIO()
    source.save(out, format='ICO', sizes=[(s, s) for s in sizes])
    return out.getvalue()


def export():
    master = ET.parse(ROOT / 'svg/plico-master.svg').getroot()
    dark = svg_bytes(master)
    write('svg/plico-dark.svg', dark)
    write('svg/plico-mark.svg', svg_bytes(variant(master, tile=False)))
    for name, color in [('black', '#141519'), ('white', '#FFFFFF')]:
        write(f'svg/plico-mono-{name}.svg', svg_bytes(variant(master, mono=color, tile=False)))
    light = variant(master, mono='#202126')
    light.find(f'.//{NS}rect').set('fill', '#F6F3EF')
    rim = light.find(f'.//{NS}rect[@stroke]')
    rim.set('stroke', '#141519'); rim.set('stroke-opacity', '.08')
    write('svg/plico-light.svg', svg_bytes(light))
    flat = copy.deepcopy(master)
    flat.find(f'.//{NS}rect').set('fill', '#202126')
    for path in flat.findall(f'.//{NS}path'):
        identifier = path.get('id', '')
        if identifier == 'cream-front':
            path.set('fill', '#FFE4D2')
        elif identifier == 'coral-front':
            path.set('fill', '#EE5E35')
        elif identifier == 'coral-fold':
            path.set('fill', '#FF9563')
    flat.find(f'.//{NS}rect[@stroke]').set('stroke', '#34323C')
    flat_mark = flat.find(f'.//{NS}g[@id="mark"]')
    flat_mark.remove(flat_mark.find(f'{NS}g[@id="ribbon-tail"]'))
    for group in flat.findall(f'.//{NS}g'):
        for child in list(group):
            if child.get('id', '').endswith('-edge'):
                group.remove(child)
    write('svg/plico-flat.svg', svg_bytes(flat))
    light_svg = svg_bytes(light)
    for theme, svg in [('dark', dark), ('light', light_svg)]:
        for size in SIZES:
            write(f'icons/png/{theme}/plico-{size}.png', raster(svg, size))
    # Apple iconset: ten named 1x/2x representations including Retina 1024.
    for points in [16, 32, 128, 256, 512]:
        for scale in [1, 2]:
            suffix = '@2x' if scale == 2 else ''
            write(f'icons/macos/Plico.iconset/icon_{points}x{points}{suffix}.png', raster(dark, points * scale))
    # Modern ICNS PNG chunks. No host-specific iconutil dependency is needed.
    chunks = []
    for kind, size in [('icp4', 16), ('icp5', 32), ('icp6', 64), ('ic07', 128),
                       ('ic08', 256), ('ic09', 512), ('ic10', 1024),
                       ('ic11', 32), ('ic12', 64), ('ic13', 256), ('ic14', 512)]:
        png = raster(dark, size)
        chunks.append(kind.encode() + struct.pack('>I', len(png) + 8) + png)
    body = b''.join(chunks)
    write('icons/macos/plico.icns', b'icns' + struct.pack('>I', len(body) + 8) + body)
    write('icons/windows/plico.ico', ico(dark, [16, 20, 24, 32, 40, 48, 64, 128, 256]))
    # Template/tray variants are transparent single-color silhouettes, never app tiles.
    for name, color in [('black', '#000000'), ('white', '#FFFFFF')]:
        tray = variant(master, mono=color, tile=False)
        tray.set('viewBox', '208 160 624 704')
        svg = svg_bytes(tray)
        for size in [16, 18, 20, 22, 24, 32, 36, 40, 44, 48, 64]:
            write(f'icons/tray/plico-{name}-{size}.png', raster(svg, size))
        write(f'icons/tray/plico-{name}.ico', ico(svg, [16, 20, 24, 32, 40, 48, 64]))
    write('favicon/favicon.svg', dark)
    write('favicon/favicon.ico', ico(dark, [16, 32, 48]))
    for size in [16, 32, 48, 192, 512]:
        write(f'favicon/favicon-{size}.png', raster(dark, size))
    write('favicon/apple-touch-icon.png', raster(dark, 180))
    write('favicon/site.webmanifest', json.dumps({
        'name': 'PLICO', 'short_name': 'PLICO', 'display': 'standalone',
        'background_color': '#141519', 'theme_color': '#202126',
        'icons': [{'src': f'favicon-{s}.png', 'sizes': f'{s}x{s}', 'type': 'image/png',
                   'purpose': 'any'} for s in [192, 512]]}, indent=2) + '\n')
    palette = json.loads((ROOT / 'tokens/palette.json').read_text())
    css = '/* Generated by scripts/export.py from palette.json. */\n:root {\n'
    for key, value in palette['colors'].items():
        css += f'  --plico-{key}: {value};\n'
    css += '}\n'
    for theme, values in palette['themes'].items():
        css += f'[data-plico-theme="{theme}"] {{\n'
        for key, name in values.items():
            css += f'  --plico-{key}: var(--plico-{name});\n'
        css += '}\n'
    write('tokens/palette.css', css)
    write('tokens/palette.ts', '// Generated by scripts/export.py from palette.json.\n'
          + 'export const plico = ' + json.dumps(palette, indent=2) + ' as const;\n'
          + 'export type PlicoColor = keyof typeof plico.colors;\n')
    for theme, color in [('dark', '#F6F3EF'), ('light', '#141519')]:
        word = ET.parse(ROOT / f'svg/plico-wordmark-{theme}.svg').getroot()
        letters = word.find(f'{NS}g')
        lockup = ET.Element(f'{NS}svg', {'width': '760', 'height': '240', 'viewBox': '0 0 760 240', 'fill': 'none'})
        ET.SubElement(lockup, f'{NS}title').text = 'PLICO'
        icon = copy.deepcopy(master)
        icon.set('width', '240'); icon.set('height', '240')
        lockup.append(icon)
        letters.set('transform', 'translate(294 50)')
        letters.set('fill', color)
        lockup.append(letters)
        write(f'svg/plico-lockup-{theme}.svg', svg_bytes(lockup))
    # Self-contained, offline board; its text is preview-only, never the logo master.
    board = (ROOT / 'preview/board-template.svg').read_text()
    files = {'DARK': 'plico-master.svg', 'LIGHT': 'plico-light.svg',
             'BLACK': 'plico-mono-black.svg', 'WHITE': 'plico-mono-white.svg'}
    occurrence = 0

    def insert_icon(match):
        nonlocal occurrence
        occurrence += 1
        icon = ET.parse(ROOT / 'svg' / files[match.group(1)]).getroot()
        icon.set('width', '100%'); icon.set('height', '100%')
        prefix = f'board-{occurrence}-'
        data = svg_bytes(icon).decode()
        data = re.sub(r'id="([^"]+)"', lambda m: f'id="{prefix}{m.group(1)}"', data)
        return data.replace('url(#', f'url(#{prefix}')

    board = re.sub(r'{{(DARK|LIGHT|BLACK|WHITE)}}', insert_icon, board)
    write('preview/brand-board.svg', board)
    write('preview/brand-board.png', resvg_py.svg_to_bytes(svg_string=board, width=1600, height=1200))
    for path in ROOT.rglob('*'):
        if path.is_file() and path.suffix == '.svg':
            ET.parse(path)
    manifest = {}
    for path in sorted(ROOT.rglob('*')):
        if path.is_file() and path.name != 'manifest.json' and '__pycache__' not in str(path):
            data = path.read_bytes()
            manifest[path.relative_to(ROOT).as_posix()] = {'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}
    write('manifest.json', json.dumps(manifest, indent=2) + '\n')
    print(f'Exported and indexed {len(manifest)} files in {ROOT}')


if __name__ == '__main__':
    export()
