import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import {
  extendMultiIds,
  getNextKeyboardIndex,
  getRangeIds,
  getSelectedIdAfterDelete,
  toggleMultiId,
  withoutMultiId,
} from "./selection";

const ids = ["a", "b", "c", "d"];
const getItem = (index: number) => {
  const id = ids[index];

  return id ? ({ id } as ClipboardItem) : null;
};
const getItemIndexById = (id: string) => {
  const index = ids.indexOf(id);

  return index === -1 ? null : index;
};

describe("getNextKeyboardIndex", () => {
  it("moves from the selected item and clamps at both ends", () => {
    expect(getNextKeyboardIndex(getItemIndexById, 0, "b", 4, "ArrowDown")).toBe(
      2,
    );
    expect(getNextKeyboardIndex(getItemIndexById, 0, "b", 4, "ArrowUp")).toBe(
      0,
    );
    expect(getNextKeyboardIndex(getItemIndexById, 0, "a", 4, "ArrowUp")).toBe(
      0,
    );
    expect(getNextKeyboardIndex(getItemIndexById, 0, "d", 4, "ArrowDown")).toBe(
      3,
    );
  });

  it("starts from the first visible item without a selection", () => {
    expect(
      getNextKeyboardIndex(getItemIndexById, 2, null, 4, "ArrowDown"),
    ).toBe(3);
  });
});

describe("getSelectedIdAfterDelete", () => {
  it("selects the next item, or the previous one at the end", () => {
    expect(
      getSelectedIdAfterDelete(getItem, getItemIndexById, 0, "b", "b"),
    ).toBe("c");
    expect(
      getSelectedIdAfterDelete(getItem, getItemIndexById, 0, "d", "d"),
    ).toBe("c");
  });

  it("keeps the selection when another item is deleted", () => {
    expect(
      getSelectedIdAfterDelete(getItem, getItemIndexById, 0, "a", "c"),
    ).toBe("a");
  });

  it("treats the first visible item as active without a selection", () => {
    expect(
      getSelectedIdAfterDelete(getItem, getItemIndexById, 1, null, "b"),
    ).toBe("c");
    expect(
      getSelectedIdAfterDelete(getItem, getItemIndexById, 1, null, "c"),
    ).toBe(null);
  });
});

describe("toggleMultiId", () => {
  it("takes the highlighted card in on the first toggle", () => {
    expect(toggleMultiId([], "c", "a")).toEqual(["a", "c"]);
    expect(toggleMultiId([], "a", "a")).toEqual(["a"]);
    expect(toggleMultiId([], "c", null)).toEqual(["c"]);
  });

  it("adds or removes later cards", () => {
    expect(toggleMultiId(["a", "c"], "d", "a")).toEqual(["a", "c", "d"]);
    expect(toggleMultiId(["a", "c"], "a", "a")).toEqual(["c"]);
  });
});

describe("extendMultiIds", () => {
  it("starts with the highlighted card and grows", () => {
    expect(extendMultiIds([], "a", "b")).toEqual(["a", "b"]);
    expect(extendMultiIds(["a", "b"], "b", "c")).toEqual(["a", "b", "c"]);
  });

  it("shrinks when moving back over the last added card", () => {
    expect(extendMultiIds(["a", "b", "c"], "c", "b")).toEqual(["a", "b"]);
  });

  it("does not add a card twice", () => {
    expect(extendMultiIds(["a", "b", "c"], "c", "a")).toEqual(["a", "b", "c"]);
  });
});

describe("getRangeIds", () => {
  it("selects the loaded cards between anchor and click, in click direction", () => {
    expect(getRangeIds(getItem, 1, 3, "d")).toEqual(["b", "c", "d"]);
    expect(getRangeIds(getItem, 3, 1, "b")).toEqual(["d", "c", "b"]);
  });

  it("selects only the clicked card without an anchor", () => {
    expect(getRangeIds(getItem, null, 2, "c")).toEqual(["c"]);
    expect(getRangeIds(getItem, void 0, 2, "c")).toEqual(["c"]);
  });
});

describe("withoutMultiId", () => {
  it("returns the same array when the id is not selected", () => {
    const current = ["a"];

    expect(withoutMultiId(current, "b")).toBe(current);
    expect(withoutMultiId(["a", "b"], "a")).toEqual(["b"]);
  });
});
