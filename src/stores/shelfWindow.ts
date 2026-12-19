import { proxy } from "valtio";

interface ShelfWindowState {
  /** The user pinned the shelf: it stays on screen after a paste. Rust keeps the real switch. */
  pinned: boolean;
}

/**
 * The shelf window's pin switch, owned by the top bar's pin button and read by the list, which
 * lowers a lifted card again when the shelf stays on screen after a paste.
 */
export const shelfWindowState = proxy<ShelfWindowState>({
  pinned: false,
});
