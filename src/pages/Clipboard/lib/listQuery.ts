import { typeFilterKind } from "@/constants/typeFilters";
import type {
  ClipboardItem,
  ClipboardKind,
  ClipboardRange,
  ClipboardTypeFilter,
} from "@/types/clipboard";

/**
 * Query keyword sent to Rust: the app chip becomes an `app:"name"` token in front of the typed text,
 * which `split_app_filters` already understands.
 */
export function composeSearchKeyword(
  appFilter: string | null,
  keyword: string,
) {
  if (!appFilter) return keyword;

  const token = `app:"${appFilter.split('"').join("")}"`;

  return keyword ? `${token} ${keyword}` : token;
}

/**
 * Whether an ordinary clipboard update would appear in the current pinboard list.
 */
export function shouldRefreshCurrentGroup(
  range: ClipboardRange,
  category: ClipboardTypeFilter | null,
  groupId: string | null,
  kind?: ClipboardKind,
  affectedGroupIds?: string[],
) {
  if (groupId && !affectedGroupIds?.includes(groupId)) return false;
  if (!groupId && range === "favorite") return false;
  if (!category) return true;
  if (kind === void 0) return false;

  // Link / color chips cannot tell from `kind` alone; a reload of a text item is cheap.
  return typeFilterKind(category) === kind;
}

/**
 * Counts the pinned items in a row at the start of the loaded page, for Virtuoso's sticky top
 * items.
 */
export function countLeadingPinnedItems(
  getItem: (index: number) => ClipboardItem | null,
) {
  let count = 0;

  while (true) {
    const item = getItem(count);
    if (!item?.isPinned) break;

    count += 1;
  }

  return count;
}
