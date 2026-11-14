import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { ClipboardRange, ClipboardTypeFilter } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isMac } from "@/utils/is";
import { getEmptyDescription } from "../../lib/emptyDescription";

interface ListEmptyProps {
  /** App chip in the search bar (the app's name), or null. */
  appFilter: string | null;
  category: ClipboardTypeFilter | null;
  groupId: string | null;
  groupName: string | null;
  /** Shelf (glass circle) or the vertical list (filled circle on the opaque window). */
  isShelf: boolean;
  keyword: string;
  range: ClipboardRange;
}

/**
 * The empty list: a glyph and a text that name the search and filters that left it empty, and on
 * a fresh history a hint on how to fill it.
 */
const ListEmpty: FC<ListEmptyProps> = (props) => {
  const { appFilter, category, groupId, groupName, isShelf, keyword, range } =
    props;
  const { t } = useTranslation("clipboard");

  const onlyAppFilter =
    appFilter !== null &&
    keyword.length === 0 &&
    range === "all" &&
    category === null &&
    groupId === null;
  const description = onlyAppFilter
    ? t("empty.app", { app: appFilter })
    : getEmptyDescription(t, keyword, range, category, groupId, groupName);
  const icon = getEmptyIcon(keyword, range, category, groupId, appFilter);
  // The first-run case: nothing copied yet, nothing filtered.
  const showCopyHint =
    appFilter === null &&
    keyword.length === 0 &&
    range === "all" &&
    category === null &&
    groupId === null;

  return (
    <div
      className="flex flex-1 flex-col items-center justify-center gap-3 px-6 pb-4 text-center"
      data-tauri-drag-region
    >
      <span
        className={cn(
          "flex size-12 items-center justify-center rounded-full text-ant-secondary",
          {
            "bg-ant-fill-tertiary": !isShelf,
            "shelf-glass": isShelf,
          },
        )}
      >
        <i aria-hidden className={cn(icon, "size-6")} />
      </span>

      <div className="flex max-w-96 flex-col gap-1">
        <span className="font-medium text-base">{description}</span>

        {showCopyHint && (
          <span className="text-ant-secondary text-sm">
            {t("empty.historyHint", { shortcut: isMac ? "⌘C" : "Ctrl+C" })}
          </span>
        )}
      </div>
    </div>
  );
};

/**
 * The glyph that says why the list is empty: a search, a filter, a pinboard, the favorites, or
 * nothing copied yet.
 */
function getEmptyIcon(
  keyword: string,
  range: ClipboardRange,
  category: ClipboardTypeFilter | null,
  groupId: string | null,
  appFilter: string | null,
) {
  if (keyword.length > 0) return "i-lucide:search-x";
  if (category !== null || appFilter !== null) return "i-lucide:list-filter";
  if (groupId !== null) return "i-lucide:layers";
  if (range === "favorite") return "i-lucide:star";

  return "i-lucide:clipboard";
}

export default ListEmpty;
