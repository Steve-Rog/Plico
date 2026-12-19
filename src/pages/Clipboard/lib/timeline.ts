import type { TFunction } from "i18next";
import type { ClipboardItem, ClipboardItemQuery } from "@/types/clipboard";
import { CARD_STEP } from "./cardLayout";

const DAY_MS = 86_400_000;
const MINUTE_MS = 60_000;
const LABEL_GAP = 16;

/** Weekday and month formatters by locale and options: labels are read on every scroll frame. */
const dateFormats = new Map<string, Intl.DateTimeFormat>();

export type TimelineMode = "copyOrder" | "createdAt" | "updatedAt" | null;

export interface TimelineBucket {
  key: string;
  label: string;
}

interface TimelineStart {
  index: number;
  label: string;
}

/**
 * Follows the query's effective order. History jumps use the copy date and ignore pinning.
 */
export function getTimelineMode(
  query: Pick<ClipboardItemQuery, "copyOrder" | "sort">,
): TimelineMode {
  if (query.copyOrder) return "copyOrder";
  if (query.sort === "useCountDesc") return null;

  return query.sort === "createdAtDesc" ? "createdAt" : "updatedAt";
}

/**
 * Counts local calendar days across midnight, including changes in the UTC offset.
 */
export function localDay(date: Date) {
  return Math.floor(
    (date.getTime() - date.getTimezoneOffset() * MINUTE_MS) / DAY_MS,
  );
}

/**
 * Returns a localized label with a stable key for the card's time group.
 */
export function timelineBucket(
  item: Pick<ClipboardItem, "createdAt" | "isPinned" | "updatedAt">,
  mode: TimelineMode,
  now: Date,
  locale: string,
  t: TFunction<"clipboard">,
): TimelineBucket | null {
  if (!mode) return null;
  if (item.isPinned && mode !== "copyOrder")
    return { key: "pinned", label: t("timeline.pinned") };

  const date = new Date(mode === "updatedAt" ? item.updatedAt : item.createdAt);
  if (Number.isNaN(date.getTime())) return null;
  if (now.getTime() - date.getTime() <= 10 * MINUTE_MS)
    return { key: "now", label: t("timeline.now") };

  const day = localDay(date);
  const daysAgo = localDay(now) - day;

  if (daysAgo === 0) {
    const hour = date.getHours();
    if (hour < 5) return { key: "night", label: t("timeline.night") };
    if (hour < 12) return { key: "morning", label: t("timeline.morning") };
    if (hour < 18) return { key: "afternoon", label: t("timeline.afternoon") };

    return { key: "evening", label: t("timeline.evening") };
  }

  if (daysAgo === 1)
    return { key: "yesterday", label: t("timeline.yesterday") };
  if (daysAgo <= 6)
    return {
      key: `day-${day}`,
      label: dateLabel(date, locale, { weekday: "long" }),
    };
  if (daysAgo <= 13) return { key: "lastWeek", label: t("timeline.lastWeek") };

  const year = date.getFullYear();
  const month = date.getMonth();
  if (year === now.getFullYear() && month === now.getMonth())
    return { key: "thisMonth", label: t("timeline.thisMonth") };

  return {
    key: `month-${year}-${month}`,
    label: dateLabel(
      date,
      locale,
      year === now.getFullYear()
        ? { month: "long" }
        : { month: "long", year: "numeric" },
    ),
  };
}

/**
 * Capitalizes the localized weekday or month for use as a label.
 */
function dateLabel(
  date: Date,
  locale: string,
  options: Intl.DateTimeFormatOptions,
) {
  const key = `${locale}|${JSON.stringify(options)}`;
  let format = dateFormats.get(key);
  if (!format) {
    format = new Intl.DateTimeFormat(locale, options);
    dateFormats.set(key, format);
  }

  const label = format.format(date);

  return label.charAt(0).toLocaleUpperCase(locale) + label.slice(1);
}

/**
 * Index of the card under the shelf's left edge: the group the sticky label names.
 */
export function timelineIndex(scrollLeft: number) {
  return Math.floor(Math.max(0, scrollLeft) / CARD_STEP);
}

/**
 * Finds the active label in order and pushes it left to keep a gap from the next group.
 */
export function stickyLabel(
  scrollLeft: number,
  starts: readonly TimelineStart[],
  labelWidth: number,
): { label: string; offset: number } | null {
  const index = timelineIndex(scrollLeft);
  let current: TimelineStart | null = null;

  for (const start of starts) {
    if (start.index <= index) {
      current = start;
      continue;
    }

    if (!current) return null;

    const distance = start.index * CARD_STEP - scrollLeft;

    return {
      label: current.label,
      offset: Math.min(0, distance - labelWidth - LABEL_GAP),
    };
  }

  return current ? { label: current.label, offset: 0 } : null;
}
