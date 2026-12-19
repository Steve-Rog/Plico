import { describe, expect, it } from "vitest";
import { decodeLinkPath } from "./linkPath";

describe("decodeLinkPath", () => {
  it.each([
    ["/caff%C3%A8?q=t%C3%A8", "/caffè?q=tè"],
    ["/download/%E2%80%AEfdp.exe", "/download/fdp.exe"],
    ["/a%E2%80%8Eb%E2%80%8Fc%E2%81%A6d%E2%81%A9e%E2%80%AAf", "/abcdef"],
    ["/bad%E0%A4%A", "/bad%E0%A4%A"],
  ])("shows %s as %s", (path, shown) => {
    expect(decodeLinkPath(path)).toBe(shown);
  });
});
