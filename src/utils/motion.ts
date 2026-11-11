/**
 * Whether the system asks for less motion (Windows: Settings > Accessibility > Visual effects >
 * Animation effects off). Animations are skipped or made instant when it does.
 */
export const prefersReducedMotion = () => {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
};

/**
 * How long the cards of a just-opened shelf take to enter: the last stagger step (card index 8,
 * `MAX_ENTER_STAGGER` in ShelfCard.tsx) × 18 ms + 240 ms = 384 ms, plus a couple of frames.
 * See `.shelf-entering` in global.scss.
 */
export const SHELF_CARDS_ENTER_MS = 420;

/**
 * When the search is cleared after a close: once the macOS panel has slid away and ordered out
 * (`CLIPBOARD_PANEL_HIDE_DELAY`, 200 ms), so the cards do not change while they leave.
 */
export const SHELF_CLEAR_AFTER_HIDE_MS = 240;
