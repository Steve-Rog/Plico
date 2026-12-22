import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import {
  formatAmount,
  formatCalcResult,
  formatCardDate,
  getCardShape,
} from "./cardShape";

describe("formatAmount", () => {
  it.each([
    ["it-IT", "EUR", 1240.5, "1.240,50\u00a0€"],
    ["en-US", "USD", -1240.5, "-$1,240.50"],
  ] as const)(
    "formats a grouped %s amount",
    (locale, currency, value, text) => {
      expect(formatAmount({ currency, kind: "amount", value }, locale)).toBe(
        text,
      );
    },
  );
});

describe("formatCalcResult", () => {
  it.each([
    ["it-IT", 1 / 3, "0,3333333333"],
    ["en-US", 1234.125, "1,234.125"],
  ] as const)("formats a result in %s", (locale, result, text) => {
    expect(formatCalcResult(result, locale)).toBe(text);
  });
});

const item: ClipboardItem = {
  content: "",
  contentHash: "fixture",
  createdAt: "2026-01-01T00:00:00Z",
  fileTypes: null,
  groupId: null,
  height: null,
  id: "fixture",
  isFavorite: false,
  isPinned: false,
  isSensitive: false,
  kind: "text",
  note: null,
  platform: "macos",
  searchText: null,
  size: null,
  sourceAppId: null,
  sourceDeviceId: null,
  sourceDeviceName: null,
  subKind: null,
  summary: null,
  updatedAt: "2026-01-01T00:00:00Z",
  useCount: 1,
  width: null,
};
const IBAN = "IT60X0542811101000000123456";

