# Update notice from GitHub Releases

## Goal

Tell the user when a newer Plico release exists, without an auto-updater and without sending
any clipboard data. Decided with the user on 2026-12-01 (ROADMAP "Resume here — Mac", step 2.3).

## Requirements

- At startup (after a short delay, and only once onboarding is completed) and then once a day,
  Plico makes one HTTPS `GET` of `latest.json` from the public repo's latest GitHub Release.
- The request carries no clipboard data, no settings and no identifier beyond a generic
  User-Agent. No cookies.
- A newer stable version (semver, no pre-release) that lists the current platform is
  "available". Same, older, malformed or other-platform feeds show nothing.
- Available update: a tray menu item "Scarica Plico X" and a card in Preferences
  ("È disponibile Plico X" + "Scarica"). Both open the release page in the browser. The page
  URL comes from the feed but must be a release page of `Steve-Rog/Plico`; the frontend never
  passes a URL to Rust.
- Setting "Controlla aggiornamenti" (`general.checkUpdates`), on by default, under the
  Preferences "control" section. Off: no request, and an already shown notice disappears.
  It is a new key: the old EcoPaste `update` object (still in existing files, dropped on save)
  must not be read.
- First run says so: the last onboarding step states the daily check and where to turn it off;
  the Preferences row description says the same.
- `release-windows.yml` attaches `latest.json` (version, date, notes, release page URL,
  platforms = `["windows"]`). A pre-release tag is published as a GitHub pre-release, which
  `/releases/latest` never serves.
- Texts in it-IT, en-US, zh-CN. No auto-install, no download inside the app.

## Acceptance Criteria

- [ ] No release / 404: nothing shown, one log line, next check in a day. Network error: retried
      after 3 h.
- [ ] A feed with a newer version for this platform shows the tray item and the Preferences card;
      clicking either opens the release page.
- [ ] Older / equal / pre-release / other-platform / foreign URL / oversized feed: nothing shown.
- [ ] Turning the setting off hides the notice and stops requests; on again checks within the
      next scheduler tick.
- [ ] Old settings with `update.autoCheck: false` load with `checkUpdates = true` (new key).
- [ ] No request before onboarding is completed.
- [ ] Rust unit tests for parsing, validation, comparison, platform filter; gates green.
