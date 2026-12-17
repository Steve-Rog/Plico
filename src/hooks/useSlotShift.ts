import { useUnmount } from "ahooks";
import { type RefObject, useLayoutEffect, useRef } from "react";
import {
  animationTiming,
  prefersReducedMotion,
  readTranslate,
  resolveShift,
  type SlotAxis,
  translateOn,
} from "@/utils/motion";

interface UseSlotShiftOptions {
  axis: SlotAxis;
  /** Whether the list change that moved the slot may animate; reduced motion never does. */
  canShift?: () => boolean;
  index: number;
  /** The slot: never a virtual list's measured wrapper, whose size must not change. */
  ref: RefObject<HTMLElement | null>;
  /** Px from one slot to the next. */
  step: number;
}

/**
 * Slides one slot of a list from its old place to the new one when its index changes, continuing
 * from where a running slide is. Mounting never slides: a slot that scrolls into view or arrives
 * just appears in its place.
 */
export const useSlotShift = (options: UseSlotShiftOptions) => {
  const { axis, canShift, index, ref, step } = options;
  const indexRef = useRef<number | null>(null);
  const shiftRef = useRef<Animation | null>(null);

  /**
   * Ends the running slide at once, with the slot back in its own place and layer.
   */
  const stopShift = (slot: HTMLElement) => {
    shiftRef.current?.cancel();
    shiftRef.current = null;
    slot.style.removeProperty("position");
    slot.style.removeProperty("z-index");
  };

  /**
   * Slides the slot from where it was at `from` (plus any running slide) to its place.
   */
  const shiftFrom = (slot: HTMLElement, from: number) => {
    const running = shiftRef.current ? readTranslate(slot, axis) : 0;
    stopShift(slot);

    const allowed = !prefersReducedMotion() && (canShift?.() ?? true);
    const shift = allowed ? resolveShift(from, index, step) : null;
    if (shift === null) return;

    // A slot crossing others (a pin, a reverse) passes above them.
    if (Math.abs(from - index) > 1) {
      slot.style.position = "relative";
      slot.style.zIndex = "1";
    }

    const animation = slot.animate(
      [
        { transform: translateOn(axis, shift + running) },
        { transform: translateOn(axis, 0) },
      ],
      animationTiming("shift", "out"),
    );
    shiftRef.current = animation;

    const finish = () => {
      if (shiftRef.current === animation) stopShift(slot);
    };

    animation.addEventListener("finish", finish);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new index moves the slot; the gate is read when it does
  useLayoutEffect(() => {
    const previous = indexRef.current;
    indexRef.current = index;
    if (previous === null || previous === index) return;

    const slot = ref.current;
    if (!slot) return;

    shiftFrom(slot, previous);
  }, [index]);

  useUnmount(() => {
    shiftRef.current?.cancel();
  });
};
