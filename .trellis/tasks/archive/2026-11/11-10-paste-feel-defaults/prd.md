# Paste-feel defaults: Option+V and copy sound

## Requirements (user, 2026-11-10)
- New installs open the shelf with ⌥V (macOS) / Alt+V (Windows) instead of ⌥C / Alt+C.
- New installs play a short sound on copy (`clipboard.feedback.copySound` default true).
- The sound is Plico's own: synthesized by `scripts/assets/generate-copy-sound.py` (no samples),
  shipped as `src-tauri/assets/sounds/plico-copy.mp3`; EcoPaste's `copy.mp3` removed.
- Saved settings are published data: an existing value (⌥C, sound off) is kept.

## Update (user, 2026-11-11, Windows)
Alt+V alone felt unnatural: the default is now ⌥⇧V / Alt+Shift+V (V as in paste; no clash with the
View menu or with typing "√"). Saved values are still kept; the user's own saved Alt+C was changed
by hand to Alt+Shift+V.

## Known trade-offs
- ⌥V on macOS types "√"; with the shortcut it can no longer be typed. Windows: Alt+V opens the
  View menu in Explorer and some apps. Accepted by the user; changeable in Preferences → Scorciatoie.

## Acceptance Criteria
- [x] Defaults changed; test that saved values survive; gates green.
- [x] Sound heard by the user on macOS (2026-11-10; it was inaudible only because the AirPods were not connected to the Mac).
- [x] Fresh settings file: the default became ⌥⇧V / Alt+Shift+V on 2026-11-11 (user request on the
      PC); `settings::store` test `missing_fields_fall_back_to_defaults` checks it.

## Closed 2026-11-17

Windows: copy sound kept as the built-in tick by the user (2026-11-16, row 7). Both platforms done.
