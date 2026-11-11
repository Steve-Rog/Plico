/** Pointer position during a card drag, client px (Rust `drag_out::tracker::DragPoint`). */
export interface DragPoint {
  x: number;
  y: number;
  inside: boolean;
}

/** Where a card drag ended (Rust `drag-out://ended`). */
export interface DragEndedPayload extends DragPoint {
  itemId: string;
}

export type DropTarget =
  | { kind: "pinboard"; groupId: string }
  | { kind: "favorite" };

/** Window event: a card was dropped on a tab (Windows, from the browser drag events). */
export const CARD_DROPPED_EVENT = "plico:card-dropped";

export interface CardDroppedDetail {
  itemId: string;
  target: DropTarget;
}

/**
 * Tells the list a card was dropped on a pinboard tab or Preferiti.
 */
export function dispatchCardDropped(detail: CardDroppedDetail) {
  window.dispatchEvent(
    new CustomEvent<CardDroppedDetail>(CARD_DROPPED_EVENT, { detail }),
  );
}

/**
 * What a dragged card would land on at a point of the shelf (client px): a pinboard tab or the
 * Preferiti button, or nothing.
 */
export function findDropTarget(x: number, y: number): DropTarget | null {
  const element = document.elementFromPoint(x, y);
  if (!element) return null;

  const pinboard = element.closest<HTMLElement>("[data-group-id]");
  const groupId = pinboard?.dataset.groupId;
  if (groupId) return { groupId, kind: "pinboard" };

  if (element.closest('[data-type="range"][data-value="favorite"]')) {
    return { kind: "favorite" };
  }

  return null;
}

/**
 * Stable key for highlighting the target in the top bar.
 */
export function dropTargetKey(target: DropTarget | null) {
  if (!target) return null;

  return target.kind === "pinboard" ? `pinboard:${target.groupId}` : "favorite";
}
