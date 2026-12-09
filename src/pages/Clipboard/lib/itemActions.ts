import type {
  ClipboardAction,
  ClipboardGroupRecord,
  ClipboardItem,
  PasteFormat,
} from "@/types/clipboard";
import type { ItemAction } from "@/types/settings";
import { getItemGroupIds } from "@/utils/clipboardItem";

/** The delete protection switches from the settings, plus whether the favorites view is open. */
export interface DeleteRules {
  deleteFavoriteItems: boolean;
  deleteFavoriteItemsOnlyInFavoriteGroup: boolean;
  deletePinnedItems: boolean;
  inFavoriteRange: boolean;
}

const OPEN_ACTIONS: ClipboardAction[] = [
  "openLink",
  "sendEmail",
  "revealInFinder",
  "revealInExplorer",
];

/** The "paste as" menu entries and the format each one pastes. */
const PASTE_AS_FORMATS: Partial<Record<ClipboardAction, PasteFormat>> = {
  pasteAsCodeBlock: "codeBlock",
  pasteAsColoredCode: "coloredCode",
  pasteAsInlineCode: "inlineCode",
  pasteAsJsonCompact: "jsonCompact",
  pasteAsJsonPretty: "jsonPretty",
  pasteAsMarkdown: "markdown",
  pasteAsMarkdownLink: "markdownLink",
  pasteAsRichText: "richText",
  pasteAsSqlFormatted: "sqlFormatted",
  pasteAsWithoutPrompts: "withoutPrompts",
  pasteAsXmlIndented: "xmlIndented",
};

/**
 * The format a "paste as" menu entry pastes, or undefined for any other action.
 */
export function getPasteFormat(action: ClipboardAction) {
  return PASTE_AS_FORMATS[action];
}

/**
 * Whether the item may be deleted: favorites / pinned items follow their own protection switch.
 * Only hides the delete action; Rust `trash::is_deletable` applies the same rule and decides.
 */
export function canDeleteItem(item: ClipboardItem, rules: DeleteRules) {
  if (item.isPinned && !rules.deletePinnedItems) return false;

  if (!item.isFavorite) return true;

  if (!rules.deleteFavoriteItems) return false;

  if (!rules.deleteFavoriteItemsOnlyInFavoriteGroup) return true;

  return rules.inFavoriteRange;
}

/**
 * Filters the context-menu actions by the protection rules, so protected items show no delete.
 */
export function getAllowedClipboardActions(
  actions: ClipboardAction[] | undefined,
  deletable: boolean,
) {
  if (deletable) return actions;

  return actions?.filter((action) => {
    return action !== "delete";
  });
}

/**
 * Filters the hover quick actions by the protection rules, so protected items show no delete
 * button.
 */
export function getAllowedItemActions(
  actions: readonly ItemAction[],
  deletable: boolean,
) {
  if (deletable) return [...actions];

  return actions.filter((action) => {
    return action !== "delete";
  });
}

/**
 * Takes the "open" action Cmd/Ctrl+O can run from the context actions the backend declared.
 */
export function getOpenClipboardAction(actions: ClipboardAction[] | undefined) {
  return actions?.find((action) => {
    return OPEN_ACTIONS.includes(action);
  });
}

/**
 * Pinboards (custom groups) the item belongs to, in pinboard order, for the card dots.
 */
export function getItemPinboards(
  item: ClipboardItem,
  groups: ClipboardGroupRecord[],
) {
  const ids = new Set(getItemGroupIds(item));

  return groups.filter((group) => {
    return ids.has(group.id);
  });
}
