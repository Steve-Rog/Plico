import {
  type FC,
  type RefObject,
  useEffect,
  useLayoutEffect,
  useRef,
} from "react";

interface SlidingPillProps {
  /** `data-pill` key of the selected tab; null when none is selected. */
  activeKey: string | null;
  /** Positioned parent of the pill and the tabs; `offsetLeft` is read against it. */
  containerRef: RefObject<HTMLElement | null>;
}

/** How the next placement moves, read by `.shelf-pill[data-motion]` in `global.scss`. */
type PillMotion = "fade" | "none" | "slide";

interface PillPlace {
  key: string | null;
  width: number;
  x: number;
}

/**
 * The selected-tab highlight of the shelf top bar, drawn once under the tabs: it slides and
 * stretches to a newly selected tab (`--motion-move`), fades out in place when none is selected and fades
 * in where the next one is. Any other change (resize, rename, reorder, language) jumps. The tabs
 * have free widths, so it measures the tab instead of computing its place.
 */
const SlidingPill: FC<SlidingPillProps> = (props) => {
  const { activeKey, containerRef } = props;
  const pillRef = useRef<HTMLSpanElement>(null);
  const activeKeyRef = useRef(activeKey);
  /** Undefined until the first placement, which neither slides nor fades. */
  const placeRef = useRef<PillPlace | undefined>(void 0);

  /**
   * Moves the pill under the tab of `key`. A tab missing from this render (the overflow being
   * measured) leaves the pill as it is.
   */
  const place = (key: string | null) => {
    const pill = pillRef.current;
    const container = containerRef.current;
    if (!pill || !container) return;

    const previous = placeRef.current;

    if (key === null) {
      if (previous?.key === null) return;

      pill.dataset.motion = previous ? "fade" : "none";
      pill.style.opacity = "0";
      placeRef.current = {
        key: null,
        width: previous?.width ?? 0,
        x: previous?.x ?? 0,
      };
      return;
    }

    const tab = container.querySelector<HTMLElement>(
      `[data-pill="${CSS.escape(key)}"]`,
    );
    if (!tab) return;

    const x = tab.offsetLeft;
    const width = tab.offsetWidth;
    if (previous?.key === key && previous.x === x && previous.width === width) {
      return;
    }

    pill.dataset.motion = getPillMotion(previous, key);
    pill.style.transform = `translateX(${x}px)`;
    pill.style.width = `${width}px`;
    pill.style.opacity = "1";
    placeRef.current = { key, width, x };
  };

  // Every render: a rename or a new tab moves the others without resizing the bar.
  useLayoutEffect(() => {
    activeKeyRef.current = activeKey;
    place(activeKey);
  });

  // biome-ignore lint/correctness/useExhaustiveDependencies: the observer lives as long as the bar
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const observer = new ResizeObserver(() => {
      place(activeKeyRef.current);
    });
    observer.observe(container);

    return () => {
      observer.disconnect();
    };
  }, []);

  return <span aria-hidden className="shelf-pill" ref={pillRef} />;
};

/**
 * Slides only from one selected tab to another; from nothing it fades in. The same tab in a new
 * place jumps: "fade" moves nothing but opacity, and keeps a fade-in that is still running.
 */
function getPillMotion(
  previous: PillPlace | undefined,
  key: string,
): PillMotion {
  if (!previous) return "none";

  if (previous.key === null) return "fade";

  if (previous.key === key) return "fade";

  return "slide";
}

export default SlidingPill;
