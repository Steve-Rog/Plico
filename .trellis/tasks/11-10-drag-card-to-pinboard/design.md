# Design — drop card on pinboard tab, with highlight

Why not Tauri's drag events: wry reports positions on macOS for any drag, but on Windows only for
file drags (CF_HDROP), so text cards would get no highlight there.

Our own drag source already runs the native drag; it gets told where the pointer is:
- macOS `drag_out/macos.rs`: add `draggingSession:movedToPoint:` to `DragSource`; `endedAtPoint`
  is already there. Both give Cocoa screen points (bottom-left origin).
- Windows `drag_out/windows.rs`: our `IDropSource::QueryContinueDrag` is called repeatedly during
  `DoDragDrop`; read `GetCursorPos` there (physical px), and once more after `DoDragDrop` returns.

`drag_out/mod.rs` gets a small tracker per drag (item id + clipboard window):
- converts the screen point to window client coordinates (logical px). Pure function, unit-tested:
  macOS flips y with the primary screen height and subtracts the window's inner position;
  Windows subtracts the inner position and divides by the scale factor.
- emits `drag-out://moved { x, y, inside }` only when the point changed (and at most ~60/s), and
  `drag-out://ended { itemId, x, y, inside }` once.

Frontend:
- `Group.tsx` listens to `moved`: `document.elementFromPoint(x, y)` → closest `[data-group-id]` or
  the favorite range button → highlight state on that button (ring with the primary color);
  `inside: false` or `ended` clears it.
- `List.tsx` listens to `ended`: same hit test → add to pinboard (no toggle when already a member:
  message instead) or set favorite; messages via i18n.
- Event names as constants in Rust and `src/constants/events.ts`.

Risks
- Windows: `DoDragDrop` blocks the main thread inside its own message loop; emitting from
  `QueryContinueDrag` must reach the WebView while that loop runs. Not testable on this Mac; checked
  on the PC. If it fails there, the drop still works through the end point read after `DoDragDrop`.
- Dropping on our own window must not trigger WebKit's default drop (e.g. text into the search box):
  Tauri's drag-drop handler is on by default and claims drops, so the DOM does not get them.