describe("getCardShape", () => {
  it.each([
    [null, "headline"],
    [`  ${"a".repeat(24)}  `, "headline"],
    ["a".repeat(25), "large"],
    ["a".repeat(60), "large"],
    ["a".repeat(61), "medium"],
    ["a".repeat(140), "medium"],
    ["a".repeat(141), "long"],
    ["a\nb", "headline"],
    ["\na\n", "large"],
    ["a\nb\nc\nd", "medium"],
    ["a\nb\nc\nd\ne\nf", "medium"],
    ["a\nb\nc\nd\ne\nf\ng", "long"],
  ])("selects the text tier for %j", (summary, tier) => {
    expect(getCardShape({ ...item, summary }, "it-IT")).toEqual({
      kind: "text",
      tier,
    });
  });

  it.each(["👍", "🎉🎉", "👨‍👩‍👧", "👍🏽 🎉 👨‍👩‍👧"])(
    "recognizes emoji-only text %s",
    (summary) => {
      expect(getCardShape({ ...item, summary }, "it-IT")).toEqual({
        kind: "emoji",
      });
    },
  );

  it.each([
    ["4829", "4829"],
    ["48 291", "48 291"],
    ["482913", "482 913"],
    ["482\n913", "482 913"],
    ["482-9130", "482 9130"],
    ["48291305", "4829 1305"],
  ])("groups the numeric code %s", (summary, formatted) => {
    expect(getCardShape({ ...item, summary }, "it-IT")).toEqual({
      formatted,
      kind: "number",
    });
  });

  it.each([IBAN, "it60 x054 2811 1010 0000 0123 456"])(
    "checks and groups the IBAN %s",
    (summary) => {
      expect(getCardShape({ ...item, summary }, "it-IT")).toEqual({
        countryCode: "IT",
        formatted: "IT60 X054 2811 1010 0000 0123 456",
        kind: "iban",
      });
    },
  );

  it.each([
    ["+39 347 123 4567", "+39 347 123 4567"],
    ["0039 347 1234567", "0039 347 1234567"],
    ["347  123 4567", "347 123 4567"],
    ["+12345678", "+12345678"],
    ["+123456789012345", "+123456789012345"],
    ["12 345 6789", "12 345 6789"],
  ])("preserves the phone groups in %s", (summary, formatted) => {
    expect(getCardShape({ ...item, summary }, "it-IT")).toEqual({
      formatted,
      kind: "phone",
    });
  });

  it.each([
    "🎉 ok",
    "🎉🎉🎉🎉",
    "482",
    "482913050",
    "+391234",
    "IT60X0542811101000000123457",
    "3471234567",
    "+1234567",
    "+1234567890123456",
  ])("leaves %s as text", (summary) => {
    expect(getCardShape({ ...item, summary }, "it-IT").kind).toBe("text");
  });

  it.each([
    "👍",
    "482913",
    IBAN,
    "+39 347 123 4567",
    "Testo breve",
    "SK-2342",
    "2026-12-19",
    "€ 1.240,50",
    "1240*0,22",
    "a\tb\nc\td",
  ])("keeps sensitive text in the secret shape for %s", (summary) => {
    expect(
      getCardShape({ ...item, isSensitive: true, summary }, "it-IT"),
    ).toEqual({
      kind: "secret",
    });
  });

  it.each<[Partial<ClipboardItem>, string]>([
    [{ isSensitive: true, kind: "image" }, "image"],
    [{ isSensitive: true, kind: "files" }, "files"],
    [{ codeLines: ["code"], isSensitive: true, subKind: "url" }, "secret"],
    [{ isSensitive: true, subKind: "url" }, "secret"],
    [{ codeLines: ["code"], subKind: "email" }, "code"],
    [{ colorPreview: "#FF9563", subKind: "color" }, "color"],
    [{ subKind: "color" }, "text"],
    [{ subKind: "url" }, "link"],
    [{ subKind: "email" }, "email"],
    [{ subKind: "path" }, "path"],
    [{ subKind: "rtf" }, "iban"],
    [{ subKind: "html" }, "iban"],
    [{ subKind: "html", summary: "Testo formattato" }, "text"],
    [{ summary: "SK-2342" }, "ticket"],
    [{ subKind: "url", summary: "SK-2342" }, "link"],
    [{ summary: "2026-12-19" }, "date"],
    [{ subKind: "rtf", summary: "$1,240.50" }, "amount"],
    [{ subKind: "html", summary: "Anno\tTotale\n2026\t12" }, "table"],
    [{ subKind: "color", summary: "1+1" }, "text"],
    [{ subKind: "url", summary: "2026-12-19" }, "link"],
  ])("respects the precedence of %j", (fields, kind) => {
    expect(
      getCardShape({ ...item, summary: IBAN, ...fields }, "it-IT").kind,
    ).toBe(kind);
  });
});

