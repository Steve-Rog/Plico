import { type RefObject, useEffect, useRef } from "react";
import type { ClipboardItem } from "@/types/clipboard";
import { prefersReducedMotion, SHELF_CARDS_ENTER_MS } from "@/utils/motion";

interface UseSelectionRingOptions {
  firstVisibleIndex: number;
  getActiveItem: () => ClipboardItem | null;
  isShelf: boolean;
  itemElementMapRef: RefObject<Map<string, HTMLDivElement>>;
  loadedInitial: boolean;
  selectedId: string | null;
  total: number;
}

/** Distance from the card edge to the outer edge of the selection ring (gap + ring width), px. */
const RING_INFLATE = 5;
/** A bit longer than the card entrance, before the ring is placed. */
const RING_SETTLE_MS = SHELF_CARDS_ENTER_MS + 40;
const RING_EASING = "cubic-bezier(0.2, 0.9, 0.25, 1)";
const RING_TRANSITION = `transform 240ms ${RING_EASING}, width 240ms ${RING_EASING}, height 240ms ${RING_EASING}, opacity 160ms ease-out`;

/**
 * The highlighted shelf card is marked by one ring that slides from card to card (iOS-style)
 * instead of an outline on each card. It is positioned from the card's on-screen box, inside the
 * list root (`rootRef`); `ringRef` goes on the ring element.
 */
export const useSelectionRing = (options: UseSelectionRingOptions) => {
  const {
    firstVisibleIndex,
    getActiveItem,
    isShelf,
    itemElementMapRef,
    loadedInitial,
    selectedId,
    total,
  } = options;
  const rootRef = useRef<HTMLDivElement>(null);
  const ringRef = useRef<HTMLDivElement>(null);

  const updateSelectionRing = (animate: boolean) => {
    const ring = ringRef.current;
    const root = rootRef.current;
    if (!ring || !root) return;

    const activeId = getActiveItem()?.id;
    const card = activeId ? itemElementMapRef.current.get(activeId) : void 0;
    if (!card) {
      ring.style.opacity = "0";

      return;
    }

    const cardBox = card.getBoundingClientRect();
    const rootBox = root.getBoundingClientRect();

    ring.style.transition =
      animate && !prefersReducedMotion() ? RING_TRANSITION : "none";
    ring.style.opacity = "1";
    ring.style.width = `${cardBox.width + 2 * RING_INFLATE}px`;
    ring.style.height = `${cardBox.height + 2 * RING_INFLATE}px`;
    ring.style.transform = `translate(${cardBox.left - rootBox.left - RING_INFLATE}px, ${cardBox.top - rootBox.top - RING_INFLATE}px)`;
  };
  const updateSelectionRingRef = useRef(updateSelectionRing);
  updateSelectionRingRef.current = updateSelectionRing;

  /**
   * The shelf just opened and its cards are still entering: place the ring once they settle.
   */
  const placeRingAfterOpen = () => {
    window.setTimeout(() => {
      updateSelectionRingRef.current(true);
    }, RING_SETTLE_MS);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: these values are what moves the ring
  useEffect(() => {
    if (!isShelf) return;

    const frame = requestAnimationFrame(() => {
      updateSelectionRingRef.current(true);
    });

    return () => {
      cancelAnimationFrame(frame);
    };
  }, [isShelf, selectedId, firstVisibleIndex, total, loadedInitial]);

  // Scrolling, a resize, or cards moving in the list (pin / unpin, new items) shift the cards under
  // the ring: follow them, at most once a frame and without sliding.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the list root only exists once loaded
  useEffect(() => {
    const root = rootRef.current;
    if (!isShelf || !root) return;

    let frame = 0;
    const scheduleRingUpdate = () => {
      if (frame !== 0) return;

      frame = requestAnimationFrame(() => {
        frame = 0;
        updateSelectionRingRef.current(false);
      });
    };

    root.addEventListener("scroll", scheduleRingUpdate, true);
    const resizeObserver = new ResizeObserver(scheduleRingUpdate);
    resizeObserver.observe(root);
    const mutationObserver = new MutationObserver(scheduleRingUpdate);
    mutationObserver.observe(root, { childList: true, subtree: true });

    return () => {
      cancelAnimationFrame(frame);
      root.removeEventListener("scroll", scheduleRingUpdate, true);
      resizeObserver.disconnect();
      mutationObserver.disconnect();
    };
  }, [isShelf, loadedInitial, total]);

  return { placeRingAfterOpen, ringRef, rootRef };
};
