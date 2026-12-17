import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ClipboardGroupRecord } from "@/types/clipboard";
import { countFittingTabs } from "../lib/tabOverflow";

interface TabMeasure {
  /** Ids and names the widths were read for. */
  key: string;
  /** Gap between two pinboard tabs. */
  tabGap: number;
  widths: number[];
}

interface OverflowLayout {
  count: number;
  key: string;
}

/**
 * How many custom pinboards fit inline in the tab bar; the rest go to the "more" menu.
 *
 * `toolbarRef` goes on the bar, `customGroupAnchorRef` on the separator the pinboards start
 * after, `pinboardListRef` on the row of pinboard tabs. When the ids or names change, one render
 * shows every tab, a layout effect reads their widths and sets the count before paint; a resize of
 * the bar reuses the widths. A bar without layout (0 px, e.g. a hidden window) measures nothing:
 * every tab stays shown and the first resize to a real width measures them. `committedCount` is
 * the count of the last layout, also during that measuring render.
 */
export const usePinboardOverflow = (
  groups: readonly ClipboardGroupRecord[],
) => {
  const toolbarRef = useRef<HTMLDivElement>(null);
  const customGroupAnchorRef = useRef<HTMLSpanElement>(null);
  const pinboardListRef = useRef<HTMLDivElement>(null);
  const measureRef = useRef<TabMeasure | null>(null);
  const [layout, setLayout] = useState<OverflowLayout | null>(null);

  const tabsKey = JSON.stringify(
    groups.map((record) => {
      return [record.id, record.name];
    }),
  );
  const isMeasured = layout?.key === tabsKey;
  const tabsKeyRef = useRef(tabsKey);
  tabsKeyRef.current = tabsKey;
  const visibleCount = isMeasured ? layout.count : groups.length;
  const committedCount = layout ? layout.count : groups.length;

  /**
   * Writes the count that fits the bar's current width with the measured tab widths.
   */
  const commitCount = (measure: TabMeasure) => {
    const toolbar = toolbarRef.current;
    const anchor = customGroupAnchorRef.current;
    const slot = toolbar?.querySelector<HTMLElement>("[data-tab-slot]");
    if (!toolbar || !anchor || !slot) return;

    const count = countFittingTabs(
      measure.widths,
      readPinboardSpace(toolbar, anchor),
      measure.tabGap,
      readColumnGap(toolbar) + slot.offsetWidth,
    );

    setLayout((current) => {
      if (current?.key === measure.key && current.count === count) {
        return current;
      }

      return { count, key: measure.key };
    });
  };

  /**
   * Reads the widths of the tabs on screen (all of them: the layout of `key` is not committed
   * yet) and sets the count; with no layout yet it keeps nothing, so the next resize tries again.
   */
  const measureTabs = (key: string) => {
    const toolbar = toolbarRef.current;
    const list = pinboardListRef.current;
    const tabs = list
      ? Array.from(list.querySelectorAll<HTMLElement>("[data-group-id]"))
      : [];
    const widths = tabs.map((tab) => {
      return tab.offsetWidth;
    });

    if (!toolbar?.clientWidth || widths.includes(0)) {
      measureRef.current = null;
      return;
    }

    measureRef.current = {
      key,
      tabGap: list ? readColumnGap(list) : 0,
      widths,
    };
    commitCount(measureRef.current);
  };

  // biome-ignore lint/correctness/useExhaustiveDependencies: measuring reads refs; the ids and names are the trigger
  useLayoutEffect(() => {
    measureTabs(tabsKey);
  }, [tabsKey]);

  // biome-ignore lint/correctness/useExhaustiveDependencies: the observer lives as long as the bar
  useEffect(() => {
    const toolbar = toolbarRef.current;
    if (!toolbar) return;

    const observer = new ResizeObserver(() => {
      if (measureRef.current) {
        commitCount(measureRef.current);
        return;
      }

      measureTabs(tabsKeyRef.current);
    });
    observer.observe(toolbar);

    return () => {
      observer.disconnect();
    };
  }, []);

  return {
    committedCount,
    customGroupAnchorRef,
    pinboardListRef,
    toolbarRef,
    visibleCount,
  };
};

/**
 * Width left for the pinboard tabs and the button after them: the bar's content box minus
 * everything up to the separator and the gap after it. Measured from the first button, not the
 * bar's edge, since the bar centers its content.
 */
function readPinboardSpace(toolbar: HTMLElement, anchor: HTMLElement) {
  const first = toolbar.querySelector<HTMLElement>("[data-pill]");
  const toolbarStyle = getComputedStyle(toolbar);
  const contentWidth =
    toolbar.clientWidth -
    Number.parseFloat(toolbarStyle.paddingLeft) -
    Number.parseFloat(toolbarStyle.paddingRight);
  const anchorEnd =
    anchor.offsetLeft +
    anchor.offsetWidth +
    Number.parseFloat(getComputedStyle(anchor).marginRight);
  const prefixWidth = anchorEnd - (first?.offsetLeft ?? 0);

  return Math.max(0, contentWidth - prefixWidth - readColumnGap(toolbar));
}

/**
 * The flex gap between an element's children, in px.
 */
function readColumnGap(element: HTMLElement) {
  return Number.parseFloat(getComputedStyle(element).columnGap) || 0;
}
