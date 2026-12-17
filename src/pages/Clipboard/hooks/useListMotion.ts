import { useLatest, useUnmount } from "ahooks";
import { type RefObject, useEffect, useRef } from "react";
import {
  animationTiming,
  prefersReducedMotion,
  readTranslate,
} from "@/utils/motion";
import { CARD_WIDTH, cardLeft } from "../lib/cardLayout";
import { CARD_AWAY_SCALE } from "../lib/cardMotion";
import type { ListChange } from "./useClipboardItems";

/** Px above and below a card inside its slot (the slot's `py-3`). */
const SLOT_PADDING_Y = 12;

interface UseListMotionOptions {
  getItemIndexById: (id: string) => number | null;
  isHistoryJumpPending: () => boolean;
  isSettled: boolean;
  itemElementMapRef: RefObject<Map<string, HTMLDivElement>>;
  lastChangeRef: RefObject<ListChange>;
}

/** What a card needs to move with the list: see `useCardMotion`. */
export interface CardMotionGate {
  canAnimate: () => boolean;
  takeArrival: (id: string) => boolean;
}

/**
 * Motion of the cards when the list changes (once, in `List`): whether cards may slide, which
 * cards arrive, and the copies of leaving cards that fade out in the overlay. Only list changes
 * move cards, never scrolling or loading a page, and nothing moves while the shelf settles, during
 * a history jump, or (for slides and scales) with reduced motion.
 */
export const useListMotion = (options: UseListMotionOptions) => {
  const {
    getItemIndexById,
    isHistoryJumpPending,
    isSettled,
    itemElementMapRef,
    lastChangeRef,
  } = options;
  const leavingLayerRef = useRef<HTMLDivElement>(null);
  const leavingRef = useRef(new Set<Animation>());
  const isSettledRef = useLatest(isSettled);

  /**
   * Whether the shelf is in a state where changes may show motion at all.
   */
  const isQuiet = () => {
    return isSettledRef.current && !isHistoryJumpPending();
  };

  /**
   * Whether cards may slide now: the last change was a list change, the shelf settled, no history
   * jump runs and the system does not ask for less motion.
   */
  const canAnimate = () => {
    return (
      lastChangeRef.current.kind === "list" &&
      isQuiet() &&
      !prefersReducedMotion()
    );
  };

  /**
   * Takes `id` out of the last change's arrivals; true when it arrived and may play its arrival
   * (with reduced motion it only fades).
   */
  const takeArrival = (id: string) => {
    const isArrival = lastChangeRef.current.arrivals.delete(id);

    return isArrival && lastChangeRef.current.kind === "list" && isQuiet();
  };

  /**
   * Leaves a copy of the card `id` where it is drawn (its place, plus any slide it is in) in the
   * overlay, fading out while the list already moves on. Call it before the card is removed from
   * the data: the copy is only decoration.
   */
  const fadeOutCard = (id: string) => {
    const layer = leavingLayerRef.current;
    const card = itemElementMapRef.current.get(id);
    const index = getItemIndexById(id);
    if (!layer || !card || index === null || !isQuiet()) return;

    const slide = card.parentElement
      ? readTranslate(card.parentElement, "x")
      : 0;
    const copy = card.cloneNode(true) as HTMLElement;
    stripInteraction(copy);
    const box = document.createElement("div");
    box.inert = true;
    Object.assign(box.style, {
      bottom: `${SLOT_PADDING_Y}px`,
      left: `${cardLeft(index) + slide}px`,
      position: "absolute",
      top: `${SLOT_PADDING_Y}px`,
      width: `${CARD_WIDTH}px`,
    });
    box.append(copy);
    layer.append(box);

    const isReduced = prefersReducedMotion();
    const animation = box.animate(
      isReduced
        ? [{ opacity: 1 }, { opacity: 0 }]
        : [
            { opacity: 1, scale: "1" },
            { opacity: 0, scale: CARD_AWAY_SCALE },
          ],
      {
        ...animationTiming("exit", isReduced ? "linear" : "out"),
        fill: "forwards",
      },
    );
    leavingRef.current.add(animation);

    const remove = () => {
      leavingRef.current.delete(animation);
      box.remove();
    };

    animation.addEventListener("finish", remove);
    animation.addEventListener("cancel", remove);
  };

  /**
   * Drops every leaving copy at once.
   */
  const clearLeaving = () => {
    for (const animation of [...leavingRef.current]) {
      animation.cancel();
    }
  };

  // A hidden shelf shows no leftovers when it opens again.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when the shelf stops being settled; `clearLeaving` reads refs only
  useEffect(() => {
    if (!isSettled) clearLeaving();
  }, [isSettled]);

  useUnmount(clearLeaving);

  const gate: CardMotionGate = { canAnimate, takeArrival };

  return { fadeOutCard, gate, leavingLayerRef };
};

/**
 * Removes what makes the copy of a card reachable: roles, ARIA, focus and ids.
 */
function stripInteraction(root: HTMLElement) {
  for (const element of [root, ...root.querySelectorAll("*")]) {
    for (const { name } of [...element.attributes]) {
      if (
        name === "role" ||
        name === "tabindex" ||
        name === "id" ||
        name === "draggable" ||
        name.startsWith("aria-")
      ) {
        element.removeAttribute(name);
      }
    }
  }
}
