import { beforeEach, describe, expect, it } from "vitest";
import {
  applyWindowOpenSelection,
  beginSearchEdit,
  clearViewFilter,
  clipboardSearchEdit,
  clipboardViewState,
  enterCopyOrder,
  exitCopyOrder,
  getActiveView,
  selectView,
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
    selectView({ groupId: "work", kind: "pinboard" });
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

  it("toggles a type off when selected again", () => {
    enterCopyOrder();
    toggleViewFilter("category", "image");
    expect(clipboardViewState).toMatchObject({
      category: "image",
      copyOrder: false,
    });

    toggleViewFilter("category", "image");
    expect(clipboardViewState.category).toBeNull();
  });

  it("preserves copy order when applying or clearing on-open filters", () => {
    enterCopyOrder();
    applyWindowOpenSelection({
      selectCategoryOnOpen: "image",
      selectGroupOnOpen: "preserve",
      selectRangeOnOpen: "favorite",
    });
    expect(clipboardViewState).toMatchObject({
      category: "image",
      copyOrder: true,
      groupId: null,
      range: "favorite",
    });

    clearViewFilter("category");
    expect(clipboardViewState.category).toBeNull();

    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "group:work",
      selectRangeOnOpen: "preserve",
    });
    expect(clipboardViewState).toMatchObject({
      copyOrder: true,
      groupId: "work",
      range: "all",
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

describe("one view at a time", () => {
  it("shows a pinboard with the all range, and a range without a pinboard", () => {
    selectView({ kind: "range", range: "favorite" });
    selectView({ groupId: "work", kind: "pinboard" });
    expect(clipboardViewState).toMatchObject({ groupId: "work", range: "all" });

    selectView({ kind: "range", range: "favorite" });
    expect(clipboardViewState).toMatchObject({
      groupId: null,
      range: "favorite",
    });
  });

  it("keeps type, app, date and search text and leaves copy order", () => {
    Object.assign(clipboardViewState, {
      appFilter: "Safari",
      category: "image",
      copyOrder: true,
      dateFilter: "today",
      keyword: "query",
    });

    selectView({ groupId: "work", kind: "pinboard" });

    expect(clipboardViewState).toMatchObject({
      appFilter: "Safari",
      category: "image",
      copyOrder: false,
      dateFilter: "today",
      keyword: "query",
    });
  });

  it("lands on History when the pinboard is cleared (Esc, deleted pinboard)", () => {
    selectView({ kind: "range", range: "favorite" });
    selectView({ groupId: "work", kind: "pinboard" });

    clearViewFilter("groupId");

    expect(getActiveView(clipboardViewState)).toEqual({
      kind: "range",
      range: "all",
    });
  });

  it("reports the pinboard as the active view over the range", () => {
    expect(getActiveView({ groupId: null, range: "favorite" })).toEqual({
      kind: "range",
      range: "favorite",
    });
    expect(getActiveView({ groupId: "work", range: "all" })).toEqual({
      groupId: "work",
      kind: "pinboard",
    });
  });
});

describe("on-open view, first match wins", () => {
  it("1. a specific pinboard wins over a range", () => {
    selectView({ kind: "range", range: "favorite" });

    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "group:work",
      selectRangeOnOpen: "favorite",
    });

    expect(clipboardViewState).toMatchObject({ groupId: "work", range: "all" });
  });

  it("2. a range drops the pinboard", () => {
    selectView({ groupId: "work", kind: "pinboard" });

    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "preserve",
      selectRangeOnOpen: "favorite",
    });

    expect(clipboardViewState).toMatchObject({
      groupId: null,
      range: "favorite",
    });

    selectView({ groupId: "work", kind: "pinboard" });
    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "all",
      selectRangeOnOpen: "all",
    });
    expect(clipboardViewState).toMatchObject({ groupId: null, range: "all" });
  });

  it("3. pinboard all drops the pinboard and keeps the range", () => {
    selectView({ kind: "range", range: "favorite" });

    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "all",
      selectRangeOnOpen: "preserve",
    });
    expect(clipboardViewState).toMatchObject({
      groupId: null,
      range: "favorite",
    });

    selectView({ groupId: "work", kind: "pinboard" });
    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "all",
      selectRangeOnOpen: "preserve",
    });
    expect(clipboardViewState).toMatchObject({ groupId: null, range: "all" });
  });

  it("4. everything on preserve leaves the view alone", () => {
    selectView({ groupId: "work", kind: "pinboard" });
    selectViewFilter("category", "image");

    applyWindowOpenSelection({
      selectCategoryOnOpen: "preserve",
      selectGroupOnOpen: "preserve",
      selectRangeOnOpen: "preserve",
    });

    expect(clipboardViewState).toMatchObject({
      category: "image",
      groupId: "work",
      range: "all",
    });
  });
});
