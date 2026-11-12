#!/usr/bin/env python3
"""Seeds a Plico data folder with a large, realistic history for load tests (M6). macOS only.

Only ever run it on a COPY of the data in a throwaway folder, never on the real
`~/Library/Application Support/app.plico`: it refuses paths under the real data root.

    python3 scripts/qa/seed-history.py <data_root> <count> [--files-dir DIR] [--seed N]

Needs Pillow (`pip3 install --user pillow`).

`<data_root>` is the `prod` folder (it holds `db/clipboard.db` and `resources/`), e.g.
`/tmp/plico-perf/home/Library/Application Support/app.plico/prod`. Mix: ~62% plain text,
~8% HTML, ~15% links, ~3% colors, ~7% images (a few 4K / 8K ones), ~5% files. Links use
`.internal` hosts, which the link-preview policy never fetches, so seeding contacts no site.
Timestamps spread over the last year; the app must be quit while this runs.
"""

import argparse
import hashlib
import os
import pwd
import random
import sqlite3
import sys
import uuid
from datetime import datetime, timedelta, timezone

from PIL import Image

# From the account database, not $HOME: the app is often run with a throwaway HOME.
REAL_ROOT = os.path.join(
    pwd.getpwuid(os.getuid()).pw_dir, "Library", "Application Support", "app.plico"
)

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


def write_png(images_root, img, rng):
    """Saves `img` as the app does: origin/<hash[:2]>/<hash>.png, name = blake3-like hash."""
    tmp = os.path.join(images_root, f".seed-{uuid.uuid4()}.png")
    img.save(tmp, "PNG", compress_level=1)
    with open(tmp, "rb") as handle:
        data = handle.read()
    digest = hashlib.sha256(data).hexdigest()
    shard = os.path.join(images_root, "origin", digest[:2])
    os.makedirs(shard, exist_ok=True)
    path = os.path.join(shard, f"{digest}.png")
    if os.path.exists(path):
        os.remove(tmp)
    else:
        os.replace(tmp, path)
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
    parser.add_argument("--files-dir", default="/tmp/plico-perf/files")
    parser.add_argument("--seed", type=int, default=42)
    args = parser.parse_args()

    data_root = os.path.realpath(args.data_root)
    db_path = os.path.realpath(os.path.join(data_root, "db", "clipboard.db"))
    images_root = os.path.realpath(os.path.join(data_root, "resources", "clipboard-images"))
    real_root = os.path.realpath(REAL_ROOT)
    for path in (data_root, db_path, images_root):
        if path == real_root or path.startswith(real_root + os.sep):
            sys.exit("refusing to seed the real Plico data folder; use a copy")
    os.makedirs(images_root, exist_ok=True)
    os.makedirs(args.files_dir, exist_ok=True)

    rng = random.Random(args.seed)
    files_pool = []
    for i in range(300):
        name = f"{rng.choice(WORDS)}-{i}.{rng.choice(FILE_EXTS)}"
        path = os.path.join(args.files_dir, name)
        if not os.path.exists(path):
            with open(path, "w", encoding="utf-8") as handle:
                handle.write("seed\n")
        files_pool.append(path)

    conn = sqlite3.connect(db_path)
    now = datetime.now(timezone.utc)
    for app_id, app_name in APPS:
        conn.execute(
            "INSERT OR IGNORE INTO clipboard_apps (id, name, icon_file, platform, created_at, "
            "updated_at) VALUES (?, ?, NULL, 'macos', ?, ?)",
            (app_id, app_name, iso(now), iso(now)),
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
            content, size = write_png(images_root, img, rng)
            kind, search_text = "image", None
        else:
            paths = rng.sample(files_pool, rng.choice([1, 1, 1, 2, 3]))
            content = "\n".join(paths)
            kind, search_text = "files", "\n".join(os.path.basename(p) for p in paths)
            file_types = ",".join("f" for _ in paths)

        if kind != "image":
            size = len(content)
        summary = search_text.strip()[:256] if kind == "text" else None
        content_hash = hashlib.sha256(f"{kind}:{content}:{i}".encode()).hexdigest()
        rows.append(
            (
                str(uuid.uuid4()), kind, sub_kind, app_id, content, content_hash, search_text,
                summary, file_types, size, width, height, rng.randint(1, 5),
                1 if rng.random() < 0.01 else 0, 1 if i < 3 else 0, iso(created), iso(created),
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
        "is_pinned, platform, created_at, updated_at) "
        "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'macos', ?, ?)",
        rows,
    )


if __name__ == "__main__":
    main()
