import { useEventListener, useLatest, useUnmount } from "ahooks";
import { type RefObject, useRef } from "react";
import { isShelfDialogOpen } from "@/stores/shelfDialog";

interface QuietSearchRefocusOptions {
  /** Only the macOS shelf keeps the search box quietly focused. */
  enabled: boolean;
  /** Whether the shelf is on screen; a hidden shelf never takes focus back. */
  visibleRef: RefObject<boolean>;
  /** Focuses the search box without the focused look. */
  onRefocus: () => void;
}

/**
 * macOS shelf: gives focus back to the search box whenever it falls to the page body or a card
 * (a click on a card, a closed editor), so the next typed key still reaches a text field and
 * macOS can compose it. Waits for the pointer to come up, so clicks and drags on the cards are not
 * disturbed, and leaves a text selection alone.
 */
export const useQuietSearchRefocus = (options: QuietSearchRefocusOptions) => {
  const optionsRef = useLatest(options);
  const pointerDownRef = useRef(false);
  const timerRef = useRef(0);

  /**
   * Refocuses the search box when focus sits on the page body or a card (cards take focus on
   * click), no pointer is down and no text is selected.
   */
  const refocusIfIdle = () => {
    const { enabled, onRefocus, visibleRef } = optionsRef.current;
    if (!enabled || !visibleRef.current || pointerDownRef.current) return;
    // A dialog over the shelf keeps the focus it has, even on its own non-focusable parts.
    if (isShelfDialogOpen()) return;

    const active = document.activeElement;
    const idle =
      !active ||
      active === document.body ||
      active.getAttribute("role") === "option";
    if (!idle) return;

    const selection = window.getSelection();
    if (selection && !selection.isCollapsed) return;

    onRefocus();
  };

  /**
   * Checks on the next task, once the browser has settled where focus went.
   */
  const scheduleRefocus = () => {
    if (!optionsRef.current.enabled) return;

    window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(refocusIfIdle, 0);
  };

  const handlePointerDown = () => {
    pointerDownRef.current = true;
  };

  const handlePointerUp = () => {
    pointerDownRef.current = false;
    scheduleRefocus();
  };

  useEventListener("pointerdown", handlePointerDown, { capture: true });
  useEventListener("pointerup", handlePointerUp, { capture: true });
  useEventListener("pointercancel", handlePointerUp, { capture: true });
  // A drag-out hands the pointer to the OS: no pointerup reaches the page afterwards.
  useEventListener("dragend", handlePointerUp, { capture: true });
  useEventListener("focusout", scheduleRefocus);

  useUnmount(() => {
    window.clearTimeout(timerRef.current);
  });

  /**
   * Called when the shelf shows: a drag that left the window never sent its pointerup.
   */
  const resetPointer = () => {
    pointerDownRef.current = false;
  };

  return { resetPointer };
};
