import { describe, expect, it } from "vitest";
import { PROJECT_COLORS, TYPE_HEADER_COLORS } from "@/constants/brand";
import { cardTint, cardTypeKey, projectColor } from "./cardTint";

describe("cardTypeKey", () => {
  it("puts code first, then the sub-kind, then the kind", () => {
    expect(
      cardTypeKey({ codeLanguageName: "Rust", kind: "text", subKind: "url" }),
    ).toBe("code");
    expect(cardTypeKey({ kind: "text", subKind: "email" })).toBe("email");
    expect(cardTypeKey({ kind: "image", subKind: null })).toBe("image");
  });
});

describe("cardTint", () => {
  it("falls back to the text color for a type without its own", () => {
    expect(
      cardTint({
        isSensitive: false,
        kind: "text",
        subKind: "unknown" as never,
      }),
    ).toBe(TYPE_HEADER_COLORS.text);
    expect(cardTint({ isSensitive: false, kind: "image", subKind: null })).toBe(
      TYPE_HEADER_COLORS.image,
    );
  });

  it("gives every ticket of a project the same color, unless it is sensitive", () => {
    const ticket = { isSensitive: false, kind: "text", subKind: null } as const;
    const color = cardTint({ ...ticket, summary: "SK-2342" });

    expect(color).toBe(projectColor("SK"));
    expect(cardTint({ ...ticket, summary: "SK-7 Fix login" })).toBe(color);
    expect(cardTint({ ...ticket, isSensitive: true, summary: "SK-2342" })).toBe(
      TYPE_HEADER_COLORS.text,
    );
  });
});

describe("PROJECT_COLORS", () => {
  it.each(PROJECT_COLORS)("keeps white text readable on %s", (color) => {
    const [r = 0, g = 0, b = 0] = [1, 3, 5].map((start) => {
      const value = Number.parseInt(color.slice(start, start + 2), 16) / 255;

      return value <= 0.04045
        ? value / 12.92
        : ((value + 0.055) / 1.055) ** 2.4;
    });
    const luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;

    expect(1.05 / (luminance + 0.05)).toBeGreaterThanOrEqual(4.5);
  });
});
