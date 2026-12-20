import { useEffect, useLayoutEffect, useRef } from "react";
import { notifyShelfViewReady } from "@/commands";
import type { ClipboardItem } from "@/types/clipboard";
import { log } from "@/utils/log";
import { CARD_INSET, CARD_STEP, CARD_WIDTH } from "../lib/cardLayout";

interface OpeningView {
  getItem: (index: number) => ClipboardItem | null;
  isThumbnailPending: (id: string) => boolean;
  itemElements: Map<string, HTMLDivElement>;
  ready: boolean;
  scrollToStart: boolean;
  scroller: HTMLElement | Window | null;
  total: number;
}

/**
 * Takes a layout sample only after all cards intersecting the viewport are genuinely drawn.
 * The fixed slot geometry covers partially visible items that Virtuoso's range can omit while
 * it is still measuring. Missing thumbnails and images with a pending load or fade can still
 * change those cards, even after the list query itself is ready.
 */
function sampleOpeningView(view: OpeningView): string | null {
  const {
    getItem,
    isThumbnailPending,
    itemElements,
    ready,
    scrollToStart,
    scroller,
    total,
  } = view;
  if (!ready || document.fonts.status === "loading") return null;
  if (total === 0) return `empty:${window.innerWidth}:${window.innerHeight}`;
  if (!(scroller instanceof HTMLElement) || !scroller.clientWidth) return null;

  const left = scroller.scrollLeft;
  if (scrollToStart && Math.abs(left) >= 1) return null;

  const right = left + scroller.clientWidth;
  const start = Math.max(
    0,
    Math.floor((left - CARD_INSET - CARD_WIDTH) / CARD_STEP) + 1,
  );
  const end = Math.min(total, Math.ceil((right - CARD_INSET) / CARD_STEP));
  if (start >= end) return null;

  const viewport = scroller.getBoundingClientRect();
  const layout: (number | string)[] = [
    left,
    right,
    scroller.clientHeight,
    total,
  ];
  const placeholders = Array.from(scroller.querySelectorAll(".shelf-skeleton"));
  if (
    placeholders.some((placeholder) => {
      const box = placeholder.getBoundingClientRect();
      return box.right > viewport.left && box.left < viewport.right;
    })
  )
    return null;

  for (let index = start; index < end; index += 1) {
    const item = getItem(index);
    if (!item || isThumbnailPending(item.id)) return null;

    const card = itemElements.get(item.id);
    if (!card?.isConnected || !scroller.contains(card)) return null;

    const { x, y, width, height } = card.getBoundingClientRect();
    if (!width || !height || x + width <= viewport.left || x >= viewport.right)
      return null;

    const images = Array.from(card.querySelectorAll("img"));
    if (
      images.some((image) => {
        return (
          !image.complete ||
          image.getAnimations().some((animation) => {
            return animation.playState === "running" || animation.pending;
          })
        );
      })
    ) {
      return null;
    }

    layout.push(x, y, width, height);
    for (const image of images) layout.push(image.currentSrc);
  }

  return layout.join(":");
}

/**
 * Acknowledges the current opening after its cards and geometry stay unchanged across paint
 * frames. Every new cache commit or layout change starts the observation over.
 */
export function useShelfOpening(
  openingId: number | undefined,
  view: OpeningView,
  beforeSlide: () => () => void,
) {
  const current = useRef({ beforeSlide, openingId, view });

  useLayoutEffect(() => {
    current.current = { beforeSlide, openingId, view };
  });

  useEffect(() => {
    if (openingId === void 0) return;

    let frame = 0;
    let stableFrames = 0;
    let cancelled = false;
    let lastLayout: string | null = null;
    let lastItems: OpeningView["getItem"] | undefined;

    const acknowledge = async (id: number) => {
      const onStarted = current.current.beforeSlide();
      try {
        const started = await notifyShelfViewReady(id);
        if (started && !cancelled && current.current.openingId === id) {
          onStarted();
        }
      } catch (error) {
        log.warn("notify shelf view ready failed", error);
      }
    };

    const check = () => {
      if (current.current.openingId !== openingId) return;

      const { view } = current.current;
      const layout = sampleOpeningView(view);
      stableFrames =
        layout !== null && layout === lastLayout && view.getItem === lastItems
          ? stableFrames + 1
          : 0;
      lastLayout = layout;
      lastItems = view.getItem;

      // Two complete frames have painted since the first matching layout sample.
      if (stableFrames >= 2) {
        void acknowledge(openingId);
        return;
      }

      frame = requestAnimationFrame(check);
    };

    frame = requestAnimationFrame(check);
    return () => {
      cancelled = true;
      cancelAnimationFrame(frame);
    };
  }, [openingId]);
}
