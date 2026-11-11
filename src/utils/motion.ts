/**
 * Whether the system asks for less motion (Windows: Settings > Accessibility > Visual effects >
 * Animation effects off). Animations are skipped or made instant when it does.
 */
export const prefersReducedMotion = () => {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
};

/** Shelf rise on open, ms (95% of the way after ~235 ms, then a soft landing). */
export const SHELF_OPEN_MS = 340;

/**
 * Shelf descent on close, ms. The macOS panel orders out a little after this
 * (`CLIPBOARD_PANEL_HIDE_DELAY` in `src-tauri/src/window/macos.rs`).
 */
export const SHELF_CLOSE_MS = 180;

/** Cross-fade used instead of the slide when the system asks for less motion, ms. */
export const SHELF_FADE_MS = 120;

/**
 * Like an Apple spring that starts at rest: gentle start, long soft landing, no overshoot.
 * The start must be slow: the first frames after the window appears come late, and a curve that
 * starts at full speed catches up all at once (161 px in one frame measured with the old
 * `cubic-bezier(0.32, 0.72, 0, 1)`).
 */
export const SHELF_OPEN_EASING = "cubic-bezier(0.4, 0.14, 0.1, 1)";

/** Ease-in for the close: the shelf leaves faster than it arrived. */
export const SHELF_CLOSE_EASING = "cubic-bezier(0.4, 0, 0.84, 0.44)";

/**
 * How long the cards of a just-opened shelf take to enter: the last stagger step (card index 8,
 * `MAX_ENTER_STAGGER` in ShelfCard.tsx) × 18 ms + 240 ms = 384 ms, plus a couple of frames.
 * See `.shelf-entering` in global.scss.
 */
export const SHELF_CARDS_ENTER_MS = 420;

/**
 * When the search is cleared after a close: once the macOS panel has ordered out
 * (`CLIPBOARD_PANEL_HIDE_DELAY`, 220 ms), so the cards do not change while they slide away.
 */
export const SHELF_CLEAR_AFTER_HIDE_MS = 240;
