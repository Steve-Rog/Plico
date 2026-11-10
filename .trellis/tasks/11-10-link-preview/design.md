# Design — link previews

## Storage (migration 0004, published-data rules)
`link_previews(url_hash TEXT PK, url TEXT, title TEXT NULL, description TEXT NULL,
site_name TEXT NULL, image_file TEXT NULL, icon_file TEXT NULL, status TEXT NOT NULL
('ok'|'failed'), fetched_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)`.
Keyed by the normalized URL hash, so duplicates share it. No FK to items: previews whose URL no
longer appears in any item are removed by the startup sweep together with their files.
Files: `resources/link-previews/<hash>.<ext>` (served by the existing `asset:` scope).

## Rust module `clipboard/link_preview/`
- `policy.rs`: URL allowed? (scheme, port, host not an IP literal in private ranges, not
  `localhost`/`.local`), and resolved-address check (all A/AAAA public). Pure, unit-tested.
- `html.rs`: tiny metadata extractor over the first 512 KB: `<title>`, `og:title`, `og:image`,
  `og:site_name`, `og:description`, `twitter:image`, `<link rel~=icon>`; resolves relative URLs;
  decodes basic HTML entities. No HTML parser dependency. Unit-tested on sample pages.
- `fetch.rs`: reqwest 0.13 (already in the tree via the updater; rustls + ring provider, no
  native TLS), redirect policy custom (max 3, each hop through `policy`), DNS checked through a
  custom resolver that rejects private addresses. Streams bodies with byte limits.
- `mod.rs`: queue (one at a time, dedup by URL hash), settings check, `is_sensitive` check, stores
  rows and files, emits `link-preview://updated { urlHash }`.
- Trigger: `watcher::persist_and_notify` for new `sub_kind = url` items; list/get commands attach
  `link_preview` to url items and enqueue a fetch when none exists (or failed > 24 h ago).

## Frontend
- `ClipboardItem.linkPreview?: { title, siteName, imagePath, iconPath }`.
- `ShelfCard` url branch: image on top (object-cover, rounded), title (2 lines), favicon + domain;
  falls back to today's layout when no preview. Listens to `link-preview://updated` → refetch item.
- Preferences: "Anteprima dei link" switch (`clipboard.linkPreview.enabled`, default true).

## Risks
- Windows: same code, not compiled here (reqwest/rustls already build there through the updater).
- Some sites block bots or need JS: they just fall back to the domain layout.
