import { proxy } from "valtio";

interface ShelfOverviewState {
  /** The overview of mini cards covers the strip of cards. */
  isOpen: boolean;
}

/**
 * Whether the shelf shows its overview, switched by the top bar's button, the keyboard and a pinch.
 */
export const shelfOverviewState = proxy<ShelfOverviewState>({ isOpen: false });
