import type { ClipboardItem } from "@/types/clipboard";
import { evaluateCalc } from "./calc";
import { getTicket, type Ticket } from "./ticket";
import { localDay } from "./timeline";

const HEADLINE_TEXT_CHARS = 24;
const LARGE_TEXT_CHARS = 60;
const MEDIUM_TEXT_CHARS = 140;
/** Rust's `SUMMARY_MAX_CHARS` (`src-tauri/src/clipboard/ingest.rs`): longer text is cut there. */
const SUMMARY_MAX_CHARS = 256;
const MAX_TABLE_ROWS = 6;
const MAX_TABLE_COLUMNS = 4;
const MAX_TABLE_CELL_CHARS = 40;
/** Spaces that group digits: a plain space, a no-break space and a narrow no-break space. */
const GROUP_SPACE = " \u00A0\u202F";
const CURRENCY_SYMBOLS: Record<string, string> = {
  $: "USD",
  "£": "GBP",
  "¥": "JPY",
  "€": "EUR",
};
const AMOUNT_PATTERN = new RegExp(
  `^(-)?(?:([€£$¥]|EUR|USD|GBP|CHF|JPY|CNY)[${GROUP_SPACE}]?(\\d(?:[\\d.,'${GROUP_SPACE}]*\\d)?)|(\\d(?:[\\d.,'${GROUP_SPACE}]*\\d)?)[${GROUP_SPACE}]?([€£$¥]|EUR|USD|GBP|CHF|JPY|CNY))$`,
);
/** An integer in groups of 3 with one kind of separator (`1.240.000`, `1'240`). */
const GROUPED_INTEGER = new RegExp(
  `^\\d{1,3}([.,'${GROUP_SPACE}])\\d{3}(?:\\1\\d{3})*$`,
);
const ISO_DATE =
  /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::(\d{2}))?(Z|[+-]\d{2}:\d{2})?)?$/;
const DAY_FIRST_DATE =
  /^(\d{1,2})([/.-])(\d{1,2})\2(\d{4})(?: (\d{1,2}):(\d{2})(?::(\d{2}))?)?$/;
const ISO_DATE_WITH_SPACE_TIME =
  /^(\d{4})-(\d{2})-(\d{2}) (\d{1,2}):(\d{2})(?::(\d{2}))?$/;
const MONTH_DAYS = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const graphemes =
  typeof Intl.Segmenter === "function"
    ? new Intl.Segmenter(void 0, { granularity: "grapheme" })
    : null;

type TextTier = "headline" | "large" | "medium" | "long";
/** Whether the copied date had a time, and with seconds. */
type DateTimePrecision = "none" | "minutes" | "seconds";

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
  | { kind: "ticket"; ticket: Ticket }
  | { kind: "number" | "phone"; formatted: string }
  | { kind: "iban"; countryCode: string; formatted: string }
  | { kind: "date"; date: Date; time: DateTimePrecision }
  | { kind: "amount"; currency: string; value: number }
  | { kind: "calc"; result: number }
  | { kind: "table"; columns: number; rows: string[][] }
  | { kind: "text"; tier: TextTier };

/**
 * Selects the card's presentation from the fields already prepared for the shelf. `locale` is
 * the UI language: it decides the order of slashed dates and the currency of `¥`.
 */
