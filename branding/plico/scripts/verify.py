#!/usr/bin/env python3
"""Verify delivered icon containers, vector safety, tokens and inventory hashes."""
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import xml.etree.ElementTree as ET
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
NS = '{http://www.w3.org/2000/svg}'


def contrast(a, b):
    """Return WCAG relative luminance contrast of two opaque sRGB colors."""
    def luminance(color):
        values = [int(color[i:i+2], 16) / 255 for i in (1, 3, 5)]
        linear = [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in values]
        return sum(v * weight for v, weight in zip(linear, [.2126, .7152, .0722]))
    x, y = sorted([luminance(a), luminance(b)])
    return (y + .05) / (x + .05)


def verify_ico(path, expected):
    image = Image.open(path)
    assert image.format == 'ICO', path
    assert image.ico.sizes() == {(s, s) for s in expected}, path
    for size in image.ico.sizes():
        frame = image.ico.getimage(size).convert('RGBA')
        assert frame.size == size and frame.getextrema()[3][1] > 0, (path, size)


def main():
    manifest = json.loads((ROOT / 'manifest.json').read_text())
    actual = {p.relative_to(ROOT).as_posix() for p in ROOT.rglob('*')
              if p.is_file() and p.name != 'manifest.json' and '__pycache__' not in str(p)}
    assert actual == set(manifest), 'Manifest missing or stale entries'
    for path, entry in manifest.items():
        data = (ROOT / path).read_bytes()
        assert len(data) == entry['bytes'], path
        assert hashlib.sha256(data).hexdigest() == entry['sha256'], path
    pngs = list(ROOT.rglob('*.png'))
    for path in pngs:
        with Image.open(path) as image:
            image.load()
            assert image.format == 'PNG' and image.mode in ('RGBA', 'RGB'), path
            if path.name == 'brand-board.png':
                assert image.size == (1600, 1200), path
                continue
            assert image.mode == 'RGBA', path
            assert image.getpixel((0, 0))[3] == 0, path
            assert image.getextrema()[3][1] > 0, path
            match = re.search(r'-(\d+)\.png$', path.name)
            if match:
                assert image.size == (int(match[1]), int(match[1])), path
    for theme in ('dark', 'light'):
        assert len(list((ROOT / f'icons/png/{theme}').glob('*.png'))) == 12
    iconset = ROOT / 'icons/macos/Plico.iconset'
    for points in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            suffix = '@2x' if scale == 2 else ''
            with Image.open(iconset / f'icon_{points}x{points}{suffix}.png') as image:
                assert image.size == (points * scale, points * scale)
    verify_ico(ROOT / 'icons/windows/plico.ico', [16, 20, 24, 32, 40, 48, 64, 128, 256])
    verify_ico(ROOT / 'favicon/favicon.ico', [16, 32, 48])
    for theme in ('black', 'white'):
        verify_ico(ROOT / f'icons/tray/plico-{theme}.ico', [16, 20, 24, 32, 40, 48, 64])
    data = (ROOT / 'icons/macos/plico.icns').read_bytes()
    assert data[:4] == b'icns' and struct.unpack('>I', data[4:8])[0] == len(data)
    offset = 8
    expected = {'icp4':16,'icp5':32,'icp6':64,'ic07':128,'ic08':256,'ic09':512,
                'ic10':1024,'ic11':32,'ic12':64,'ic13':256,'ic14':512}
    seen = set()
    while offset < len(data):
        kind = data[offset:offset+4].decode('ascii')
        length = struct.unpack('>I', data[offset+4:offset+8])[0]
        assert length > 8 and offset + length <= len(data)
        assert kind in expected and kind not in seen
        with Image.open(io.BytesIO(data[offset+8:offset+length])) as image:
            image.load()
            assert image.size == (expected[kind], expected[kind])
        seen.add(kind); offset += length
    assert offset == len(data) and seen == set(expected)
    svgs = list(ROOT.rglob('*.svg'))
    for path in svgs:
        root = ET.parse(path).getroot()
        ids = [e.get('id') for e in root.iter() if e.get('id')]
        assert len(ids) == len(set(ids)), f'Duplicate SVG IDs: {path}'
        for element in root.iter():
            assert element.tag.split('}')[-1] not in ('script', 'foreignObject', 'image'), path
            for name, value in element.attrib.items():
                assert not name.lower().startswith('on'), path
                for target in re.findall(r'url\(#([^)]+)\)', value):
                    assert target in ids, (path, target)
    palette = json.loads((ROOT / 'tokens/palette.json').read_text())
    css = (ROOT / 'tokens/palette.css').read_text()
    typescript = (ROOT / 'tokens/palette.ts').read_text()
    for name, value in palette['colors'].items():
        assert f'--plico-{name}: {value};' in css
        assert json.dumps(value) in typescript
    for theme, values in palette['themes'].items():
        colors = palette['colors']
        for foreground, background in [('text','background'), ('muted','background'),
                                       ('accent','background'), ('on-accent','accent')]:
            ratio = contrast(colors[values[foreground]], colors[values[background]])
            assert ratio >= 4.5, (theme, foreground, background, ratio)
    web = json.loads((ROOT / 'favicon/site.webmanifest').read_text())
    for icon in web['icons']:
        with Image.open(ROOT / 'favicon' / icon['src']) as image:
            assert f'{image.width}x{image.height}' == icon['sizes']
    print(f'PASS: {len(manifest)} indexed files; {len(pngs)} PNGs; {len(svgs)} SVGs; '
          '4 ICOs; 11 ICNS chunks; tokens and semantic contrast >= 4.5:1.')


if __name__ == '__main__':
    main()
