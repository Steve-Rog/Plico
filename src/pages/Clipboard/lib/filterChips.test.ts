import { beforeEach, describe, expect, it } from "vitest";
import {
  clipboardViewState,
  enterCopyOrder,
  exitCopyOrder,
  selectViewFilter,
} from "@/stores/clipboardView";
import { removeLastFilterChip } from "./filterChips";

beforeEach(() => {
  enterCopyOrder();
  exitCopyOrder();
});

describe("removeLastFilterChip", () => {
  it("removes the date chip, then the app chip, then the type chip", () => {
    selectViewFilter("category", "link");
    selectViewFilter("appFilter", "Safari");
    selectViewFilter("dateFilter", "yesterday");

    expect(removeLastFilterChip()).toBe(true);
    expect(clipboardViewState.dateFilter).toBeNull();
    expect(clipboardViewState.appFilter).toBe("Safari");

    expect(removeLastFilterChip()).toBe(true);
    expect(clipboardViewState.appFilter).toBeNull();
    expect(clipboardViewState.category).toBe("link");

    expect(removeLastFilterChip()).toBe(true);
    expect(clipboardViewState.category).toBeNull();

    expect(removeLastFilterChip()).toBe(false);
  });

  it("removes a lone date chip first", () => {
    selectViewFilter("dateFilter", "today");
    selectViewFilter("category", "image");

    expect(removeLastFilterChip()).toBe(true);
    expect(clipboardViewState.dateFilter).toBeNull();
    expect(clipboardViewState.category).toBe("image");
  });
});
