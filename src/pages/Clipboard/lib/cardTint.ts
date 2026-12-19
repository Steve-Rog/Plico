import { TYPE_HEADER_COLORS } from "@/constants/brand";
import type { ClipboardItem } from "@/types/clipboard";

type TintSource = Pick<ClipboardItem, "codeLanguageName" | "kind" | "subKind">;

/** The card's type key: code first, then `subKind ?? kind`. Picks the tint, glyph and type name. */
export const cardTypeKey = (item: TintSource) => {
  return item.codeLanguageName ? "code" : (item.subKind ?? item.kind);
};

/** The card's type color (`--card-tint`); text's for a type without its own. */
export const cardTint = (item: TintSource) => {
  return TYPE_HEADER_COLORS[cardTypeKey(item)] ?? TYPE_HEADER_COLORS.text;
};
