import { PROJECT_COLORS, TYPE_HEADER_COLORS } from "@/constants/brand";
import type { ClipboardItem } from "@/types/clipboard";
import { getTicket } from "./ticket";

type TypeSource = Pick<ClipboardItem, "codeLanguageName" | "kind" | "subKind">;

/** The card's type key: code first, then `subKind ?? kind`. Picks the tint, glyph and type name. */
export const cardTypeKey = (item: TypeSource) => {
  return item.codeLanguageName ? "code" : (item.subKind ?? item.kind);
};

/**
 * The color of a ticket project: derived from its letters, so it needs no storage and is the
 * same on every device. FNV-1a, with the high bits folded in: similar short keys spread out.
 */
export const projectColor = (project: string) => {
  let hash = 0x811c9dc5;
  for (const char of project) {
    hash = Math.imul(hash ^ char.charCodeAt(0), 0x01000193);
  }
  const index = ((hash ^ (hash >>> 15)) >>> 0) % PROJECT_COLORS.length;

  return PROJECT_COLORS[index] ?? PROJECT_COLORS[0];
};

/**
 * The card's color (`--card-tint`): the project's for a ticket, else the type's; text's for a
 * type without its own.
 */
export const cardTint = (item: Parameters<typeof getTicket>[0]) => {
  const ticket = getTicket(item);
  if (ticket) return projectColor(ticket.project);

  return TYPE_HEADER_COLORS[cardTypeKey(item)] ?? TYPE_HEADER_COLORS.text;
};
