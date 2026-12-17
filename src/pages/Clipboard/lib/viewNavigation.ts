import type { ShelfView } from "@/stores/clipboardView";
import type { ClipboardGroupRecord, ClipboardRange } from "@/types/clipboard";

/**
 * The views Ctrl / ⌘+←/→ and Tab step through, in tab-bar order: History, Favorites, then the
 * visible pinboards (inline and in the "more" menu). Hidden pinboards have no tab, so they are
 * left out.
 */
export function listShelfViews(
  visibleGroups: readonly Pick<ClipboardGroupRecord, "id">[],
): ShelfView[] {
  return [
    { kind: "range", range: "all" },
    { kind: "range", range: "favorite" },
    ...visibleGroups.map((record): ShelfView => {
      return { groupId: record.id, kind: "pinboard" };
    }),
  ];
}

/**
 * Whether two views are the same tab.
 */
export function isSameView(a: ShelfView, b: ShelfView) {
  if (a.kind === "pinboard") {
    return b.kind === "pinboard" && a.groupId === b.groupId;
  }

  return b.kind === "range" && a.range === b.range;
}

/**
 * The view one step before (-1) or after (1) the active one, wrapping around at both ends. An
 * active view missing from the list starts from outside it: forward takes the first, backward
 * the last. Null only for an empty list.
 */
export function getAdjacentView(
  views: readonly ShelfView[],
  active: ShelfView,
  direction: -1 | 1,
): ShelfView | null {
  if (views.length === 0) return null;

  const currentIndex = views.findIndex((view) => {
    return isSameView(view, active);
  });

  if (currentIndex === -1) {
    return (direction === 1 ? views[0] : views[views.length - 1]) ?? null;
  }

  return (
    views[(currentIndex + direction + views.length) % views.length] ?? null
  );
}

/**
 * Where Ctrl / ⌘+Q (`toggleRange`) leads from a view: History from Favorites, Favorites from
 * anywhere else. Its key hint sits on this tab.
 */
export function getRangeShortcutTarget(view: ShelfView): ClipboardRange {
  return view.kind === "range" && view.range === "favorite"
    ? "all"
    : "favorite";
}
