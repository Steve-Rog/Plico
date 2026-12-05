import { proxy } from "valtio";
import type {
  ClipboardCategory,
  ClipboardDateFilter,
  ClipboardRange,
} from "@/types/clipboard";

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
 * Shared across components: the Header search box writes `keyword`, Group writes range /
 * category / pinboard, List reacts and queries.
 * Note: List passes these fields through with `...rest` as query arguments, so **never** add a
 * field named like one in `ClipboardItemQuery`
 * with another meaning (e.g. "is the window pinned" needs its own store, or it would filter by
 * `pinned`, i.e. items pinned to the top).
 * `limit` / `offset` are not here: paging is managed inside `useClipboardItems`.
 */
export const clipboardViewState = proxy<ClipboardViewState>({
  appFilter: null,
  category: null,
  copyOrder: false,
  dateFilter: null,
  groupId: null,
  keyword: "",
  range: "all",
});

/** Counts edits before the debounced keyword is written to the view. */
export const clipboardSearchEdit = { revision: 0 };
