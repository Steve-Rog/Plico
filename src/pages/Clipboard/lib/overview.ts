import type { ClipboardItem } from "@/types/clipboard";
import type { TimelineBucket } from "./timeline";

/** Mini cards in a column of the overview. */
export const OVERVIEW_ROWS = 3;
/** Columns PgUp / PgDn move by. */
const PAGE_COLUMNS = 5;
/** The fingers moved this much closer (or apart): a pinch, not a two-finger scroll. */
const PINCH_IN_SCALE = 0.8;
const PINCH_OUT_SCALE = 1.25;

export interface OverviewColumn {
  items: ClipboardItem[];
  /** The time group's name, on its first column only. */
  label: string | null;
  /** List index of the first card. */
  start: number;
}

export type OverviewMove =
  | "down"
  | "first"
  | "last"
  | "left"
  | "pageDown"
  | "pageUp"
  | "right"
  | "up";

/**
 * Cards in list order, stacked in columns; each time group starts a new column.
 */
export function overviewColumns(
  items: readonly ClipboardItem[],
  bucketOf: (item: ClipboardItem) => TimelineBucket | null,
): OverviewColumn[] {
  const columns: OverviewColumn[] = [];
  let lastKey: string | null | undefined;

  items.forEach((item, index) => {
    const bucket = bucketOf(item);
    const key = bucket?.key ?? null;
    const isNewGroup = key !== lastKey;
    const column = columns[columns.length - 1];
    lastKey = key;

    if (column && !isNewGroup && column.items.length < OVERVIEW_ROWS) {
      column.items.push(item);
      return;
    }

    columns.push({
      items: [item],
      label: isNewGroup ? (bucket?.label ?? null) : null,
      start: index,
    });
  });

  return columns;
}

/**
 * The column that holds the card at `index`, 0 when none does.
 */
export function columnOf(columns: readonly OverviewColumn[], index: number) {
  const column = columns.findIndex((candidate) => {
    return index < candidate.start + candidate.items.length;
  });

  return Math.max(0, column);
}

/**
 * The card a key moves to: ↑/↓ follow the list, ←/→ and the pages keep the row, or take the last
 * card of a shorter column.
 */
export function moveInOverview(
  columns: readonly OverviewColumn[],
  index: number,
  move: OverviewMove,
) {
  const lastColumn = columns[columns.length - 1];
  if (!lastColumn) return 0;

  const last = lastColumn.start + lastColumn.items.length - 1;
  if (move === "first") return 0;
  if (move === "last") return last;
  if (move === "up") return Math.max(0, index - 1);
  if (move === "down") return Math.min(last, index + 1);

  const from = columnOf(columns, index);
  const row = index - columns[from].start;
  const steps = {
    left: -1,
    pageDown: PAGE_COLUMNS,
    pageUp: -PAGE_COLUMNS,
    right: 1,
  };
  const to = Math.min(columns.length - 1, Math.max(0, from + steps[move]));
  const target = columns[to];

  return target.start + Math.min(row, target.items.length - 1);
}

/**
 * What a pinch at `scale` (1 when it starts) asks for: fingers together show the overview, apart
 * go back to the cards.
 */
export function pinchTarget(scale: number): "cards" | "overview" | null {
  if (scale <= PINCH_IN_SCALE) return "overview";
  if (scale >= PINCH_OUT_SCALE) return "cards";

  return null;
}