export function getCardShape(item: ClipboardItem, locale: string): CardShape {
  if (item.kind === "image" || item.kind === "files")
    return { kind: item.kind };
  if (item.isSensitive) return { kind: "secret" };
  if (item.codeLines) return { kind: "code" };
  if (item.subKind === "color" && item.colorPreview) return { kind: "color" };
  if (item.subKind === "url") return { kind: "link" };
  if (item.subKind === "email" || item.subKind === "path")
    return { kind: item.subKind };

  const ticket = getTicket(item);
  if (ticket) return { kind: "ticket", ticket };

  const summary = item.summary ?? "";
  // Browsers and mail apps copy an IBAN or a code as HTML / RTF; the card shows its plain text.
  const isText =
    item.subKind === null || item.subKind === "rtf" || item.subKind === "html";
  if (isText) {
    // A text of exactly 256 characters that Rust did not cut also loses its last table row.
    const isCut = Array.from(summary).length >= SUMMARY_MAX_CHARS;
    const shape = getPlainTextShape(summary.trim(), locale, isCut);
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
function getPlainTextShape(
  text: string,
  locale: string,
  isCut: boolean,
): CardShape | null {
  if (isEmojiOnly(text)) return { kind: "emoji" };

  const digits = text.replace(/\D/g, "");
  // At most one hyphen: regrouping a date like 2026-12-19 would hide what it is. A hyphen with
  // spaces on both sides is a subtraction (`100 - 50`).
  const isCode = /^[\d\s]+(?:-[\d\s]+)?$/.test(text) && !/\s-\s/.test(text);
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

  const date = parseDate(text, locale);
  // An impossible date (31/02/2026) stays text instead of becoming a division.
  if (date !== void 0) return date;

  const amount = parseAmount(text, locale);
  if (amount) return amount;

  const result = evaluateCalc(text);
  if (result !== null) return { kind: "calc", result };

  return parseTable(text, isCut);
}

/**
 * Returns the date shape, null for a date-shaped text that is not a real date, or undefined
 * when the text is not shaped like a date at all.
 */
function parseDate(text: string, locale: string): CardShape | null | undefined {
  const iso = ISO_DATE.exec(text) ?? ISO_DATE_WITH_SPACE_TIME.exec(text);
  if (iso) {
    const [, year, month, day, hour, minute, second, offset] = iso;

    return makeDate(
      [year, month, day, hour, minute, second].map(toNumber),
      offset,
    );
  }

  const dayFirst = DAY_FIRST_DATE.exec(text);
  if (!dayFirst) return void 0;

  const [, first, separator, second, year, hour, minute, seconds] = dayFirst;
  // Only the slashed form follows the US order; dots and dashes stay day-first.
  const isMonthFirst = separator === "/" && locale === "en-US";
  const [day, month] = isMonthFirst ? [second, first] : [first, second];

  return makeDate([year, month, day, hour, minute, seconds].map(toNumber));
}

/**
 * Validates every field and builds the instant: local wall time, or the given UTC offset.
 */
function makeDate(
  fields: Array<number | undefined>,
  offset?: string,
): CardShape | null {
  const [year = 0, month = 0, day = 0, hour, minute = 0, second] = fields;
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const monthDays =
    (MONTH_DAYS[month - 1] ?? 0) + (leap && month === 2 ? 1 : 0);

  if (month < 1 || month > 12 || day < 1 || day > monthDays) return null;
  if ((hour ?? 0) > 23 || minute > 59 || (second ?? 0) > 59) return null;

  const time: DateTimePrecision =
    hour === void 0 ? "none" : second === void 0 ? "minutes" : "seconds";
  // `new Date(year, …)` maps years below 100 to the 1900s; the setters do not.
  const date = new Date(0);

  if (offset === void 0) {
    date.setFullYear(year, month - 1, day);
    date.setHours(hour ?? 0, minute, second ?? 0, 0);

    return { date, kind: "date", time };
  }

  const [, sign, offsetHours = "0", offsetMinutesPart = "0"] =
    /^([+-])(\d{2}):(\d{2})$/.exec(offset) ?? [];
  if (Number(offsetHours) > 23 || Number(offsetMinutesPart) > 59) return null;

  const offsetMinutes =
    (sign === "-" ? -1 : 1) *
    (Number(offsetHours) * 60 + Number(offsetMinutesPart));

  date.setUTCFullYear(year, month - 1, day);
  date.setUTCHours(hour ?? 0, minute - offsetMinutes, second ?? 0, 0);

  return { date, kind: "date", time };
}

/**
 * Reads a currency and a number in either order, with the usual grouping and decimal marks.
 */
function parseAmount(text: string, locale: string): CardShape | null {
  const match = AMOUNT_PATTERN.exec(text);
  if (!match) return null;

  const [, minus, before, numberAfter, numberBefore, after] = match;
  const symbol = before ?? after ?? "";
  const value = parseAmountNumber(numberAfter ?? numberBefore ?? "");
  if (value === null) return null;

  const currency =
    symbol === "¥" && locale === "zh-CN"
      ? "CNY"
      : (CURRENCY_SYMBOLS[symbol] ?? symbol);

  return { currency, kind: "amount", value: minus ? -value : value };
}

/**
 * When both `.` and `,` occur the last one is the decimal mark; a single kind followed by
 * exactly 3 digits is grouping, otherwise decimal. Groups must be of 3 digits.
 */
function parseAmountNumber(raw: string): number | null {
  const lastDot = raw.lastIndexOf(".");
  const lastComma = raw.lastIndexOf(",");
  const lastMark = Math.max(lastDot, lastComma);
  const isDecimal =
    lastMark >= 0 &&
    ((lastDot >= 0 && lastComma >= 0) || raw.length - lastMark - 1 !== 3);

  const integer = isDecimal ? raw.slice(0, lastMark) : raw;
  const fraction = isDecimal ? raw.slice(lastMark + 1) : "";
  if (isDecimal && !/^\d{1,2}$/.test(fraction)) return null;

  const grouped = GROUPED_INTEGER.exec(integer);
  if (!/^\d+$/.test(integer) && !grouped) return null;
  if (grouped && isDecimal && grouped[1] === raw[lastMark]) return null;
  // Real grouping never starts with a zero group: `€0.500` is not 500 euros.
  if (grouped && integer.startsWith("0")) return null;

  return Number(`${integer.replace(/\D/g, "")}.${fraction || "0"}`);
}

/**
 * Splits tab-separated lines, or `;` / `,` separated lines without quotes and with short
 * cells. A summary cut by Rust loses its last, partial line.
 */
function parseTable(text: string, isCut: boolean): CardShape | null {
  const lines = text.split(/\r?\n/);
  if (isCut) lines.pop();
  if (lines.length < 2) return null;

  // Rows split by `separator`, or null unless every line has the same number of cells (≥ 2).
  const splitBy = (separator: string) => {
    const rows = lines.map((line) => {
      return line.split(separator);
    });
    const columns = rows[0]?.length ?? 0;
    const isEven = rows.every((row) => {
      return row.length === columns;
    });

    return columns > 1 && isEven ? rows : null;
  };

  // `;` / `,` tables also need short cells, so prose with commas stays text.
  const isDelimited = (rows: string[][] | null): rows is string[][] => {
    return Boolean(
      rows?.every((row) => {
        return row.every((cell) => {
          return cell.trim().length <= MAX_TABLE_CELL_CHARS;
        });
      }),
    );
  };

  const tabbed = splitBy("\t");
  const semicolons = text.includes('"') ? null : splitBy(";");
  // Chat text writes ", " ("Sì, grazie" / "No, dopo"): a comma table needs 3+ columns, or no
  // comma followed by a space (`nome,email` CSV).
  const commaRows = text.includes('"') ? null : splitBy(",");
  const commas =
    commaRows && ((commaRows[0]?.length ?? 0) >= 3 || !/, /.test(text))
      ? commaRows
      : null;
  const rows =
    tabbed ??
    (isDelimited(semicolons) ? semicolons : null) ??
    (isDelimited(commas) ? commas : null);
  if (!rows) return null;

  return {
    columns: rows[0]?.length ?? 0,
    kind: "table",
    rows: rows.slice(0, MAX_TABLE_ROWS).map((row) => {
      return row.slice(0, MAX_TABLE_COLUMNS).map((cell) => {
        return cell.trim();
      });
    }),
  };
}

/**
 * Reads an optional date or time field.
 */
function toNumber(value: string | undefined): number | undefined {
  return value === void 0 ? void 0 : Number(value);
}

/**
 * Text lines of a date card: the day, the time when copied, and the distance in calendar days.
 */
export function formatCardDate(
  shape: { date: Date; time: DateTimePrecision },
  locale: string,
  now: Date,
) {
  const { date, time } = shape;
  const dayText = new Intl.DateTimeFormat(locale, {
    day: "numeric",
    month: "long",
    weekday: "long",
    ...(date.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }),
  }).format(date);
  const timeText =
    time === "none"
      ? null
      : new Intl.DateTimeFormat(locale, {
          timeStyle: time === "seconds" ? "medium" : "short",
        }).format(date);
  const relative = new Intl.RelativeTimeFormat(locale, {
    numeric: "auto",
  }).format(localDay(date) - localDay(now), "day");

  return {
    day: dayText.charAt(0).toLocaleUpperCase(locale) + dayText.slice(1),
    relative,
    time: timeText,
  };
}

/**
 * Formats a copied amount with its currency symbol and digit grouping.
 */
export function formatAmount(
  shape: Extract<CardShape, { kind: "amount" }>,
  locale: string,
): string {
  return new Intl.NumberFormat(locale, {
    currency: shape.currency,
    currencyDisplay: "narrowSymbol",
    style: "currency",
    // Italian would otherwise leave 1240,50 € ungrouped, unlike what was copied.
    useGrouping: true,
  }).format(shape.value);
}

/**
 * Formats a calculation result at the precision used on cards.
 */
export function formatCalcResult(result: number, locale: string): string {
  return new Intl.NumberFormat(locale, {
    maximumFractionDigits: 10,
  }).format(result);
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
