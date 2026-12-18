import type { ClipboardItem } from "@/types/clipboard";

export const MEDIUM_TEXT_CHARS = 140;

export type CardShape =
  | {
      kind:
        | "image"
        | "files"
        | "secret"
        | "code"
        | "color"
        | "link"
        | "email"
        | "path";
    }
  | { kind: "iban"; countryCode: string }
  | { kind: "text"; tier: "headline" | "large" | "medium" | "long" };

/**
 * Selects the card's presentation from the fields already prepared for the shelf.
 */
export function getCardShape(item: ClipboardItem): CardShape {
  if (item.kind === "image" || item.kind === "files")
    return { kind: item.kind };
  if (item.isSensitive) return { kind: "secret" };
  if (item.codeLines) return { kind: "code" };
  if (item.subKind === "color" && item.colorPreview) return { kind: "color" };
  if (item.subKind === "url") return { kind: "link" };
  if (item.subKind === "email" || item.subKind === "path")
    return { kind: item.subKind };

  const length = item.summary?.trim().length ?? 0;

  if (length <= 24) return { kind: "text", tier: "headline" };
  if (length <= 60) return { kind: "text", tier: "large" };
  if (length <= MEDIUM_TEXT_CHARS) return { kind: "text", tier: "medium" };

  return { kind: "text", tier: "long" };
}
