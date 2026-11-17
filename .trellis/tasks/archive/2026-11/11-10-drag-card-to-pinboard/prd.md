# Drag a card onto a pinboard tab

## Goal
Add an item to a pinboard by dragging its card onto the pinboard tab in the shelf top bar, like Paste.

## Requirements
- Dragging a card and releasing it over a pinboard tab adds the item to that pinboard (an item can be in
  several pinboards; already a member → message, nothing changes).
- Releasing over the "Preferiti" icon marks the item favorite.
- Dragging out to other apps keeps working exactly as today (same native drag).
- Confirmation message "Aggiunto a <raccolta>" / "Aggiunto ai preferiti"; texts in it, en, zh.
- macOS and Windows.

## Feedback during the drag (user, 2026-11-10)
The tab under the pointer highlights while dragging (the first plan without highlight was rejected).
Highlight and drop also work for text cards on Windows.

## Acceptance Criteria
- [x] While dragging over a pinboard tab (or Preferiti) it highlights; leaving it clears the highlight.
- [x] Drop on a pinboard tab adds the card (dot appears, card listed in that pinboard).
- [x] Drop on Preferiti favorites it; drop elsewhere in the shelf does nothing.
- [x] Drag out to TextEdit / Finder still works.
- [x] Gates green; checked by hand on macOS by the user (2026-11-10). Windows later.

## Closed 2026-11-17

Windows: drag onto a pinboard tab and Preferiti checked by the user on 2026-11-16 (ROADMAP
"Resume here — Windows", row 1). Both platforms done.
