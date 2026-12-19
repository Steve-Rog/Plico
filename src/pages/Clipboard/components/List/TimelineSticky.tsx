import { type FC, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { VirtuosoScrollerRef } from "@/components/VirtuosoScroller";
import { CARD_STEP } from "../../lib/cardLayout";
import {
  stickyLabel,
  type TimelineBucket,
  timelineIndex,
} from "../../lib/timeline";

interface TimelineStickyProps {
  getBucket: (index: number) => TimelineBucket | null;
  onIndexChange: (index: number) => void;
  scroller: VirtuosoScrollerRef;
}

/**
 * Keeps the current group at the left of the shelf, outside the scrolling viewport.
 */
const TimelineSticky: FC<TimelineStickyProps> = (props) => {
  const { getBucket, onIndexChange, scroller } = props;
  const [scrollLeft, setScrollLeft] = useState(0);
  const labelRef = useRef<HTMLSpanElement>(null);
  const index = timelineIndex(scrollLeft);
  const bucket = useMemo(() => {
    return getBucket(index);
  }, [getBucket, index]);

  useLayoutEffect(() => {
    if (!(scroller instanceof HTMLElement)) {
      setScrollLeft(0);
      onIndexChange(0);
      return;
    }

    let frame = 0;
    let activeIndex = -1;

    const sync = () => {
      frame = 0;
      const left = scroller.scrollLeft;
      const nextIndex = timelineIndex(left);
      setScrollLeft(left);
      if (nextIndex === activeIndex) return;

      activeIndex = nextIndex;
      onIndexChange(nextIndex);
    };

    const handleScroll = () => {
      if (frame === 0) frame = requestAnimationFrame(sync);
    };

    sync();
    scroller.addEventListener("scroll", handleScroll, { passive: true });

    return () => {
      scroller.removeEventListener("scroll", handleScroll);
      cancelAnimationFrame(frame);
    };
  }, [onIndexChange, scroller]);

  useLayoutEffect(() => {
    const label = labelRef.current;
    if (!label || !bucket) return;

    const width = label.offsetWidth;
    const starts = [{ index, label: bucket.label }];
    // The farthest group start that can come within the label's width plus the 16 px gap.
    const end = index + 1 + Math.ceil(width / CARD_STEP);
    for (let candidate = index + 1; candidate <= end; candidate += 1) {
      const next = getBucket(candidate);
      if (!next) break;
      if (next.key === bucket.key) continue;

      starts.push({ index: candidate, label: next.label });
      break;
    }

    const offset = stickyLabel(scrollLeft, starts, width)?.offset ?? 0;
    label.style.transform = `translateX(${offset}px)`;
  }, [bucket, getBucket, index, scrollLeft]);

  if (!bucket) return null;

  return (
    <span
      aria-hidden="true"
      className="pointer-events-none absolute top-1.5 left-6 whitespace-nowrap font-semibold text-ant-secondary text-xs leading-4"
      ref={labelRef}
    >
      {bucket.label}
    </span>
  );
};

export default TimelineSticky;
