import {
  type FC,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { VirtuosoScrollerRef } from "@/components/VirtuosoScroller";
import { cn } from "@/utils/cn";
import {
  centerIndex,
  FAST_SCROLL_HOLD_MS,
  isFastScroll,
  recordScroll,
  type ScrollSample,
} from "../../lib/fastScroll";
import type { TimelineBucket } from "../../lib/timeline";

interface FastScrollPillProps {
  getBucket: (index: number) => TimelineBucket | null;
  /** `performance.now()` of the last Home / End / PgUp / PgDn jump over more than three cards. */
  jumpAt: number | null;
  scroller: VirtuosoScrollerRef;
}

/**
 * Names the time group of the card in the middle of the shelf while the list scrolls fast or
 * after a long key jump, then fades out. Decorative: the cards stay the accessible content.
 */
const FastScrollPill: FC<FastScrollPillProps> = (props) => {
  const { getBucket, jumpAt, scroller } = props;
  const [index, setIndex] = useState(0);
  const [isVisible, setIsVisible] = useState(false);
  const [lastLabel, setLastLabel] = useState<string | null>(null);
  const hideTimerRef = useRef(0);
  const bucket = getBucket(index);
  // A card still loading has no time yet: the pill keeps the last group it named.
  const label = bucket?.label ?? lastLabel;

  if (bucket && bucket.label !== lastLabel) setLastLabel(bucket.label);

  /**
   * Shows the pill and hides it `ms` after the last call.
   */
  const showFor = useCallback((ms: number) => {
    setIsVisible(true);
    clearTimeout(hideTimerRef.current);
    hideTimerRef.current = window.setTimeout(() => {
      setIsVisible(false);
    }, ms);
  }, []);

  useLayoutEffect(() => {
    if (!(scroller instanceof HTMLElement)) return;

    let frame = 0;
    let samples: ScrollSample[] = [];

    const sync = (time: number) => {
      frame = 0;
      const left = scroller.scrollLeft;

      setIndex(centerIndex(left, scroller.clientWidth));

      samples = recordScroll(samples, { left, time });
      if (isFastScroll(samples)) showFor(FAST_SCROLL_HOLD_MS);
    };

    const handleScroll = () => {
      if (frame === 0) frame = requestAnimationFrame(sync);
    };

    // A new view starts from its own cards, not the last group of the previous one.
    setLastLabel(null);
    setIndex(centerIndex(scroller.scrollLeft, scroller.clientWidth));
    scroller.addEventListener("scroll", handleScroll, { passive: true });

    return () => {
      scroller.removeEventListener("scroll", handleScroll);
      cancelAnimationFrame(frame);
    };
  }, [scroller, showFor]);

  useEffect(() => {
    if (jumpAt === null) return;

    // A pill mounted again (the order changed back to a timed one) skips a jump already over.
    const left = jumpAt + FAST_SCROLL_HOLD_MS - performance.now();
    if (left > 0) showFor(left);
  }, [jumpAt, showFor]);

  useEffect(() => {
    return () => {
      clearTimeout(hideTimerRef.current);
    };
  }, []);

  if (!label) return null;

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center"
    >
      <span
        className={cn(
          "shelf-panel whitespace-nowrap rounded-full backdrop-blur-xl px-6 py-2.5 font-semibold text-xl transition-[opacity,visibility] duration-$motion-fade ease-linear",
          // Hidden after the fade, so the idle pill draws no blur layer.
          { "invisible opacity-0": !isVisible },
        )}
      >
        {label}
      </span>
    </div>
  );
};

export default FastScrollPill;
