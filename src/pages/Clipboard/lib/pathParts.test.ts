import { describe, expect, it } from "vitest";
import { splitPath } from "./pathParts";

describe("splitPath", () => {
  it.each([
    ["/Users/me/Progetti/plico", true, "plico", "~/Progetti", true],
    ["/Users/me/Progetti/plico", false, "plico", "/Users/me/Progetti", true],
    ["/Users/me/report.pdf", true, "report.pdf", "~", false],
    ["/Demo.v2/", true, "Demo.v2", "/", true],
    ["/", true, "/", "", true],
    ["C:\\Demo\\report.pdf", false, "report.pdf", "C:\\Demo", false],
    ["C:\\report.pdf", false, "report.pdf", "C:\\", false],
    ["C:/", false, "C:/", "", true],
    ["\\\\server\\share\\Docs\\", false, "Docs", "\\\\server\\share", true],
  ])(
    "splits %s for the shelf (Mac: %s)",
    (text, mac, name, parent, isFolder) => {
      expect(splitPath(text, mac)).toEqual({ isFolder, name, parent });
    },
  );

  it("truncates the beginning of a long parent in its original direction", () => {
    const folder = "a".repeat(26);
    const suffix = "/plico/src-tauri/src";
    const { parent } = splitPath(`/Users/me/${folder}${suffix}/lib.rs`, true);

    expect(parent).toBe(`…${"a".repeat(19)}${suffix}`);
    expect(parent.length).toBe(40);
  });
});
