import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type {
  ClipboardDateFilter,
  ClipboardRange,
  ClipboardTypeFilter,
} from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isMac } from "@/utils/is";
import { getEmptyDescription } from "../../lib/emptyDescription";

interface ListEmptyProps {
  /** App chip in the search bar (the app's name), or null. */
  appFilter: string | null;
  category: ClipboardTypeFilter | null;
  /** Date chip in the search bar, or null. */
  dateFilter: ClipboardDateFilter | null;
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
  const {
    appFilter,
    category,
    dateFilter,
    groupId,
    groupName,
    isShelf,
    keyword,
    range,
  } = props;
  const { t } = useTranslation("clipboard");

  const noOtherFilter =
    keyword.length === 0 &&
    range === "all" &&
    category === null &&
    groupId === null;

  /**
   * Names the app or date chip when it is the only filter; with a chip and other filters but no
   * search, a generic text (the pinboard / type texts would hide the chip); otherwise the search
   * and the other filters.
   */
  const getDescription = () => {
    const hasChip = appFilter !== null || dateFilter !== null;

    if (noOtherFilter && appFilter !== null && dateFilter === null) {
      return t("empty.app", { app: appFilter });
    }

    if (noOtherFilter && dateFilter !== null && appFilter === null) {
      return t(`empty.date.${dateFilter}`);
    }

    if (hasChip && keyword.length === 0) return t("empty.filters");

    return getEmptyDescription(t, keyword, range, category, groupId, groupName);
  };

  const description = getDescription();
  const icon = getEmptyIcon(
    keyword,
    range,
    category,
    groupId,
    appFilter !== null || dateFilter !== null,
  );
  // The first-run case: nothing copied yet, nothing filtered.
  const showCopyHint =
    noOtherFilter && appFilter === null && dateFilter === null;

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
  hasChipFilter: boolean,
) {
  if (keyword.length > 0) return "i-lucide:search-x";
  if (category !== null || hasChipFilter) return "i-lucide:list-filter";
  if (groupId !== null) return "i-lucide:layers";
  if (range === "favorite") return "i-lucide:star";

  return "i-lucide:clipboard";
}

export default ListEmpty;
