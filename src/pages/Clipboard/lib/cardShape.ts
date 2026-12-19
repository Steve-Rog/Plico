import type { ClipboardItem } from "@/types/clipboard";

const HEADLINE_TEXT_CHARS = 24;
const LARGE_TEXT_CHARS = 60;
const MEDIUM_TEXT_CHARS = 140;
const graphemes =
  typeof Intl.Segmenter === "function"
    ? new Intl.Segmenter(void 0, { granularity: "grapheme" })
    : null;

type TextTier = "headline" | "large" | "medium" | "long";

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
        | "path"
        | "emoji";
    }
  | { kind: "number" | "phone"; formatted: string }
  | { kind: "iban"; countryCode: string; formatted: string }
  | { kind: "text"; tier: TextTier };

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

  const summary = item.summary ?? "";
  // Browsers and mail apps copy an IBAN or a code as HTML / RTF; the card shows its plain text.
  const isText =
    item.subKind === null || item.subKind === "rtf" || item.subKind === "html";
  if (isText) {
    const shape = getPlainTextShape(summary.trim());
    if (shape) return shape;
  }

  return { kind: "text", tier: getCardTextTier(summary) };
}

/**
 * Uses both the trimmed length and the original line breaks to size a summary.
 */
export function getCardTextTier(summary: string): TextTier {
  const length = summary.trim().length;
  const lines = summary.split("\n").length;

  if (length <= HEADLINE_TEXT_CHARS && lines <= 2) return "headline";
  if (length <= LARGE_TEXT_CHARS && lines <= 3) return "large";
  if (length <= MEDIUM_TEXT_CHARS && lines <= 6) return "medium";

  return "long";
}

/**
 * Recognizes shapes that change only the presentation of plain text.
 */
function getPlainTextShape(text: string): CardShape | null {
  if (isEmojiOnly(text)) return { kind: "emoji" };

  const digits = text.replace(/\D/g, "");
  // At most one hyphen: regrouping a date like 2026-12-19 would hide what it is.
  const isCode = /^[\d\s]+(?:-[\d\s]+)?$/.test(text);
  if (isCode && digits.length >= 4 && digits.length <= 8) {
    const split = Math.floor(digits.length / 2);
    const formatted =
      digits.length === 4
        ? digits
        : `${digits.slice(0, split)} ${digits.slice(split)}`;

    return { formatted, kind: "number" };
  }

  const iban = text.replace(/\s/g, "").toUpperCase();
  if (isIban(iban)) {
    return {
      countryCode: iban.slice(0, 2),
      formatted: iban.replace(/.{4}(?=.)/g, "$& "),
      kind: "iban",
    };
  }

  const international =
    /^(?:\+|00)[\d\s().-]+$/.test(text) && digits.length >= 8;
  const domestic =
    /^[\d\s().-]+$/.test(text) && /[\s().-]/.test(text) && digits.length >= 9;
  if (digits.length <= 15 && (international || domestic)) {
    return { formatted: text.replace(/\s+/g, " "), kind: "phone" };
  }

  return null;
}

/**
 * Counts whole pictographic graphemes so modifiers and ZWJ sequences stay together.
 */
function isEmojiOnly(text: string): boolean {
  if (!graphemes) return false;

  let count = 0;

  for (const { segment } of graphemes.segment(text)) {
    if (!segment.trim()) continue;

    count += 1;
    if (count > 3 || !/\p{Extended_Pictographic}/u.test(segment)) return false;
  }

  return count > 0;
}

/**
 * Checks the ISO 13616 remainder incrementally to keep the value within integer precision.
 */
function isIban(iban: string): boolean {
  if (!/^[A-Z]{2}\d{2}[A-Z0-9]{11,30}$/.test(iban)) return false;

  let remainder = 0;
  for (const char of iban.slice(4) + iban.slice(0, 4)) {
    const code = char.charCodeAt(0);
    remainder =
      char <= "9"
        ? (remainder * 10 + code - 48) % 97
        : (remainder * 100 + code - 55) % 97;
  }

  return remainder === 1;
}
