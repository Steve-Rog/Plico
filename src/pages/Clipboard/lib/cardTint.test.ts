import { describe, expect, it } from "vitest";
import { TYPE_HEADER_COLORS } from "@/constants/brand";
import { cardTint, cardTypeKey } from "./cardTint";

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
    expect(cardTint({ kind: "text", subKind: "unknown" as never })).toBe(
      TYPE_HEADER_COLORS.text,
    );
    expect(cardTint({ kind: "image", subKind: null })).toBe(
      TYPE_HEADER_COLORS.image,
    );
  });
});
