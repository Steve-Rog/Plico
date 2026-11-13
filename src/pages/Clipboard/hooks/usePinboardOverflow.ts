import { useEffect, useRef, useState } from "react";

const GROUP_BUTTON_WIDTH = 28;
const GROUP_BUTTON_GAP = 4;
const GROUP_SEPARATOR_MARGIN = 4;

/**
 * How many custom pinboards fit inline in the tab bar; the rest go to the "more" menu.
 *
 * `toolbarRef` goes on the bar, `customGroupAnchorRef` on the separator the pinboards start
 * after. The count is measured again whenever the bar resizes or `groupCount` changes, and after
 * each pinboard load once the DOM has the new tabs (`scheduleCountUpdate`).
 */
export const usePinboardOverflow = (groupCount: number) => {
  const [visibleCount, setVisibleCount] = useState(Number.POSITIVE_INFINITY);
  const toolbarRef = useRef<HTMLDivElement>(null);
  const customGroupAnchorRef = useRef<HTMLSpanElement>(null);

  /**
   * Writes the visible pinboard count from the width available to the pinboard bar.
   */
  const commitVisibleCount = (count: number) => {
    const toolbar = toolbarRef.current;
    const customAnchor = customGroupAnchorRef.current;
    const rawCapacity =
      toolbar && customAnchor
        ? computeCustomGroupCapacity(toolbar, customAnchor)
        : count;
    const nextCount = Math.min(count, rawCapacity);

    setVisibleCount((current) => {
      if (current === nextCount) return current;

      return nextCount;
    });
  };

  /**
   * Measures on the next frame: after pinboard data changes, the DOM must update first.
   */
  const scheduleCountUpdate = (count: number) => {
    requestAnimationFrame(() => {
      commitVisibleCount(count);
    });
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: measuring reads refs; the count is the trigger
  useEffect(() => {
    const toolbar = toolbarRef.current;
    if (!toolbar || !customGroupAnchorRef.current) return;

    const updateVisibleCount = () => {
      commitVisibleCount(groupCount);
    };

    const observer = new ResizeObserver(updateVisibleCount);
    observer.observe(toolbar);
    updateVisibleCount();

    return () => {
      observer.disconnect();
    };
  }, [groupCount]);

  return {
    customGroupAnchorRef,
    scheduleCountUpdate,
    toolbarRef,
    visibleCount,
  };
};

/**
 * How many custom pinboards fit in the bar's remaining width.
 */
function computeCustomGroupCapacity(
  toolbar: HTMLDivElement,
  customAnchor: HTMLSpanElement,
) {
  const toolbarRect = toolbar.getBoundingClientRect();
  const customRect = customAnchor.getBoundingClientRect();
  const customStart =
    customRect.right -
    toolbarRect.left +
    GROUP_SEPARATOR_MARGIN +
    GROUP_BUTTON_GAP;
  const actionSlotWidth = GROUP_BUTTON_GAP + GROUP_BUTTON_WIDTH;
  const availableWidth = Math.max(
    0,
    toolbar.clientWidth - customStart - actionSlotWidth,
  );

  return Math.max(
    0,
    Math.floor(
      (availableWidth + GROUP_BUTTON_GAP) /
        (GROUP_BUTTON_WIDTH + GROUP_BUTTON_GAP),
    ),
  );
}
