import { useUnmount } from "ahooks";
import { type RefObject, useLayoutEffect, useRef } from "react";
import {
  animationTiming,
  prefersReducedMotion,
  readTranslateX,
} from "@/utils/motion";
import { CARD_AWAY_SCALE, resolveShift } from "../lib/cardMotion";
import type { CardMotionGate } from "./useListMotion";

interface UseCardMotionOptions {
  gate: CardMotionGate;
  id: string;
  index: number;
  /** The card's slot: never Virtuoso's measured wrapper, whose size must not change. */
  slotRef: RefObject<HTMLDivElement | null>;
}

/**
 * Moves one card with the list: when its index changes it slides from its old place to the new
 * one, continuing from where a running slide is; when it mounts it only plays an arrival. The
 * list decides through `gate` whether the change may move cards.
 */
export const useCardMotion = (options: UseCardMotionOptions) => {
  const { gate, id, index, slotRef } = options;
  const indexRef = useRef<number | null>(null);
  const shiftRef = useRef<Animation | null>(null);

  /**
   * Ends the running slide at once, with the slot back in its own place and layer.
   */
  const stopShift = (slot: HTMLDivElement) => {
    shiftRef.current?.cancel();
    shiftRef.current = null;
    slot.style.removeProperty("position");
    slot.style.removeProperty("z-index");
  };

  /**
   * Slides the slot from where the card was at `from` (plus any running slide) to its place.
   */
  const shiftFrom = (slot: HTMLDivElement, from: number) => {
    const running = shiftRef.current ? readTranslateX(slot) : 0;
    stopShift(slot);

    const shift = gate.canAnimate() ? resolveShift(from, index) : null;
    if (shift === null) return;

    // A card crossing others (a pin) passes above them.
    if (Math.abs(from - index) > 1) {
      slot.style.position = "relative";
      slot.style.zIndex = "1";
    }

    const animation = slot.animate(
      [
        { transform: `translateX(${shift + running}px)` },
        { transform: "translateX(0)" },
      ],
      animationTiming("shift", "out"),
    );
    shiftRef.current = animation;

    const finish = () => {
      if (shiftRef.current === animation) stopShift(slot);
    };

    animation.addEventListener("finish", finish);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new index moves the card; the gate is read when it does
  useLayoutEffect(() => {
    const previous = indexRef.current;
    indexRef.current = index;

    const slot = slotRef.current;
    if (!slot) return;

    if (previous === null) {
      if (gate.takeArrival(id)) playArrival(slot);
      return;
    }

    if (previous !== index) shiftFrom(slot, previous);
  }, [index]);

  useUnmount(() => {
    shiftRef.current?.cancel();
  });
};

/**
 * Fades and grows the slot into place (only fades with reduced motion).
 */
function playArrival(slot: HTMLDivElement) {
  const isReduced = prefersReducedMotion();

  slot.animate(
    isReduced
      ? [{ opacity: 0 }, { opacity: 1 }]
      : [
          { opacity: 0, scale: CARD_AWAY_SCALE },
          { opacity: 1, scale: "1" },
        ],
    animationTiming("enter", isReduced ? "linear" : "out"),
  );
}
