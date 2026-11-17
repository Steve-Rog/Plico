# Rich link previews in cards

## Goal
A copied link shows like in Paste: the site's image, the page title, the site icon and the domain.

## Decisions (user, 2026-11-10)
- On by default; can be turned off in Preferences. Never fetched for sensitive items, for local or
  private addresses (localhost, 127.x, 10.x, 172.16–31.x, 192.168.x, link-local, `.local`), or for
  apps already ignored (they are not captured at all).
- The card shows image (og:image), title, favicon and domain.
- (2026-11-11, after the security review) Still on by default, but links that look like a secret
  or a one-time link (token/code/key/signature parameters, signed cloud URLs, JWTs, reset / verify /
  confirm / unsubscribe / magic-link paths) are never fetched: opening them could use the link up
  or send the secret to the site. See `link_preview/policy.rs`.

## Requirements
- Fetch happens in Rust, in the background, after the link is captured; the card first shows today's
  domain + URL and switches to the preview when it arrives. Links already in the history get their
  preview the first time the card is shown.
- Privacy and safety: http/https only, ports 80/443, at most 3 redirects (each re-checked), 5 s
  timeout, at most 512 KB of HTML and 2 MB per image, no cookies, generic User-Agent, nothing sent
  but the GET. Private/local addresses are refused after DNS resolution too (no DNS rebinding).
- Images and icons are saved under the resources dir (the CSP blocks remote images); files are
  checked by content (PNG / JPEG / GIF / WebP / ICO), not by what the site claims.
- Title and description are plain text (no HTML), trimmed.
- One preview per URL, shared by duplicates; a failed fetch is remembered and retried after 24 h.
- Turning the setting off stops new fetches; existing previews stay until the item is deleted.
  "Clear history" and the orphan sweep also remove preview files.
- Texts in it-IT, en-US, zh-CN; works on macOS and Windows.

## Acceptance Criteria
- [x] Copying a public link shows image + title + favicon within a few seconds.
- [x] `http://localhost:…`, `http://192.168.…`, a sensitive item: no request made (unit tests on
      the address checks, log on the Mac).
- [x] Setting off → no new fetches. (Code: every fetch goes through `link_preview::request()`,
      which returns when `clipboard.link_preview.enabled` is false; not tried in the running app.)
- [x] Rust tests: URL/IP policy, HTML metadata parsing, image type sniffing, size limits.
- [x] Gates green; checked by hand on macOS.

## Closed 2026-11-17

Windows: public link gets a preview, a `?token=` link none, checked by the user on 2026-11-16
(ROADMAP "Resume here — Windows", row 9). Both platforms done.
