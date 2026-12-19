import { createInstance } from "i18next";
import { beforeAll, describe, expect, it } from "vitest";
import clipboard from "@/locales/it-IT/clipboard.json";
import type { ClipboardItem, FileEntry } from "@/types/clipboard";
import { cardFooter } from "./cardFooter";
import { getCardShape } from "./cardShape";

const locale = "it-IT";
const i18n = createInstance();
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
  summary: "Testo breve",
  updatedAt: "2026-01-01T00:00:00Z",
  useCount: 1,
  width: null,
};
const file: FileEntry = {
  exists: true,
  isDir: false,
  isImage: false,
  name: "example.pdf",
  path: "/example.pdf",
};
const longSummary = "a".repeat(141);

beforeAll(async () => {
  await i18n.init({ lng: locale, resources: { [locale]: { clipboard } } });
});

describe("cardFooter", () => {
  it.each<[string, Partial<ClipboardItem>, string | null]>([
    [
      "image dimensions",
      { height: 600, kind: "image", width: 800 },
      "800 × 600",
    ],
    ["image without dimensions", { kind: "image" }, null],
    [
      "several files",
      { fileEntries: [file, { ...file, path: "/other.pdf" }], kind: "files" },
      "2 file",
    ],
    ["no file entries", { kind: "files" }, null],
    ["file extension", { fileEntries: [file], kind: "files" }, "PDF"],
    [
      "folder",
      { fileEntries: [{ ...file, isDir: true }], kind: "files" },
      "Cartella",
    ],
    [
      "missing file",
      { fileEntries: [{ ...file, exists: false }], kind: "files" },
      "Non trovato",
    ],
    [
      "file without extension",
      { fileEntries: [{ ...file, name: "example" }], kind: "files" },
      null,
    ],
    [
      "dotfile without extension",
      { fileEntries: [{ ...file, name: ".example" }], kind: "files" },
      null,
    ],
    [
      "code language",
      { codeLanguageName: "Rust", codeLines: ["example"] },
      "Rust",
    ],
    ["code without a language name", { codeLines: ["example"] }, null],
    [
      "sensitive content even with a long summary, size and code",
      {
        codeLines: ["example"],
        isSensitive: true,
        size: 1240,
        summary: longSummary,
      },
      "Contenuto sensibile",
    ],
    ["short RTF", { subKind: "rtf" }, "Testo formattato"],
    ["short HTML", { subKind: "html" }, "Testo formattato"],
    [
      "long RTF",
      { subKind: "rtf", summary: longSummary },
      "Testo formattato · 141 caratteri",
    ],
    [
      "long HTML",
      { size: 1240, subKind: "html", summary: longSummary },
      "Testo formattato · 1.240 caratteri",
    ],
    ["140 characters", { summary: "a".repeat(140) }, null],
    ["141 characters without size", { summary: longSummary }, "141 caratteri"],
    ["long by lines", { summary: `${"a\n".repeat(6)}a` }, "13 caratteri"],
    ["IBAN", { summary: "IT60X0542811101000000123456" }, "IBAN · Italia"],
    [
      "long text with size",
      { size: 1240, summary: longSummary },
      "1.240 caratteri",
    ],
    ["color", { colorPreview: "#FF9563", subKind: "color" }, null],
    ["link", { subKind: "url", summary: longSummary }, null],
    ["email", { subKind: "email", summary: longSummary }, null],
    ["path", { subKind: "path", summary: longSummary }, null],
    ["date", { summary: "2026-12-23" }, null],
    ["amount", { summary: "€ 1.240,50" }, "euro"],
    ["amount, code", { summary: "CHF 12.50" }, "franco svizzero"],
    ["calculation", { summary: "1240*0,22" }, null],
    [
      "table",
      { summary: "Nome\tCittà\tTotale\nAnna\tRoma\t12" },
      "Tabella · 3 colonne",
    ],
  ])("returns the footer for %s", (_name, fields, expected) => {
    const card = { ...item, ...fields };
    const t = i18n.getFixedT(locale, "clipboard");

    expect(cardFooter(card, getCardShape(card, locale), t, locale)).toBe(
      expected,
    );
  });

  it("formats a one-column table footer", () => {
    const t = i18n.getFixedT(locale, "clipboard");

    expect(
      cardFooter(item, { columns: 1, kind: "table", rows: [] }, t, locale),
    ).toBe("Tabella · 1 colonna");
  });

  it.each([["XX", "IBAN"]])(
    "formats the IBAN footer for %s",
    (countryCode, expected) => {
      const t = i18n.getFixedT(locale, "clipboard");

      expect(
        cardFooter(
          item,
          { countryCode, formatted: "", kind: "iban" },
          t,
          locale,
        ),
      ).toBe(expected);
    },
  );
});
