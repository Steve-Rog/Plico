import { beforeEach, describe, expect, it } from "vitest";
import {
  applyWindowOpenSelection,
  beginSearchEdit,
  clearViewFilter,
  clipboardSearchEdit,
  clipboardViewState,
  enterCopyOrder,
  exitCopyOrder,
  selectViewFilter,
  setSearchKeyword,
  toggleViewFilter,
} from "./clipboardView";

beforeEach(() => {
  Object.assign(clipboardViewState, {
    appFilter: null,
    category: null,
    copyOrder: false,
    dateFilter: null,
    groupId: null,
    keyword: "",
    range: "all",
  } satisfies typeof clipboardViewState);
  Object.assign(clipboardSearchEdit, { revision: 0 });
});

describe("clipboard view actions", () => {
  it("enters copy order with an unfiltered history", () => {
    selectViewFilter("range", "favorite");
    selectViewFilter("groupId", "work");
    selectViewFilter("category", "image");
    selectViewFilter("appFilter", "Safari");
    selectViewFilter("dateFilter", "today");
    setSearchKeyword("text");

    enterCopyOrder();

    expect(clipboardViewState).toEqual({
      appFilter: null,
      category: null,
      copyOrder: true,
      dateFilter: null,
      groupId: null,
      keyword: "",
      range: "all",
    });
  });

  it("exits copy order without changing other fields", () => {
    Object.assign(clipboardViewState, {
      appFilter: "Safari",
      category: "image",
      copyOrder: true,
      dateFilter: "today",
      groupId: "work",
      keyword: "existing",
      range: "favorite",
    } satisfies typeof clipboardViewState);
    const before = { ...clipboardViewState };

    exitCopyOrder();

    expect(clipboardViewState).toEqual({ ...before, copyOrder: false });
  });

  it("selects explicit filters in normal order", () => {
    enterCopyOrder();
    selectViewFilter("dateFilter", "yesterday");
    selectViewFilter("appFilter", "Safari");

    expect(clipboardViewState).toMatchObject({
      appFilter: "Safari",
      copyOrder: false,
      dateFilter: "yesterday",
    });
  });

  it("toggles types and pinboards off when selected again", () => {
    enterCopyOrder();
    toggleViewFilter("category", "image");
    toggleViewFilter("groupId", "work");
    expect(clipboardViewState).toMatchObject({
      category: "image",
      copyOrder: false,
      groupId: "work",
    });

    toggleViewFilter("category", "image");
    toggleViewFilter("groupId", "work");
    expect(clipboardViewState).toMatchObject({ category: null, groupId: null });
  });

  it("preserves copy order when applying or clearing on-open filters", () => {
    enterCopyOrder();
    applyWindowOpenSelection({
      selectCategoryOnOpen: "image",
      selectGroupOnOpen: "group:work",
      selectRangeOnOpen: "favorite",
    });
    expect(clipboardViewState).toMatchObject({
      category: "image",
      copyOrder: true,
      groupId: "work",
      range: "favorite",
    });

    clearViewFilter("category");
    expect(clipboardViewState.category).toBeNull();

    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "all",
      selectRangeOnOpen: "preserve",
    });
    expect(clipboardViewState).toMatchObject({
      category: null,
      copyOrder: true,
      groupId: null,
      range: "favorite",
    });
  });

  it("invalidates a pending history jump before the keyword is committed", () => {
    enterCopyOrder();
    const revision = clipboardSearchEdit.revision;

    beginSearchEdit();

    expect(clipboardSearchEdit.revision).toBe(revision + 1);
    expect(clipboardViewState).toMatchObject({ copyOrder: false, keyword: "" });

    setSearchKeyword(" query ");
    expect(clipboardViewState.keyword).toBe("query");
    expect(clipboardSearchEdit.revision).toBe(revision + 1);
  });
});
