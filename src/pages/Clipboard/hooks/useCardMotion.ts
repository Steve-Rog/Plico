import { type RefObject, useLayoutEffect } from "react";
import { useSlotShift } from "@/hooks/useSlotShift";
import { animationTiming, prefersReducedMotion } from "@/utils/motion";
import { CARD_STEP } from "../lib/cardLayout";
import { CARD_AWAY_SCALE } from "../lib/cardMotion";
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
 * one (`useSlotShift`); when it mounts it only plays an arrival. The list decides through `gate`
 * whether the change may move cards.
 */
export const useCardMotion = (options: UseCardMotionOptions) => {
  const { gate, id, index, slotRef } = options;

  const canShift = () => {
    return gate.canAnimate();
  };

  useSlotShift({ axis: "x", canShift, index, ref: slotRef, step: CARD_STEP });

  // biome-ignore lint/correctness/useExhaustiveDependencies: an arrival plays only when the card mounts
  useLayoutEffect(() => {
    const slot = slotRef.current;
    if (slot && gate.takeArrival(id)) playArrival(slot);
  }, []);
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
