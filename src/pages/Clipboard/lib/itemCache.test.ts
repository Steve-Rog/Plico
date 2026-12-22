import { describe, expect, it } from "vitest";
import type { ClipboardItem } from "@/types/clipboard";
import {
  cachedPositionsChanged,
  findCachedIndex,
  hasCoveringLoadingRange,
  hasThumbnailPreview,
  isRangeLoaded,
  mergeCachedPage,
  normalizeFetchRange,
  seedLocationItems,
  trimCache,
} from "./itemCache";

const ITEM: ClipboardItem = {
  content: "fixture text",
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
  useCount: 0,
  width: null,
};
const OTHER = { ...ITEM, id: "other" };
const THIRD = { ...ITEM, id: "third" };

describe("clipboard item range cache", () => {
  it.each([
    [-20, -1, 0, null],
    [-20, 1, 0, { end: 29, start: 0 }],
    [35, 90, 72, { end: 71, start: 30 }],
    [99, 120, 35, { end: 34, start: 30 }],
  ])(
    "normalizes the range %i through %i with total %i",
    (start, end, total, expected) => {
      expect(normalizeFetchRange(start, end, total)).toEqual(expected);
    },
  );

  it("merges at the page offset and ignores rows beyond the total", () => {
    const cache = new Map([
      [30, ITEM],
      [31, OTHER],
    ]);
    const page = [THIRD, ITEM];

    expect(mergeCachedPage(cache, page, 31, 32)).toEqual(
      new Map([
        [30, ITEM],
        [31, THIRD],
      ]),
    );
    expect(mergeCachedPage(cache, page, 31, 32, true)).toEqual(
      new Map([[31, THIRD]]),
    );
    expect(cache.get(31)).toBe(OTHER);
  });

  it("keeps the cached object of a card that came back unchanged, also at a new index", () => {
    const cache = new Map([[0, ITEM]]);
    const edited = { ...OTHER, summary: "edited" };
    const next = mergeCachedPage(
      cache.set(1, OTHER),
      [THIRD, structuredClone(ITEM), edited],
      0,
      3,
      true,
    );

    expect(next.get(0)).toBe(THIRD);
    expect(next.get(1)).toBe(ITEM);
    expect(next.get(2)).toBe(edited);
  });

  it("seeds copy-order rows at the backend offset rather than the target index", () => {
    const cache = seedLocationItems({
      id: OTHER.id,
      index: 61,
      offset: 60,
      page: { hasMore: true, list: [ITEM, OTHER, THIRD], total: 92 },
    });

    expect([...cache.keys()]).toEqual([60, 61, 62]);
    expect(findCachedIndex(cache, OTHER.id)).toBe(61);
    expect(findCachedIndex(cache, "missing")).toBeNull();
  });

  it.each([
    ["same row with updated metadata", [{ ...ITEM, useCount: 2 }], 30, false],
    ["new row in a cache hole", [THIRD], 31, false],
    ["different occupant at a known position", [THIRD], 30, true],
    ["known item moved to a cache hole", [OTHER], 31, true],
  ] as const)(
    "detects a cache shift for %s",
    (_label, list, offset, expected) => {
      const cache = new Map([
        [30, ITEM],
        [32, OTHER],
      ]);

      expect(cachedPositionsChanged(cache, [...list], offset)).toBe(expected);
    },
  );

  it("requires contiguous cache entries or one request covering the whole range", () => {
    const cache = new Map([
      [30, ITEM],
      [32, OTHER],
    ]);
    const target = { end: 32, start: 30 };

    expect(isRangeLoaded(cache, target)).toBe(false);
    expect(isRangeLoaded(mergeCachedPage(cache, [THIRD], 31, 33), target)).toBe(
      true,
    );
    expect(hasCoveringLoadingRange([{ end: 32, start: 31 }], target)).toBe(
      false,
    );
    expect(hasCoveringLoadingRange([{ end: 59, start: 30 }], target)).toBe(
      true,
    );
  });

  it("keeps the leading pinned row when trimming away from the top", () => {
    const cache = new Map<number, ClipboardItem>();
    for (let index = 0; index < 300; index += 1) {
      cache.set(index, { ...ITEM, id: String(index), isPinned: index === 0 });
    }

    trimCache(cache, { end: 241, start: 239 }, 300);

    expect(cache.has(0)).toBe(true);
    expect(cache.has(149)).toBe(false);
    expect(cache.has(150)).toBe(true);
    expect(cache.has(299)).toBe(true);
  });

  it("requests thumbnail previews for images and single-image file cards", () => {
    expect(hasThumbnailPreview(ITEM)).toBe(false);
    expect(hasThumbnailPreview({ ...ITEM, kind: "image" })).toBe(true);
    expect(
      hasThumbnailPreview({
        ...ITEM,
        filesPreviewKind: "imagePreview",
        kind: "files",
      }),
    ).toBe(true);
  });
});