describe("date shape", () => {
  it.each<[string, string, Date, string]>([
    ["2026-12-19", "it-IT", new Date(2026, 11, 19), "none"],
    ["19/12/2026", "it-IT", new Date(2026, 11, 19), "none"],
    ["19.12.2026", "it-IT", new Date(2026, 11, 19), "none"],
    ["19-12-2026", "it-IT", new Date(2026, 11, 19), "none"],
    ["5/3/2026", "it-IT", new Date(2026, 2, 5), "none"],
    ["05/03/2026", "en-US", new Date(2026, 4, 3), "none"],
    ["12/19/2026", "en-US", new Date(2026, 11, 19), "none"],
    ["19.12.2026", "en-US", new Date(2026, 11, 19), "none"],
    ["19-12-2026", "en-US", new Date(2026, 11, 19), "none"],
    ["2026-12-19 14:30", "it-IT", new Date(2026, 11, 19, 14, 30), "minutes"],
    ["19/12/2026 9:05:07", "it-IT", new Date(2026, 11, 19, 9, 5, 7), "seconds"],
    ["2026-12-19T14:30", "it-IT", new Date(2026, 11, 19, 14, 30), "minutes"],
    [
      "2026-12-19T14:30:15Z",
      "it-IT",
      new Date(Date.UTC(2026, 11, 19, 14, 30, 15)),
      "seconds",
    ],
    [
      "2026-12-19T10:30+01:00",
      "it-IT",
      new Date(Date.UTC(2026, 11, 19, 9, 30)),
      "minutes",
    ],
    [
      "2026-12-19T22:00-05:30",
      "it-IT",
      new Date(Date.UTC(2026, 11, 20, 3, 30)),
      "minutes",
    ],
    ["29/02/2028", "it-IT", new Date(2028, 1, 29), "none"],
  ])("reads %s in %s", (summary, locale, date, time) => {
    expect(getCardShape({ ...item, summary }, locale)).toEqual({
      date,
      kind: "date",
      time,
    });
  });

  it.each<[string, string]>([
    ["31/02/2026", "it-IT"],
    ["29/02/2026", "it-IT"],
    ["12/19/2026", "it-IT"],
    ["19/12/2026", "en-US"],
    ["2026-13-01", "it-IT"],
    ["2026-12-19 24:00", "it-IT"],
    ["2026-12-19 10:60", "it-IT"],
    ["19/12/26", "it-IT"],
    ["2026-12-19T10:30+25:00", "it-IT"],
    ["2026-12-19T10:30+05:99", "it-IT"],
    ["2026-1-5", "it-IT"],
  ])("leaves %s in %s as text", (summary, locale) => {
    expect(getCardShape({ ...item, summary }, locale).kind).toBe("text");
  });

  it("describes the day, the time and the distance", () => {
    const now = new Date(2026, 11, 19, 15);

    expect(
      formatCardDate(
        { date: new Date(2026, 11, 23, 14, 30), time: "minutes" },
        "it-IT",
        now,
      ),
    ).toEqual({
      day: "Mercoledì 23 dicembre",
      relative: "tra 4 giorni",
      time: "14:30",
    });
    expect(
      formatCardDate(
        { date: new Date(2026, 11, 20), time: "none" },
        "en-US",
        now,
      ),
    ).toEqual({ day: "Sunday, December 20", relative: "tomorrow", time: null });
    expect(
      formatCardDate(
        { date: new Date(2027, 0, 4, 9, 5, 7), time: "seconds" },
        "it-IT",
        now,
      ),
    ).toEqual({
      day: "Lunedì 4 gennaio 2027",
      relative: "tra 16 giorni",
      time: "09:05:07",
    });
    expect(
      formatCardDate(
        { date: new Date(2026, 11, 19), time: "none" },
        "it-IT",
        now,
      ).relative,
    ).toBe("oggi");
  });
});

describe("amount shape", () => {
  it.each<[string, string, string, number]>([
    ["€ 1.240,50", "it-IT", "EUR", 1240.5],
    ["1.240,50 €", "it-IT", "EUR", 1240.5],
    ["$1,240.50", "it-IT", "USD", 1240.5],
    ["1240 EUR", "it-IT", "EUR", 1240],
    ["CHF 12.50", "it-IT", "CHF", 12.5],
    ["-€5", "it-IT", "EUR", -5],
    ["£0,5", "it-IT", "GBP", 0.5],
    ["1,240 €", "it-IT", "EUR", 1240],
    ["CHF 1'240.50", "it-IT", "CHF", 1240.5],
    ["1 240 000,99 €", "it-IT", "EUR", 1240000.99],
    ["1\u202F240,50\u00A0€", "it-IT", "EUR", 1240.5],
    ["USD1240", "it-IT", "USD", 1240],
    ["¥1200", "it-IT", "JPY", 1200],
    ["¥1200", "zh-CN", "CNY", 1200],
    ["CNY 88.8", "en-US", "CNY", 88.8],
  ])("reads %s in %s", (summary, locale, currency, value) => {
    expect(getCardShape({ ...item, summary }, locale)).toEqual({
      currency,
      kind: "amount",
      value,
    });
  });

  it.each([
    "€",
    "€ ",
    "eur 12",
    "€ 1.2345",
    "€ 1.240.50",
    "1.24.000 €",
    "€ 12,345,67",
    "€ 1.240,505",
    "€ 5 €",
    "5 - €",
    "€-5",
    "€ 1 240.000",
    "€0.500",
    "0,123 €",
  ])("leaves %s as text", (summary) => {
    expect(getCardShape({ ...item, summary }, "it-IT").kind).toBe("text");
  });
});

