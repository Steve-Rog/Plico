#!/usr/bin/env python3
"""Seeds a Plico data copy with a large history for load tests on macOS and Windows.

Run only on a throwaway copy of an initialized data folder while Plico is stopped.

    python3 scripts/qa/seed-history.py <data_root> <count> [--files-dir DIR] [--seed N]
        [--ocr {pending,skipped}]

Needs Pillow (`python3 -m pip install Pillow`). Image and file OCR is skipped by default.

`<data_root>` is the `prod` folder (it holds `db/clipboard.db` and `resources/`), e.g.
`/tmp/plico-perf/home/Library/Application Support/app.plico/prod`. Mix: ~62% plain text,
~8% HTML, ~15% links, ~3% colors, ~7% images (a few 4K / 8K ones), ~5% files. Links use
`.internal` hosts, which the link-preview policy never fetches, so seeding contacts no site.
Timestamps spread over the last year; the app must be quit while this runs.
"""

import argparse
import hashlib
import json
import os
import random
import sqlite3
import sys
import uuid
from datetime import datetime, timedelta, timezone
from pathlib import Path

from PIL import Image

WORDS = (
    "riunione progetto cliente fattura ordine consegna giovedì venerdì settimana prossima "
    "budget revisione documento bozza contratto firma allegato preventivo spedizione codice "
    "password errore build release versione rapporto vendite marketing campagna obiettivo "
    "meeting project customer invoice order delivery thursday friday next week review draft "
    "contract signature attachment quote shipping release version report sales target "
    "database query index cache latency memory thread window shelf clipboard paste search"
).split()

CODE = [
    "fn main() {{\n    println!(\"{w}\");\n}}",
    "const {w} = await fetch(`/api/{w}`);\nconsole.log({w});",
    "SELECT * FROM {w} WHERE id = ? ORDER BY created_at DESC LIMIT 50;",
    "git checkout -b feat/{w} && git push -u origin feat/{w}",
    "def {w}(x):\n    return [i * 2 for i in range(x)]",
]

APPS = [
    ("com.apple.Safari", "Safari"),
    ("com.google.Chrome", "Google Chrome"),
    ("com.microsoft.VSCode", "Code"),
    ("com.apple.mail", "Mail"),
    ("com.apple.Notes", "Note"),
    ("com.tinyspeck.slackmacgap", "Slack"),
    ("com.apple.finder", "Finder"),
    ("com.apple.Terminal", "Terminale"),
]

FILE_EXTS = ["pdf", "docx", "xlsx", "png", "jpg", "zip", "txt", "key", "mov", "md"]


def platform_and_app_root():
    """Finds the real Tauri app root even when a test uses a throwaway HOME on macOS."""
    if sys.platform == "darwin":
        import pwd

        account_home = Path(pwd.getpwuid(os.getuid()).pw_dir)
        return "macos", account_home / "Library/Application Support/app.plico"
    if sys.platform == "win32":
        local_app_data = os.environ.get("LOCALAPPDATA")
        if not local_app_data:
            sys.exit("LOCALAPPDATA is required to identify the real Plico data folder")
        return "windows", Path(local_app_data) / "app.plico"
    sys.exit("Plico history seeding is supported on macOS and Windows")


def protected_data_roots(app_root):
    """Includes relocated data folders referenced by the real installation's manifests."""
    roots = [app_root.resolve()]
    for environment in ("prod", "dev"):
        manifest_path = app_root / environment / "storage.json"
        try:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        except FileNotFoundError:
            continue
        data_dir = manifest.get("dataDir") if isinstance(manifest, dict) else None
        if isinstance(data_dir, str) and data_dir:
            roots.append(Path(data_dir).resolve())
    return roots


def is_within(path, root):
    """Checks directory identity too, since macOS paths can differ only in case."""
    if path.is_relative_to(root):
        return True
    if not root.exists():
        return False
    return any(parent.exists() and parent.samefile(root) for parent in (path, *path.parents))


def iso(ts):
    """ISO 8601 with microseconds and +00:00, the format Rust's chrono writes."""
    return ts.isoformat(timespec="microseconds")


def sentence(rng, n):
    return " ".join(rng.choice(WORDS) for _ in range(n)).capitalize() + "."


def plain_text(rng):
    roll = rng.random()
    if roll < 0.15:
        return rng.choice(CODE).format(w=rng.choice(WORDS))
    if roll < 0.75:
        return sentence(rng, rng.randint(3, 25))
    if roll < 0.95:
        return "\n\n".join(sentence(rng, rng.randint(15, 40)) for _ in range(rng.randint(2, 8)))
    # A few long documents (tens of KB).
    return "\n\n".join(sentence(rng, 40) for _ in range(rng.randint(80, 200)))


def write_png(images_root, img):
    """Saves a PNG using the hex filename and shard layout expected by ImageStore."""
    tmp = images_root / f".seed-{uuid.uuid4()}.png"
    try:
        img.save(tmp, "PNG", compress_level=1)
        data = tmp.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        origin = (images_root / "origin").resolve()
        shard = origin / digest[:2]
        if shard.resolve().parent != origin:
            sys.exit("refusing to write an image outside the seed image directory")
        shard.mkdir(parents=True, exist_ok=True)
        path = shard / f"{digest}.png"
        if not path.exists():
            tmp.replace(path)
    finally:
        tmp.unlink(missing_ok=True)
    return f"{digest}.png", len(data)


