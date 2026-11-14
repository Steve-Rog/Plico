import { proxy } from "valtio";

interface ShelfSelectionState {
  /** Cards in the multi-selection (Ctrl/⌘+click, Shift+click); 0 without one. */
  multiCount: number;
}

/**
 * Size of the shelf's multi-selection, owned by the list (`useShelfSelection`) and shown by the
 * top bar, which is not inside the list.
 */
export const shelfSelectionState = proxy<ShelfSelectionState>({
  multiCount: 0,
});
