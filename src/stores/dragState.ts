import { proxy } from "valtio";

interface DragState {
  /** Card being dragged out of the shelf (native drag), or null. */
  itemId: string | null;
}

/**
 * Which card is being dragged right now. The shelf uses it to dim the card and to show the
 * pinboard tabs as drop zones while the native drag runs.
 */
export const dragState = proxy<DragState>({
  itemId: null,
});
