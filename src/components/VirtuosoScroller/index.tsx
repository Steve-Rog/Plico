import type { PartialOptions } from "overlayscrollbars";
import { useOverlayScrollbars } from "overlayscrollbars-react";
import type { FC, ReactNode } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { cn } from "@/utils/cn";

const VIRTUOSO_SCROLLBAR_OPTIONS = {
  scrollbars: {
    autoHide: "move",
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
  const { children, className, wheelToHorizontal = false } = props;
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
    options: VIRTUOSO_SCROLLBAR_OPTIONS,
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

    // Eases toward the target instead of jumping, so the wheel feels smooth.
    const animate = () => {
      const distance = target - scroller.scrollLeft;
      if (Math.abs(distance) < 1) {
        scroller.scrollLeft = target;
        frame = 0;

        return;
      }

      scroller.scrollLeft += distance * WHEEL_EASING;
      frame = requestAnimationFrame(animate);
    };

    // Native listener: React registers wheel handlers as passive and could not cancel the default.
    const handleWheel = (event: WheelEvent) => {
      if (event.ctrlKey || Math.abs(event.deltaX) >= Math.abs(event.deltaY))
        return;

      event.preventDefault();
      if (frame === 0) target = scroller.scrollLeft;

      const max = scroller.scrollWidth - scroller.clientWidth;
      target = Math.min(max, Math.max(0, target + event.deltaY * WHEEL_SPEED));
      if (frame === 0) frame = requestAnimationFrame(animate);
    };

    scroller.addEventListener("wheel", handleWheel, { passive: false });

    return () => {
      cancelAnimationFrame(frame);
      scroller.removeEventListener("wheel", handleWheel);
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
