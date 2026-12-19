import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import { getCardShape } from "./cardShape";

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
    expect(getCardShape({ ...item, summary })).toEqual({ kind: "text", tier });
  });

  it.each(["👍", "🎉🎉", "👨‍👩‍👧", "👍🏽 🎉 👨‍👩‍👧"])(
    "recognizes emoji-only text %s",
    (summary) => {
      expect(getCardShape({ ...item, summary })).toEqual({ kind: "emoji" });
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
    expect(getCardShape({ ...item, summary })).toEqual({
      formatted,
      kind: "number",
    });
  });

  it.each([IBAN, "it60 x054 2811 1010 0000 0123 456"])(
    "checks and groups the IBAN %s",
    (summary) => {
      expect(getCardShape({ ...item, summary })).toEqual({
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
    expect(getCardShape({ ...item, summary })).toEqual({
      formatted,
      kind: "phone",
    });
  });

  it.each([
    "🎉 ok",
    "🎉🎉🎉🎉",
    "482",
    "482913050",
    "2026-12-19",
    "19-12-2026",
    "+391234",
    "IT60X0542811101000000123457",
    "3471234567",
    "+1234567",
    "+1234567890123456",
  ])("leaves %s as text", (summary) => {
    expect(getCardShape({ ...item, summary }).kind).toBe("text");
  });

  it.each(["👍", "482913", IBAN, "+39 347 123 4567", "Testo breve"])(
    "keeps sensitive text in the secret shape for %s",
    (summary) => {
      expect(getCardShape({ ...item, isSensitive: true, summary })).toEqual({
        kind: "secret",
      });
    },
  );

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
  ])("respects the precedence of %j", (fields, kind) => {
    expect(getCardShape({ ...item, summary: IBAN, ...fields }).kind).toBe(kind);
  });
});
