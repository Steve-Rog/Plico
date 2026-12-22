import { createInstance } from "i18next";
import { beforeAll, describe, expect, it, vi } from "vitest";
import clipboard from "@/locales/it-IT/clipboard.json";
import type { ClipboardItem } from "@/types/clipboard";
import { cssColorToRgba } from "@/utils/color";
import { ITEMS } from "../../../../scripts/qa/mock-tauri/fixtures";
import { type CardLine, cardLine } from "./cardLine";
import { getCardShape } from "./cardShape";

vi.mock("@/utils/color", { spy: true });

const locale = "it-IT";
const i18n = createInstance();
const now = new Date(2026, 11, 20, 12);

beforeAll(async () => {
  await i18n.init({ lng: locale, resources: { [locale]: { clipboard } } });
});

/**
 * Renders the mock card's line with optional overrides for edge cases.
 */
function renderLine(
  id: string,
  overrides: Partial<ClipboardItem> = {},
  isMac = true,
) {
  const fixture = ITEMS.find((item) => {
    return item.id === id;
  });
  if (!fixture) throw new Error(`Missing mock card ${id}`);

  const item = { ...fixture, ...overrides };

  return cardLine(
    item,
    getCardShape(item, locale),
    i18n.getFixedT(locale, "clipboard"),
    locale,
    isMac,
    now,
  );
}

describe("cardLine", () => {
  it.each<[string, CardLine]>([
    ["image", { text: "Immagine" }],
    ["files", { text: "Contratto firmato 2026.pdf, Foto vacanze" }],
    [
      "singleFile",
      { text: "Relazione trimestrale vendite e marketing 2026 finale.pdf" },
    ],
    [
      "code",
      {
        mono: true,
        text: "export const useShelfMotion = (ref: RefObject<HTMLDivElement>) => {",
      },
    ],
    ["linkWithFavicon", { detail: "example.com", text: "Guida al progetto" }],
    [
      "link",
      {
        detail: "Un sito dal nome lungo che arriva in fondo alla scheda",
        text: "Tauri 2.0 Stable Release",
      },
    ],
    [
      "receivedLink",
      {
        text: "example.com/vendita-case/citta/centro/liberta-stazione-monumento",
      },
    ],
    ["email", { detail: "marta.rossi@example.com", text: "Marta Rossi" }],
    ["folderPath", { detail: "~/Progetti", text: "plico" }],
    ["ticket", { text: "SK-2342" }],
    [
      "ticketTitle",
      {
        detail: "Aggiornare il certificato del server di prova",
        text: "OPS-87",
      },
    ],
    [
      "ticketBranch",
      {
        detail: "feature/WEB-1509-nuova-home-page-con-ricerca",
        text: "WEB-1509",
      },
    ],
    ["number", { text: "482 913" }],
    ["phone", { text: "+1 (202) 555-0147" }],
    ["iban", { text: "IT60 X054 2811 1010 0000 0123 456" }],
    ["amount", { text: "1.240,50\u00a0€" }],
    ["calc", { text: "(1240 + 360) × 0,22 = 352" }],
    ["table", { text: "Prodotto · Quantità · Prezzo · Totale" }],
    ["emoji", { text: "🎉🎉" }],
    ["short", { text: "Grazie, a domani!" }],
  ])("condenses the %s fixture", (id, expected) => {
    expect(renderLine(id)).toEqual(expected);
  });

  it("finds the first non-blank code line", () => {
    expect(
      renderLine("code", { summary: " \r\n  const n = 1; \r\nnext" }),
    ).toEqual({
      mono: true,
      text: "const n = 1;",
    });
  });

  it("includes the copied time and relative date", () => {
    expect(renderLine("date", { summary: "2026-12-23 14:30" })).toEqual({
      detail: "tra 3 giorni",
      text: "Mercoledì 23 dicembre · 14:30",
    });
    expect(renderLine("date", { summary: "2026-12-23" })).toEqual({
      detail: "tra 3 giorni",
      text: "Mercoledì 23 dicembre",
    });
  });

  it("shows a color name and hex value", () => {
    vi.mocked(cssColorToRgba).mockReturnValueOnce([255, 149, 99, 1]);

    expect(renderLine("color")).toEqual({ text: "Corallo · #FF9563" });
  });

  it("uses the original summary for a gradient", () => {
    vi.mocked(cssColorToRgba).mockReturnValueOnce(null);

    expect(renderLine("gradient")).toEqual({
      text: "linear-gradient(120deg, #1B2A4E, #FF9563)",
    });
  });

  it("keeps a URL summary whose host was cut", () => {
    expect(
      renderLine("receivedLink", { summary: "https://[2001:db8:" }),
    ).toEqual({
      text: "https://[2001:db8:",
    });
  });

  it("preserves Windows path separators", () => {
    expect(renderLine("windowsPath", {}, false)).toEqual({
      detail: "C:\\Demo\\Project",
      text: "report.pdf",
    });
  });

  it("shows exactly the masked summary without length metadata", () => {
    const masked = "••••••••••••••••••••••••";

    expect(renderLine("secret", { size: 917 })).toEqual({
      mono: true,
      text: masked,
    });
  });
});
