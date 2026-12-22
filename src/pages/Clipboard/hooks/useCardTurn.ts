import { useUnmount } from "ahooks";
import { type RefObject, useEffect, useRef, useState } from "react";
import { cssEasing, prefersReducedMotion } from "@/utils/motion";
import type { CardFlip } from "../lib/cardFlip";

/** Each half of the turn, ms: the card goes edge-on, its content changes, then it comes round. */
const TURN_AWAY_MS = 100;
const TURN_BACK_MS = 260;
/** Edge-on the card is a little farther away and in the shade, as a real one turned by hand. */
const EDGE_SCALE = 0.93;
const EDGE_BRIGHTNESS = 0.8;

/**
 * The transform of a card turned by `degrees`. Far enough not to look distorted at 284 px wide.
 */
const turnedBy = (degrees: number) => {
  return `perspective(1100px) rotateY(${degrees}deg)`;
};

/** The card edge-on, about to change side or just changed. */
const edgeOn = (direction: -1 | 1): Keyframe => {
  return {
    filter: `brightness(${EDGE_BRIGHTNESS})`,
    transform: `${turnedBy(90 * direction)} scale(${EDGE_SCALE})`,
  };
};

const FACING: Keyframe = {
  filter: "brightness(1)",
  transform: `${turnedBy(0)} scale(1)`,
};

interface UseCardTurnOptions {
  flip: CardFlip | null;
  /** The shelf is on screen and settled; otherwise the content changes without motion. */
  isShelfShown: boolean;
  /** Wraps the card, so the turn does not touch the card's own lift and press. */
  turnRef: RefObject<HTMLDivElement | null>;
}

/**
 * Turns the card when `flip` changes and returns the side to draw: it changes while the card is
 * edge-on. A turn asked for during the first half needs nothing: that half ends on the newest side.
 */
export const useCardTurn = (options: UseCardTurnOptions) => {
  const { flip, isShelfShown, turnRef } = options;
  const [shown, setShown] = useState(flip);
  /** The newest side asked for; drawn when the card is next edge-on. */
  const latestRef = useRef(flip);
  /** The turn drawn now; null for the card itself. */
  const drawnTurnRef = useRef(flip?.turn ?? null);
  const awayRef = useRef<Animation | null>(null);

  useEffect(() => {
    latestRef.current = flip;
    if (drawnTurnRef.current === (flip?.turn ?? null)) return;

    const drawLatest = () => {
      awayRef.current = null;
      drawnTurnRef.current = latestRef.current?.turn ?? null;
      setShown(latestRef.current);
    };

    const element = turnRef.current;
    if (!element || !isShelfShown || prefersReducedMotion()) {
      awayRef.current?.cancel();
      drawLatest();
      return;
    }

    if (awayRef.current) return;

    // Going back to the card itself turns the other way.
    const direction = flip?.direction ?? -1;
    const away = element.animate([FACING, edgeOn(direction)], {
      duration: TURN_AWAY_MS,
      easing: "ease-in",
      fill: "forwards",
    });
    awayRef.current = away;
    away.onfinish = () => {
      drawLatest();
      element.animate([edgeOn(direction === 1 ? -1 : 1), FACING], {
        duration: TURN_BACK_MS,
        easing: cssEasing("out"),
      });
      away.cancel();
    };
  }, [flip, isShelfShown, turnRef]);

  useUnmount(() => {
    awayRef.current?.cancel();
  });

  // The text of the side already drawn arrives without a turn.
  return shown?.turn === flip?.turn ? flip : shown;
};
