import type { ShelfView } from "@/stores/clipboardView";

/**
 * How many tabs fit, in order, in `available` px: `gap` px between two tabs, and one button slot
 * of `buttonWidth` px (its leading gap included) always kept at the end for "more" or "new".
 */
export const countFittingTabs = (
  widths: readonly number[],
  available: number,
  gap: number,
  buttonWidth: number,
) => {
  let used = buttonWidth;
  let count = 0;

  for (const width of widths) {
    const next = used + width + (count > 0 ? gap : 0);
    if (next > available) break;

    used = next;
    count += 1;
  }

  return count;
};

/**
 * `data-pill` key of the tab that shows `view`: History, Favorites, an inline pinboard, or "more"
 * for a pinboard in the overflow menu. Null when the view has no tab (a hidden pinboard).
 */
export const getViewPillKey = (
  view: ShelfView,
  inlineGroupIds: readonly string[],
  overflowGroupIds: readonly string[],
) => {
  if (view.kind === "range") return `range:${view.range}`;

  if (inlineGroupIds.includes(view.groupId)) return `pinboard:${view.groupId}`;

  if (overflowGroupIds.includes(view.groupId)) return "more";

  return null;
};
