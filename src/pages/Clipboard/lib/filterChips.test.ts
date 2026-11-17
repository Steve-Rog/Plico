import { afterEach, describe, expect, it } from "vitest";
import { clipboardViewState } from "@/stores/clipboardView";
import { removeLastFilterChip } from "./filterChips";

afterEach(() => {
  clipboardViewState.appFilter = null;
  clipboardViewState.category = null;
  clipboardViewState.dateFilter = null;
});

describe("removeLastFilterChip", () => {
  it("removes the date chip, then the app chip, then the type chip", () => {
    clipboardViewState.category = "link";
    clipboardViewState.appFilter = "Safari";
    clipboardViewState.dateFilter = "yesterday";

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
    clipboardViewState.dateFilter = "today";
    clipboardViewState.category = "image";

    expect(removeLastFilterChip()).toBe(true);
    expect(clipboardViewState.dateFilter).toBeNull();
    expect(clipboardViewState.category).toBe("image");
  });
});
