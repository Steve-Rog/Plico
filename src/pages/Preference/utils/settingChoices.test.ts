import { describe, expect, it } from "vitest";
import type { AutoPaste } from "@/types/settings";
import {
  daysToRetention,
  joinClickAction,
  retentionToDays,
  splitClickAction,
} from "./settingChoices";

describe("retention in days", () => {
  it("keeps the length of values saved in other units", () => {
    expect(retentionToDays({ unit: "months", value: 1 })).toBe(30);
    expect(retentionToDays({ unit: "weeks", value: 2 })).toBe(14);
    expect(retentionToDays({ unit: "hours", value: 36 })).toBe(2);
    expect(retentionToDays({ unit: "days", value: 5 })).toBe(5);
  });

  it("reads and writes 'forever' as 0", () => {
    expect(retentionToDays({ unit: "forever", value: 9 })).toBe(0);
    expect(retentionToDays({ unit: "days", value: 0 })).toBe(0);
    expect(daysToRetention(0)).toEqual({ unit: "forever", value: 0 });
  });
});

it.each<AutoPaste>([
  "disabled",
  "singleClickPaste",
  "doubleClickPaste",
  "singleClickCopy",
  "doubleClickCopy",
])("splits and joins %s without losing it", (value) => {
  const { action, gesture } = splitClickAction(value);

  expect(joinClickAction(gesture, action)).toBe(value);
});
