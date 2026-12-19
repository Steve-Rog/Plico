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
  /** The wrapper around the card inside its slot, so the slot and its timeline label stay still. */
  cardRef: RefObject<HTMLDivElement | null>;
}

/**
 * Moves one card with the list: when its index changes it slides from its old place to the new
 * one (`useSlotShift`); when it mounts it only plays an arrival. The list decides through `gate`
 * whether the change may move cards.
 */
export const useCardMotion = (options: UseCardMotionOptions) => {
  const { gate, id, index, cardRef } = options;

  const canShift = () => {
    return gate.canAnimate();
  };

  useSlotShift({ axis: "x", canShift, index, ref: cardRef, step: CARD_STEP });

  // biome-ignore lint/correctness/useExhaustiveDependencies: an arrival plays only when the card mounts
  useLayoutEffect(() => {
    const card = cardRef.current;
    if (card && gate.takeArrival(id)) playArrival(card);
  }, []);
};

/**
 * Fades and grows the card into place (only fades with reduced motion).
 */
function playArrival(card: HTMLDivElement) {
  const isReduced = prefersReducedMotion();

  card.animate(
    isReduced
      ? [{ opacity: 0 }, { opacity: 1 }]
      : [
          { opacity: 0, scale: CARD_AWAY_SCALE },
          { opacity: 1, scale: "1" },
        ],
    animationTiming("enter", isReduced ? "linear" : "out"),
  );
}
