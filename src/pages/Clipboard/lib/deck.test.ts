import { describe, expect, it } from "vitest";
import { deckCards, deckSide, fanTransform } from "./deck";

describe("deckCards", () => {
  it("keeps the paste order, with the last added card always in", () => {
    expect(deckCards(["a", "b"])).toEqual([
      { id: "a", order: 1 },
      { id: "b", order: 2 },
    ]);
    expect(
      deckCards(["a", "b", "c", "d", "e", "f", "g"]).map((card) => {
        return card.order;
      }),
    ).toEqual([1, 2, 3, 4, 7]);
  });
});

describe("fanTransform", () => {
  it("opens around the middle", () => {
    expect(fanTransform(1, 3)).toBe("translate(0px, 0px) rotate(0deg)");
    expect(fanTransform(0, 3)).toBe("translate(-26px, 4px) rotate(-9deg)");
  });
});

describe("deckSide", () => {
  it("leaves the side of the highlighted card, and only then", () => {
    expect(deckSide("right", { left: 20, right: 304 }, 1440)).toBe("right");
    expect(deckSide("right", { left: 1100, right: 1384 }, 1440)).toBe("left");
    expect(deckSide("left", { left: 600, right: 884 }, 1440)).toBe("left");
    expect(deckSide("left", { left: 20, right: 304 }, 1440)).toBe("right");
  });
});
