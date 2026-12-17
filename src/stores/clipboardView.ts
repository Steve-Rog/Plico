import { proxy } from "valtio";
import {
  parseWindowOpenGroupId,
  WINDOW_OPEN_SELECTION_ALL,
  WINDOW_OPEN_SELECTION_PRESERVE,
} from "@/constants/windowOpenSelection";
import type {
  ClipboardCategory,
  ClipboardDateFilter,
  ClipboardRange,
} from "@/types/clipboard";
import type { Window as WindowSettings } from "@/types/settings";

interface ClipboardViewState {
  category: ClipboardCategory | null;
  copyOrder: boolean;
  /** App chip in the search bar: the app's display name, sent to Rust as an `app:` token. */
  appFilter: string | null;
  /** Date chip in the search bar; same name and meaning as the query's `dateFilter`. */
  dateFilter: ClipboardDateFilter | null;
  keyword: string;
  groupId: string | null;
  range: ClipboardRange;
}

/**
 * Temporary UI state of the shelf (not persisted).
 * Shared across components: the Header search box writes `keyword`, Group writes the view
 * (`selectView`: range or pinboard, never both) and the type, List reacts and queries.
 * Note: List passes these fields through with `...rest` as query arguments, so **never** add a
 * field named like one in `ClipboardItemQuery`
 * with another meaning (e.g. "is the window pinned" needs its own store, or it would filter by
 * `pinned`, i.e. items pinned to the top).
 * `limit` / `offset` are not here: paging is managed inside `useClipboardItems`.
 */
const viewState = proxy<ClipboardViewState>({
  appFilter: null,
  category: null,
  copyOrder: false,
  dateFilter: null,
  groupId: null,
  keyword: "",
  range: "all",
});

export const clipboardViewState: Readonly<ClipboardViewState> = viewState;

const searchEdit = { revision: 0 };

/** Counts edits before the debounced keyword is written to the view. */
export const clipboardSearchEdit: Readonly<typeof searchEdit> = searchEdit;

type ClearableViewFilter = "appFilter" | "category" | "dateFilter" | "groupId";
type ViewFilter = "appFilter" | "category" | "dateFilter";

/**
 * What the shelf shows: History or Favorites (`range`), or one pinboard. Exactly one at a time;
 * the type, app, date and search filters combine with any of them.
 */
export type ShelfView =
  | { kind: "range"; range: ClipboardRange }
  | { kind: "pinboard"; groupId: string };

type WindowOpenSelection = Pick<
  WindowSettings,
  "selectCategoryOnOpen" | "selectGroupOnOpen" | "selectRangeOnOpen"
>;

export function exitCopyOrder() {
  viewState.copyOrder = false;
}

/** Enter copy order from the unfiltered history so the located index matches the list. */
export function enterCopyOrder() {
  viewState.range = "all";
  viewState.groupId = null;
  viewState.category = null;
  viewState.appFilter = null;
  viewState.dateFilter = null;
  viewState.keyword = "";
  viewState.copyOrder = true;
}

/**
 * Shows one view and resets the other: a pinboard always comes with the "all" range, so clearing
 * the pinboard lands on History. Like any explicit selection, it leaves copy order.
 */
export function selectView(view: ShelfView) {
  exitCopyOrder();

  if (view.kind === "pinboard") {
    viewState.range = "all";
    viewState.groupId = view.groupId;
    return;
  }

  viewState.groupId = null;
  viewState.range = view.range;
}

/**
 * The view on screen; a pinboard wins over the range, which is "all" beside it anyway.
 */
export function getActiveView(
  state: Pick<ClipboardViewState, "groupId" | "range">,
): ShelfView {
  if (state.groupId !== null) {
    return { groupId: state.groupId, kind: "pinboard" };
  }

  return { kind: "range", range: state.range };
}

/** An explicit selection returns the shelf to its normal history order. */
export function selectViewFilter<K extends ViewFilter>(
  filter: K,
  value: ClipboardViewState[K],
) {
  exitCopyOrder();
  viewState[filter] = value;
}

/** Clicking the selected type switches it off. */
export function toggleViewFilter(
  filter: "category",
  value: NonNullable<ClipboardViewState["category"]>,
) {
  selectViewFilter(filter, viewState[filter] === value ? null : value);
}

/** Removing a filter leaves the current order alone. */
export function clearViewFilter(filter: ClearableViewFilter) {
  viewState[filter] = null;
}

/**
 * Apply only the filters named by the shelf's on-open preferences, without leaving copy order.
 * The view follows the first match: a specific pinboard, then a range (which drops the
 * pinboard), then pinboard "all" (which keeps the range); with both on "preserve" it stays.
 */
export function applyWindowOpenSelection(settings: WindowOpenSelection) {
  const { selectRangeOnOpen, selectCategoryOnOpen, selectGroupOnOpen } =
    settings;

  if (selectCategoryOnOpen === WINDOW_OPEN_SELECTION_ALL) {
    viewState.category = null;
  } else if (selectCategoryOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE) {
    viewState.category = selectCategoryOnOpen;
  }

  const openGroupId = parseWindowOpenGroupId(selectGroupOnOpen);
  if (openGroupId) {
    viewState.range = "all";
    viewState.groupId = openGroupId;
    return;
  }

  if (selectRangeOnOpen !== WINDOW_OPEN_SELECTION_PRESERVE) {
    viewState.groupId = null;
    viewState.range = selectRangeOnOpen;
    return;
  }

  if (selectGroupOnOpen === WINDOW_OPEN_SELECTION_ALL) {
    viewState.groupId = null;
  }
}

/** Cancel a history jump immediately, even when the query write is debounced. */
export function beginSearchEdit() {
  searchEdit.revision += 1;
  exitCopyOrder();
}

/** Commit the input value, preserving the current order when clearing it programmatically. */
export function setSearchKeyword(value: string) {
  viewState.keyword = value.trim();
}
