import { describe, expect, it } from "vitest";
import { mergeRefreshPreviewPolicy } from "./refreshPreviewPolicy";

describe("History refresh preview policy", () => {
  it("allows fetches when a local copy and a LAN receive are pending", () => {
    expect(mergeRefreshPreviewPolicy(true, false)).toBe(false);
    expect(mergeRefreshPreviewPolicy(false, true)).toBe(false);
  });

  it("uses only cached previews for one or more LAN receives", () => {
    expect(mergeRefreshPreviewPolicy(null, true)).toBe(true);
    expect(mergeRefreshPreviewPolicy(true, true)).toBe(true);
  });

  it("allows fetches when an import replaces History after a LAN receive", () => {
    const received = mergeRefreshPreviewPolicy(null, true);
    expect(mergeRefreshPreviewPolicy(received, false)).toBe(false);
  });
});
