import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import {
  canDeleteItem,
  type DeleteRules,
  getAllowedClipboardActions,
  getItemPinboards,
  getOpenClipboardAction,
  getPasteFormat,
} from "./itemActions";

const allowAll: DeleteRules = {
  deleteFavoriteItems: true,
  deleteFavoriteItemsOnlyInFavoriteGroup: false,
  deletePinnedItems: true,
  inFavoriteRange: false,
};
const item = (patch: Partial<ClipboardItem>) => {
  return {
    id: "x",
    isFavorite: false,
    isPinned: false,
    ...patch,
  } as ClipboardItem;
};

describe("canDeleteItem", () => {
  it("protects pinned items unless allowed", () => {
    expect(canDeleteItem(item({ isPinned: true }), allowAll)).toBe(true);
    expect(
      canDeleteItem(item({ isPinned: true }), {
        ...allowAll,
        deletePinnedItems: false,
      }),
    ).toBe(false);
  });

  it("protects favorites by their own switches", () => {
    const favorite = item({ isFavorite: true });

    expect(canDeleteItem(favorite, allowAll)).toBe(true);
    expect(
      canDeleteItem(favorite, { ...allowAll, deleteFavoriteItems: false }),
    ).toBe(false);
    expect(
      canDeleteItem(favorite, {
        ...allowAll,
        deleteFavoriteItemsOnlyInFavoriteGroup: true,
      }),
    ).toBe(false);
    expect(
      canDeleteItem(favorite, {
        ...allowAll,
        deleteFavoriteItemsOnlyInFavoriteGroup: true,
        inFavoriteRange: true,
      }),
    ).toBe(true);
  });

  it("always allows ordinary items", () => {
    expect(
      canDeleteItem(item({}), {
        deleteFavoriteItems: false,
        deleteFavoriteItemsOnlyInFavoriteGroup: true,
        deletePinnedItems: false,
        inFavoriteRange: false,
      }),
    ).toBe(true);
  });
});

describe("action filters", () => {
  it("drop delete only for protected items", () => {
    expect(getAllowedClipboardActions(["copy", "delete"], true)).toEqual([
      "copy",
      "delete",
    ]);
    expect(getAllowedClipboardActions(["copy", "delete"], false)).toEqual([
      "copy",
    ]);
    expect(getAllowedClipboardActions(void 0, false)).toBeUndefined();
  });

  it("finds the first open action", () => {
    expect(getOpenClipboardAction(["copy", "revealInFinder"])).toBe(
      "revealInFinder",
    );
    expect(getOpenClipboardAction(["copy", "paste"])).toBeUndefined();
  });
});

describe("getItemPinboards", () => {
  it("keeps pinboard order", () => {
    const groups = [
      { id: "g1", name: "One" },
      { id: "g2", name: "Two" },
      { id: "g3", name: "Three" },
    ] as Parameters<typeof getItemPinboards>[1];

    expect(
      getItemPinboards(item({ groupIds: "g3,g1" }), groups).map((group) => {
        return group.id;
      }),
    ).toEqual(["g1", "g3"]);
  });
});

describe("getPasteFormat", () => {
  it("maps the paste-as entries and nothing else", () => {
    expect(getPasteFormat("pasteAsMarkdown")).toBe("markdown");
    expect(getPasteFormat("pasteAsMarkdownLink")).toBe("markdownLink");
    expect(getPasteFormat("pasteAsCodeBlock")).toBe("codeBlock");
    expect(getPasteFormat("pasteAsInlineCode")).toBe("inlineCode");
    expect(getPasteFormat("pasteAsRichText")).toBe("richText");
    expect(getPasteFormat("pasteAsJsonPretty")).toBe("jsonPretty");
    expect(getPasteFormat("pasteAsJsonCompact")).toBe("jsonCompact");
    expect(getPasteFormat("pasteAsColoredCode")).toBe("coloredCode");
    expect(getPasteFormat("pasteAsSqlFormatted")).toBe("sqlFormatted");
    expect(getPasteFormat("pasteAsXmlIndented")).toBe("xmlIndented");
    expect(getPasteFormat("pasteAsWithoutPrompts")).toBe("withoutPrompts");
    expect(getPasteFormat("pasteAsCleanLink")).toBe("cleanLink");
    expect(getPasteFormat("pasteAsImageText")).toBe("imageText");
    expect(getPasteFormat("pasteAsSingleLine")).toBe("singleLine");
    expect(getPasteFormat("pasteAsCleanText")).toBe("cleanText");
    expect(getPasteFormat("pasteAsUppercase")).toBe("uppercase");
    expect(getPasteFormat("pasteAsLowercase")).toBe("lowercase");
    expect(getPasteFormat("pasteAsCapitalized")).toBe("capitalized");
    expect(getPasteFormat("pasteAs")).toBe(void 0);
    expect(getPasteFormat("paste")).toBe(void 0);
  });
});
