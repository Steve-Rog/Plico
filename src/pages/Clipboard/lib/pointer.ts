/** A pointer position in screen pixels. */
export interface ScreenPoint {
  x: number;
  y: number;
}

/**
 * Whether the pointer really moved from `last` to `now` (screen positions). Browsers also send
 * pointer events when the content moves under a still cursor (a window appearing or sliding under
 * it, a list changing, a scroll): the screen position stays the same then. `last` is `null` right
 * after the shelf shows, when nothing is known yet: not a move either.
 */
export function hasPointerMoved(last: ScreenPoint | null, now: ScreenPoint) {
  if (last === null) return false;

  return last.x !== now.x || last.y !== now.y;
}
