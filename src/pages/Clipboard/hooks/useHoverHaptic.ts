import { useRef } from "react";
import { hapticTick } from "@/commands";
import { isMac } from "@/utils/is";

/** At most one tick in this many ms, so a fast sweep across the cards does not buzz. */
export const HAPTIC_MIN_GAP_MS = 50;

/**
 * The trackpad tick for a card the pointer selects (macOS only; Windows has no touchpad haptics
 * an app can use). Call it only from pointer selection changes, never from keys. A tick within
 * `HAPTIC_MIN_GAP_MS` of the last one is dropped, not delayed.
 */
export const useHoverHaptic = () => {
  const lastTickRef = useRef(Number.NEGATIVE_INFINITY);

  return () => {
    if (!isMac) return;

    const now = performance.now();
    if (now - lastTickRef.current < HAPTIC_MIN_GAP_MS) return;

    lastTickRef.current = now;
    void hapticTick();
  };
};