def make_image(rng, index):
    """Mostly screenshot-sized gradients (small PNGs); every 150th is 4K noise, two are 8K."""
    if index in (7, 777):
        w, h = 7680, 4320
    elif index % 150 == 3:
        w, h = 3840, 2160
    else:
        w, h = rng.choice([(800, 600), (1280, 800), (1440, 900), (512, 512)])
    base = Image.linear_gradient("L").resize((w, h))
    color = Image.merge(
        "RGB",
        (
            base,
            base.rotate(90).resize((w, h)),
            Image.new("L", (w, h), rng.randint(0, 255)),
        ),
    )
    if w >= 3840:
        noise = Image.effect_noise((w, h), 60).convert("RGB")
        color = Image.blend(color, noise, 0.35)
    return color, w, h


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("data_root")
    parser.add_argument("count", type=int)
    parser.add_argument("--files-dir", type=Path, help="defaults to seed-files beside data_root")
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--ocr", choices=("pending", "skipped"), default="skipped")
    args = parser.parse_args()

    platform, app_root = platform_and_app_root()
    data_root = Path(args.data_root).resolve()
    db_path = (data_root / "db" / "clipboard.db").resolve()
    images_root = (data_root / "resources" / "clipboard-images").resolve()
    files_dir = (args.files_dir or data_root.parent / "seed-files").resolve()
    protected_roots = protected_data_roots(app_root)
    for path in (data_root, db_path, images_root, (images_root / "origin").resolve(), files_dir):
        if any(is_within(path, root) for root in protected_roots):
            sys.exit("refusing to seed the real Plico data folder; use a copy")
    if not db_path.is_file():
        parser.error("data_root must contain db/clipboard.db from an initialized Plico data folder")

    conn = sqlite3.connect(f"{db_path.as_uri()}?mode=rw", uri=True)
    conn.execute("PRAGMA foreign_keys = ON")
    conn.execute("SELECT ocr_status FROM clipboard_items LIMIT 0")
    images_root.mkdir(parents=True, exist_ok=True)
    files_dir.mkdir(parents=True, exist_ok=True)

    rng = random.Random(args.seed)
    files_pool = []
    for i in range(300):
        name = f"{rng.choice(WORDS)}-{i}.{rng.choice(FILE_EXTS)}"
        path = files_dir / name
        try:
            with path.open("x", encoding="utf-8") as handle:
                handle.write("seed\n")
        except FileExistsError:
            pass
        files_pool.append(str(path))

    now = datetime.now(timezone.utc)
    for app_id, app_name in APPS:
        conn.execute(
            "INSERT OR IGNORE INTO clipboard_apps (id, name, icon_file, platform, created_at, "
            "updated_at) VALUES (?, ?, NULL, ?, ?, ?)",
            (app_id, app_name, platform, iso(now), iso(now)),
        )

    rows = []
    image_index = 0
    for i in range(args.count):
        created = now - timedelta(seconds=rng.randint(60, 365 * 24 * 3600))
        app_id = rng.choice(APPS)[0]
        roll = rng.random()
        kind, sub_kind, width, height, file_types = "text", None, None, None, None
        if roll < 0.62:
            content = plain_text(rng)
            search_text = content
        elif roll < 0.70:
            text = sentence(rng, rng.randint(5, 40))
            content = f"<meta charset='utf-8'><p><b>{text[:20]}</b>{text[20:]}</p>"
            sub_kind, search_text = "html", text
        elif roll < 0.85:
            host = rng.choice(["docs", "wiki", "shop", "news", "git"])
            content = f"https://{host}.example.internal/{rng.choice(WORDS)}/{i}"
            sub_kind, search_text = "url", content
        elif roll < 0.88:
            content = f"#{rng.randint(0, 0xFFFFFF):06X}"
            sub_kind, search_text = "color", content
        elif roll < 0.95:
            img, width, height = make_image(rng, image_index)
            image_index += 1
            content, size = write_png(images_root, img)
            kind, search_text = "image", None
        else:
            paths = rng.sample(files_pool, rng.choice([1, 1, 1, 2, 3]))
            content = "\n".join(paths)
            kind, search_text = "files", "\n".join(os.path.basename(p) for p in paths)
            file_types = ",".join("f" for _ in paths)

        if kind == "text":
            size = len(content.encode("utf-8"))
        elif kind == "files":
            size = None
        ocr_status = "skipped" if args.ocr == "skipped" and kind in ("image", "files") else None
        summary = search_text.strip()[:256] if kind == "text" else None
        content_hash = hashlib.sha256(f"{kind}:{content}:{i}".encode()).hexdigest()
        rows.append(
            (
                str(uuid.uuid4()), kind, sub_kind, app_id, content, content_hash, search_text,
                summary, file_types, size, width, height, rng.randint(1, 5),
                1 if rng.random() < 0.01 else 0, 1 if i < 3 else 0, platform,
                ocr_status, iso(created), iso(created),
            )
        )
        if len(rows) >= 2000:
            insert(conn, rows)
            rows.clear()
    insert(conn, rows)
    conn.commit()
    total = conn.execute("SELECT COUNT(*) FROM clipboard_items").fetchone()[0]
    conn.close()
    print(f"seeded {args.count} items ({image_index} images); {total} items in total")


def insert(conn, rows):
    conn.executemany(
        "INSERT INTO clipboard_items (id, kind, sub_kind, source_app_id, content, content_hash, "
        "search_text, summary, file_types, size, width, height, use_count, is_favorite, "
        "is_pinned, platform, ocr_status, created_at, updated_at) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        rows,
    )


if __name__ == "__main__":
    main()
