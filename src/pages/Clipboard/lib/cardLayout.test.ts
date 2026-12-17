import { describe, expect, it } from "vitest";
import {
  CARD_INSET,
  CARD_STEP,
  CARD_WIDTH,
  cardLeft,
  getSlotClass,
} from "./cardLayout";

describe("cardLayout", () => {
  it("places each card one step after the previous one", () => {
    expect(cardLeft(0)).toBe(CARD_INSET);
    expect(cardLeft(3) - cardLeft(2)).toBe(CARD_STEP);
  });

  it("keeps a gap between cards", () => {
    expect(cardLeft(0) + CARD_WIDTH).toBeLessThan(cardLeft(1));
  });

  it("gives the first slot its leading inset", () => {
    expect(getSlotClass(0)).toContain("w-80 pl-5");
    expect(getSlotClass(1)).toContain("w-75");
    expect(getSlotClass(1)).not.toContain("pl-5");
  });
});
