import { describe, expect, it } from "vitest";
import { ignoredAppOptions } from "./ignoredApps";

describe("ignoredAppOptions", () => {
  it("lists an ignored app that is not in the app list", () => {
    const notes = { iconPath: "/notes.png", label: "Notes", value: "notes" };

    expect(
      ignoredAppOptions(["com.apple.Passwords", "notes"], [notes]),
    ).toEqual([
      {
        iconPath: null,
        label: "com.apple.Passwords",
        value: "com.apple.Passwords",
      },
      notes,
    ]);
  });
});
