import { PREVIEW_TEXT_MAX_ROW_CHARS } from "./constants";

/**
 * Splits text into virtual rows, one per source line; the row wraps at word boundaries in CSS.
 * Only very long lines are cut (at a space when there is one), so one row never holds a huge DOM
 * text node.
 */
export function buildTextPreviewRows(text: string) {
  const rows: string[] = [];

  for (const line of text.split("\n")) {
    let rest = line;

    while (rest.length > PREVIEW_TEXT_MAX_ROW_CHARS) {
      const space = rest.lastIndexOf(" ", PREVIEW_TEXT_MAX_ROW_CHARS);
      let cut = space > 0 ? space + 1 : PREVIEW_TEXT_MAX_ROW_CHARS;
      // Never split a surrogate pair (emoji, rare CJK).
      if (/[\uD800-\uDBFF]/.test(rest[cut - 1] ?? "")) cut -= 1;

      rows.push(rest.slice(0, cut));
      rest = rest.slice(cut);
    }

    rows.push(rest);
  }

  return rows;
}

/**
 * Whether the text reads as code (shown in a monospace font, so indentation lines up): at least
 * two indented lines, or braces plus at least two lines ending like code. Prose with `;` lists
 * or one indented line stays proportional.
 */
export function looksLikeCode(text: string) {
  const lines = text.split("\n").filter((line) => {
    return line.trim().length > 0;
  });
  if (lines.length < 2) return false;

  const indented = lines.filter((line) => {
    return /^(\t| {2,})\S/.test(line);
  });
  if (indented.length >= 2) return true;

  if (!/[{}]/.test(text)) return false;

  const codeEndings = lines.filter((line) => {
    return /[{};]\s*$/.test(line);
  });

  return codeEndings.length >= 2;
}
