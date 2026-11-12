import { useUnmount } from "ahooks";
import type { RefObject } from "react";
import { useRef } from "react";
import { prefersReducedMotion, SHELF_CARDS_ENTER_MS } from "@/utils/motion";

/**
 * Motion of the shelf page on open and close. The window itself moves (macOS: AppKit slides the
 * NSPanel, `src-tauri/src/window/macos_slide.rs`), so the page stays still.
 *
 * `cardsEnter` lets the cards of a just-opened shelf enter one after another (`.shelf-entering`).
 * Only where the window does not slide (Windows): on macOS the panel shows its last frame while it
 * rises, and cards vanishing to enter again would flicker.
 */
export const useShelfMotion = (
  panelRef: RefObject<HTMLDivElement | null>,
  cardsEnter: boolean,
) => {
  const enteringTimerRef = useRef<number | undefined>(void 0);
  const frameRef = useRef(0);

  const stopEntrance = () => {
    window.cancelAnimationFrame(frameRef.current);
    window.clearTimeout(enteringTimerRef.current);
    panelRef.current?.classList.remove("shelf-entering");
  };

  const open = () => {
    stopEntrance();
    if (!cardsEnter || prefersReducedMotion()) return;

    frameRef.current = window.requestAnimationFrame(() => {
      const panel = panelRef.current;
      if (!panel) return;

      panel.classList.add("shelf-entering");
      enteringTimerRef.current = window.setTimeout(() => {
        panel.classList.remove("shelf-entering");
      }, SHELF_CARDS_ENTER_MS);
    });
  };

  const close = () => {
    stopEntrance();
  };

  useUnmount(() => {
    window.cancelAnimationFrame(frameRef.current);
    window.clearTimeout(enteringTimerRef.current);
  });

  return { close, open };
};
