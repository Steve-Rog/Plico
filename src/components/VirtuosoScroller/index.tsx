import type { PartialOptions } from "overlayscrollbars";
import { useOverlayScrollbars } from "overlayscrollbars-react";
import type { FC, ReactNode } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { cn } from "@/utils/cn";
import { prefersReducedMotion } from "@/utils/motion";

const VIRTUOSO_SCROLLBAR_OPTIONS = {
  scrollbars: {
    autoHide: "move",
  },
} satisfies PartialOptions;
/** Like Paste's shelf: the list still scrolls (wheel, keys, trackpad), with no bar drawn. */
const HIDDEN_SCROLLBAR_OPTIONS = {
  scrollbars: {
    visibility: "hidden",
  },
} satisfies PartialOptions;

export type VirtuosoScrollerRef = HTMLElement | Window | null;

export interface VirtuosoScrollerChildrenProps {
  scrollerRef: (ref: VirtuosoScrollerRef) => void;
}

interface VirtuosoScrollerProps {
  children: (props: VirtuosoScrollerChildrenProps) => ReactNode;
  className?: string;
  /** Horizontal lists: a vertical mouse wheel scrolls sideways (no Shift needed). */
  wheelToHorizontal?: boolean;
  /** Draws no scrollbar at all. */
  hideScrollbar?: boolean;
}

/** Pixels scrolled sideways per pixel of vertical wheel, so one notch moves about a card. */
const WHEEL_SPEED = 2.5;
/** Share of the remaining distance covered per frame by the smooth wheel scroll. */
const WHEEL_EASING = 0.18;

/**
 * Bridges OverlayScrollbars with react-virtuoso while keeping Virtuoso's own
 * scroll viewport as the element that receives all scroll calls and events.
 */
const VirtuosoScroller: FC<VirtuosoScrollerProps> = (props) => {
  const {
    children,
    className,
    hideScrollbar = false,
    wheelToHorizontal = false,
  } = props;
  const rootRef = useRef<HTMLDivElement>(null);
  const [scroller, setScroller] = useState<VirtuosoScrollerRef>(null);
  const [initialize, osInstance] = useOverlayScrollbars({
    defer: true,
    events: {
      initialized(instance) {
        const { viewport } = instance.elements();

        viewport.style.overflowX = "var(--os-viewport-overflow-x)";
        viewport.style.overflowY = "var(--os-viewport-overflow-y)";
      },
    },
    options: hideScrollbar
      ? HIDDEN_SCROLLBAR_OPTIONS
      : VIRTUOSO_SCROLLBAR_OPTIONS,
  });

  useEffect(() => {
    const { current: root } = rootRef;
    if (!root || !(scroller instanceof HTMLElement)) return;

    initialize({
      elements: {
        viewport: scroller,
      },
      target: root,
    });

    return () => {
      osInstance()?.destroy();
    };
  }, [initialize, osInstance, scroller]);

  useEffect(() => {
    if (!wheelToHorizontal || !(scroller instanceof HTMLElement)) return;

    let target = scroller.scrollLeft;
    let frame = 0;

    const maxScroll = () => {
      return Math.max(0, scroller.scrollWidth - scroller.clientWidth);
    };

    const stop = () => {
      cancelAnimationFrame(frame);
      frame = 0;
    };

    // Eases toward the target instead of jumping, so the wheel feels smooth.
    const animate = () => {
      // The list can shrink while scrolling (items removed, filter changed).
      target = Math.min(target, maxScroll());

      const before = scroller.scrollLeft;
      const distance = target - before;
      if (Math.abs(distance) < 1) {
        scroller.scrollLeft = target;
        frame = 0;

        return;
      }

      // At least 1 px a frame: a smaller step can be rounded away and the loop would never end.
      const step = distance * WHEEL_EASING;
      scroller.scrollLeft =
        before + (Math.abs(step) < 1 ? Math.sign(distance) : step);

      // Nothing moved (edge reached or the step was rounded away): stop here.
      if (scroller.scrollLeft === before) {
        target = before;
        frame = 0;

        return;
      }

      frame = requestAnimationFrame(animate);
    };

    // Native listener: React registers wheel handlers as passive and could not cancel the default.
    const handleWheel = (event: WheelEvent) => {
      if (event.ctrlKey || Math.abs(event.deltaX) >= Math.abs(event.deltaY))
        return;

      event.preventDefault();
      if (frame === 0) target = scroller.scrollLeft;

      target = Math.min(
        maxScroll(),
        Math.max(0, target + event.deltaY * WHEEL_SPEED),
      );

      if (prefersReducedMotion()) {
        scroller.scrollLeft = target;

        return;
      }

      if (frame === 0) frame = requestAnimationFrame(animate);
    };

    // A click or drag takes over from the wheel animation.
    const handlePointerDown = () => {
      stop();
    };

    scroller.addEventListener("wheel", handleWheel, { passive: false });
    scroller.addEventListener("pointerdown", handlePointerDown);

    return () => {
      stop();
      scroller.removeEventListener("wheel", handleWheel);
      scroller.removeEventListener("pointerdown", handlePointerDown);
    };
  }, [scroller, wheelToHorizontal]);

  const handleScrollerRef = useCallback((ref: VirtuosoScrollerRef) => {
    setScroller(ref);
  }, []);

  return (
    <div
      className={cn("size-full", className)}
      data-overlayscrollbars-initialize=""
      ref={rootRef}
    >
      {children({ scrollerRef: handleScrollerRef })}
    </div>
  );
};

export default VirtuosoScroller;
