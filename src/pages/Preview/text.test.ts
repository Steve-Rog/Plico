import { describe, expect, it } from "vitest";
import { PREVIEW_TEXT_MAX_ROW_CHARS } from "./constants";
import { buildTextPreviewRows, looksLikeCode } from "./text";

describe("looksLikeCode", () => {
  it("spots indented code and brace blocks", () => {
    expect(looksLikeCode("if (a) {\n  run();\n  stop();\n}")).toBe(true);
    expect(looksLikeCode("const a = {\nb: 1 };\nlet c = 2;")).toBe(true);
  });

  it("keeps prose proportional", () => {
    expect(looksLikeCode("Ciao, ci vediamo domani.")).toBe(false);
    expect(
      looksLikeCode("a) il contraente;\nb) la ditta;\nc) il garante."),
    ).toBe(false);
    expect(looksLikeCode("Lista:\n  - una voce\nfine")).toBe(false);
  });
});

describe("buildTextPreviewRows", () => {
  it("keeps one row per source line", () => {
    expect(buildTextPreviewRows("uno\n\ndue")).toEqual(["uno", "", "due"]);
  });

  it("cuts very long lines at a space", () => {
    const word = "parola ";
    const line = word.repeat(200);
    const rows = buildTextPreviewRows(line);

    expect(rows.join("")).toBe(line);
    for (const row of rows) {
      expect(row.length).toBeLessThanOrEqual(PREVIEW_TEXT_MAX_ROW_CHARS);
    }
    expect(rows[0]?.endsWith(" ")).toBe(true);
  });

  it("never splits a surrogate pair", () => {
    const line = `${"a".repeat(PREVIEW_TEXT_MAX_ROW_CHARS - 1)}😀b`;
    const rows = buildTextPreviewRows(line);

    expect(rows.join("")).toBe(line);
    expect(rows[1]?.startsWith("😀")).toBe(true);
  });
});
