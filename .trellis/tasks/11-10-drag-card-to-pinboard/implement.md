# Implement — drop on pinboard tab
1. Rust: coordinate conversion helper + tests; macOS movedToPoint/endedAtPoint; Windows
   QueryContinueDrag + end cursor; tracker emitting `drag-out://moved` / `drag-out://ended`.
2. Frontend: highlight in `Group.tsx`, drop handling in `List.tsx`, messages, event constants.
3. Gates, signed build, hand check on macOS (drag text, image, file cards onto a pinboard and
   Preferiti; drag out to TextEdit and Finder still works). Commits per step.
