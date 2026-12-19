import { type RefObject, useEffect } from "react";
import type { ClipboardItem } from "@/types/clipboard";
import { animationTiming, prefersReducedMotion } from "@/utils/motion";
import {
  RECEIVED_GLOW_KEYFRAMES,
  RECEIVED_GLOW_MS,
  shouldGlow,
} from "../lib/receivedGlow";

/** Cards that already glowed in this run, so a card glows once however often it mounts. */
const glowedIds = new Set<string>();

interface UseReceivedGlowOptions {
  /** The wrapper around the card; the device icon is found inside it. */
  cardRef: RefObject<HTMLDivElement | null>;
  /** The glow element next to the card, present only for a card received from another device. */
  glowRef: RefObject<HTMLDivElement | null>;
  /** Whether the shelf is on screen and settled: a card received while hidden waits for it. */
  isShelfShown: boolean;
  item: Pick<ClipboardItem, "createdAt" | "id" | "sourceDeviceId">;
}

/**
 * Marks the arrival of a card from another device: a glow around it fades out and its device icon
 * pops, once per card in this run, within `RECEIVED_GLOW_WINDOW_MS` of its copy time and only
 * while the shelf is shown. Reduced motion keeps the glow (opacity only) and skips the pop.
 */
export const useReceivedGlow = (options: UseReceivedGlowOptions) => {
  const { cardRef, glowRef, isShelfShown, item } = options;

  // biome-ignore lint/correctness/useExhaustiveDependencies: the refs are stable, `item` is read by its fields
  useEffect(() => {
    if (!isShelfShown) return;

    const glow = glowRef.current;
    if (!glow || !shouldGlow(item, Date.now(), glowedIds)) return;

    glowedIds.add(item.id);
    glow.animate(RECEIVED_GLOW_KEYFRAMES, {
      duration: RECEIVED_GLOW_MS,
      easing: "linear",
    });
    if (prefersReducedMotion()) return;

    cardRef.current
      ?.querySelector("[data-device-icon]")
      ?.animate(
        [{ scale: "0.6" }, { scale: "1" }],
        animationTiming("move", "pop"),
      );
  }, [isShelfShown, item.createdAt, item.id, item.sourceDeviceId]);
};
