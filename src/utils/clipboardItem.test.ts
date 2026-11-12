import { describe, expect, it } from "vitest";
import { getItemGroupIds } from "./clipboardItem";

describe("getItemGroupIds", () => {
  it("splits Rust's comma-separated pinboard ids", () => {
    expect(getItemGroupIds({ groupIds: "a,b" })).toEqual(["a", "b"]);
  });

  it("drops empty parts and handles a missing value", () => {
    expect(getItemGroupIds({ groupIds: "a,,b," })).toEqual(["a", "b"]);
    expect(getItemGroupIds({})).toEqual([]);
  });
});