describe("calculation shape", () => {
  it.each<[string, number]>([
    ["1240*0,22", 272.8],
    ["(2+3)×4", 20],
    ["10 / 4 =", 2.5],
    ["12 - 3", 9],
    ["9 ÷ 3", 3],
    ["-(2+3)*2", -10],
    ["100 - 50", 50],
    ["1000 - 500", 500],
  ])("evaluates %s", (summary, result) => {
    const shape = getCardShape({ ...item, summary }, "it-IT");

    expect(shape.kind).toBe("calc");
    expect(shape.kind === "calc" && shape.result).toBeCloseTo(result, 10);
  });

  it("keeps a hyphenated code as a number", () => {
    expect(getCardShape({ ...item, summary: "482-9130" }, "it-IT").kind).toBe(
      "number",
    );
  });

  it.each(["1/0", "2^3", "12-3", "1+", "(1+2"])(
    "leaves %s as text",
    (summary) => {
      expect(getCardShape({ ...item, summary }, "it-IT").kind).toBe("text");
    },
  );
});

describe("table shape", () => {
  it.each<[string, number, string[][]]>([
    [
      "Nome\tCittà\tTotale\nAnna\tRoma\t12\nLuca\tMilano\t7",
      3,
      [
        ["Nome", "Città", "Totale"],
        ["Anna", "Roma", "12"],
        ["Luca", "Milano", "7"],
      ],
    ],
    [
      "Mese;Ore\nGennaio;12,5\nFebbraio;9",
      2,
      [
        ["Mese", "Ore"],
        ["Gennaio", "12,5"],
        ["Febbraio", "9"],
      ],
    ],
    [
      "id, nome, città\n1, Anna, Roma\n2, Luca, Milano",
      3,
      [
        ["id", "nome", "città"],
        ["1", "Anna", "Roma"],
        ["2", "Luca", "Milano"],
      ],
    ],
    [
      "nome,email\nmario,m@example.com",
      2,
      [
        ["nome", "email"],
        ["mario", "m@example.com"],
      ],
    ],
    [
      "a\tb\r\nc\td",
      2,
      [
        ["a", "b"],
        ["c", "d"],
      ],
    ],
    [
      "a\tb\tc\td\te\n1\t2\t3\t4\t5\n1\t2\t3\t4\t5\n1\t2\t3\t4\t5\n1\t2\t3\t4\t5\n1\t2\t3\t4\t5\n6\t7\t8\t9\t0",
      5,
      [
        ["a", "b", "c", "d"],
        ["1", "2", "3", "4"],
        ["1", "2", "3", "4"],
        ["1", "2", "3", "4"],
        ["1", "2", "3", "4"],
        ["1", "2", "3", "4"],
      ],
    ],
  ])("splits %j", (summary, columns, rows) => {
    expect(getCardShape({ ...item, summary }, "it-IT")).toEqual({
      columns,
      kind: "table",
      rows,
    });
  });

  it("drops the partial last line of a cut summary", () => {
    const line = "Prodotto\tQuantità\tPrezzo";
    const lines = Array.from({ length: 12 }, () => {
      return line;
    }).join("\n");
    const summary = lines.slice(0, 256);
    const shape = getCardShape({ ...item, summary }, "it-IT");

    expect(summary.split("\n").pop()).not.toBe(line);
    expect(shape).toMatchObject({ columns: 3, kind: "table" });
  });

  it.each([
    "Ciao Marco, ci vediamo domani alle dieci in ufficio per la riunione.\nPorta il portatile, grazie.",
    'nome,"città"\nAnna,"Roma"',
    "a,b\nc,d,e",
    "Sì, grazie\nNo, dopo",
    "Ciao, come va?\nTutto bene, grazie",
    "a\tb\nc",
    "a;b",
    "a\tb\nc\td\te",
  ])("leaves %j as text", (summary) => {
    expect(getCardShape({ ...item, summary }, "it-IT").kind).toBe("text");
  });
});
