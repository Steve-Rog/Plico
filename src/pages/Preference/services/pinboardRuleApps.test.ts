import { describe, expect, it } from "vitest";
import { resolveRuleSourceApp } from "./pinboardRuleApps";

describe("resolveRuleSourceApp", () => {
  const saved = {
    id: "C:\\Apps\\Browser.EXE",
    platform: "windows",
    ruleMatchKey: "c:\\apps\\browser.exe",
  } as const;
  const alias = { ...saved, id: "c:\\Apps\\Browser.exe" };

  it("uses the original row before an alias and resolves the remaining row", () => {
    expect(resolveRuleSourceApp([alias, saved], saved, "windows")).toBe(saved);
    expect(resolveRuleSourceApp([alias], saved, "windows")).toBe(alias);
  });

  it("treats a restored foreign rule as unresolved even with app metadata", () => {
    expect(resolveRuleSourceApp([saved], saved, "macos")).toBe(void 0);
  });
});
