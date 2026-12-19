import { useUnmount } from "ahooks";
import { type RefObject, useRef } from "react";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useTauriListen } from "@/hooks/useTauriListen";
import { shelfWindowState } from "@/stores/shelfWindow";
import { log } from "@/utils/log";
import {
  animationTiming,
  prefersReducedMotion,
  SHELF_CLEAR_AFTER_HIDE_MS,
} from "@/utils/motion";
import { CARD_LIFTED, CARD_REST } from "../lib/cardMotion";

interface UseLiftMotionOptions {
  /** The cards on screen by item id (the card roots, not their sliding wrappers). */
  itemElementMapRef: RefObject<Map<string, HTMLDivElement>>;
}

/**
 * The paste lift: the pasted cards rise a little toward the user while the shelf slides away.
 * Nothing here waits or is awaited: the paste goes out first and the lift starts right after, in
 * the same tick. A shelf that hides drops the lift once it is off screen, so the next opening shows the
 * cards at rest; a pinned shelf, which stays, lowers the cards right after the lift. A paste that
 * fails lowers them too. Reduced motion: no lift.
 */
export const useLiftMotion = (options: UseLiftMotionOptions) => {
  const { itemElementMapRef } = options;
  /** Every running lift and way back, so a hide can drop them all. */
  const animationsRef = useRef(new Set<Animation>());
  /** The lift holding each card up, until it goes back or is dropped. */
  const liftsRef = useRef(new Map<HTMLElement, Animation>());
  const dropTimerRef = useRef<number | undefined>(void 0);

  /**
   * Puts every card back at rest at once, without motion.
   */
  const dropLifts = () => {
    for (const animation of animationsRef.current) animation.cancel();

    animationsRef.current.clear();
    liftsRef.current.clear();
  };

  /**
   * Keeps `animation` until it ends; a hide cancels it sooner.
   */
  const track = (animation: Animation) => {
    animationsRef.current.add(animation);
    animation.oncancel = () => {
      animationsRef.current.delete(animation);
    };
  };

  /**
   * Brings a lifted card back to rest from wherever the lift is now. The lift stays under the way
   * back until it ends, since the way back starts from the lift's current value.
   */
  const lower = (card: HTMLElement) => {
    const lift = liftsRef.current.get(card);
    if (!lift) return;

    liftsRef.current.delete(card);
    const back = card.animate([CARD_REST], {
      ...animationTiming("press", "out"),
      fill: "forwards",
    });
    track(back);
    back.onfinish = () => {
      lift.cancel();
      back.cancel();
    };
  };

  /**
   * Lifts the cards of `ids` that are on screen and returns them. Returns at once.
   */
  const liftCards = (ids: readonly string[]) => {
    const lifted: HTMLElement[] = [];
    if (prefersReducedMotion()) return lifted;

    for (const id of ids) {
      const card = itemElementMapRef.current.get(id);
      if (!card || liftsRef.current.has(card)) continue;

      const lift = card.animate([CARD_REST, CARD_LIFTED], {
        ...animationTiming("press", "out"),
        fill: "forwards",
      });
      track(lift);
      liftsRef.current.set(card, lift);
      lifted.push(card);
      // Read at the end: the pin may change during the lift.
      lift.onfinish = () => {
        if (shelfWindowState.pinned) lower(card);
      };
    }

    return lifted;
  };

  /**
   * Lowers `cards` when the paste they were lifted for fails: the shelf then stays on screen.
   * Never delays the paste; its error is still the caller's to report.
   */
  const lowerOnFailure = async (
    pasting: Promise<unknown>,
    cards: HTMLElement[],
  ) => {
    try {
      await pasting;
    } catch {
      for (const card of cards) lower(card);
    }
  };

  /**
   * Sends the paste `start` makes, then lifts the cards of `ids` in the same tick, and returns the
   * paste unchanged.
   */
  const pasteWithLift = <T>(
    ids: readonly string[],
    start: () => Promise<T>,
  ) => {
    // The paste goes out first: no motion may delay it, not even by the lift's set-up.
    const pasting = start();

    let cards: HTMLElement[] = [];
    try {
      cards = liftCards(ids);
    } catch (error) {
      log.warn("paste lift failed", error);
    }

    if (cards.length > 0) void lowerOnFailure(pasting, cards);

    return pasting;
  };

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, (event) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    window.clearTimeout(dropTimerRef.current);
    if (visible) {
      dropLifts();
      return;
    }

    // The hide event comes as the slide starts; the lift stays visible during the slide.
    dropTimerRef.current = window.setTimeout(
      dropLifts,
      SHELF_CLEAR_AFTER_HIDE_MS,
    );
  });

  useUnmount(() => {
    window.clearTimeout(dropTimerRef.current);
    dropLifts();
  });

  return { pasteWithLift };
};
