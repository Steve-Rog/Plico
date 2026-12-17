import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PreferenceSetting } from "../types/preferences";

const mocks = vi.hoisted(() => {
  return {
    offerRestartForLanguage: vi.fn(),
    setAutostart: vi.fn(),
    showTaskbarIcon: vi.fn(),
    updateSettings: vi.fn(),
  };
});

vi.mock("@/commands", () => {
  return {
    offerRestartForLanguage: mocks.offerRestartForLanguage,
    setAutostart: mocks.setAutostart,
    showTaskbarIcon: mocks.showTaskbarIcon,
  };
});

vi.mock("@/stores/settings", () => {
  return { updateSettings: mocks.updateSettings };
});

const { commitSettingChange, settingValuesEqual } = await import(
  "./preferenceSettings"
);

/**
 * A schema entry with only what `commitSettingChange` reads.
 */
const setting = (id: string, path: string[] | undefined) => {
  return { control: { type: "switch" }, id, path } as PreferenceSetting;
};

describe("commitSettingChange", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("sends a nested patch built from the schema path", async () => {
    await commitSettingChange(
      setting("history.maxCount", ["clipboard", "history", "maxCount"]),
      500,
    );

    expect(mocks.updateSettings).toHaveBeenCalledWith({
      clipboard: { history: { maxCount: 500 } },
    });
  });

  it("does nothing, side effects included, for a setting without a path", async () => {
    await commitSettingChange(setting("control.autoStart", void 0), true);

    expect(mocks.updateSettings).not.toHaveBeenCalled();
    expect(mocks.setAutostart).not.toHaveBeenCalled();
    expect(mocks.showTaskbarIcon).not.toHaveBeenCalled();
    expect(mocks.offerRestartForLanguage).not.toHaveBeenCalled();
  });

  it("applies the system side effect before saving launch at login", async () => {
    await commitSettingChange(
      setting("control.autoStart", ["general", "autoStart"]),
      true,
    );

    expect(mocks.setAutostart).toHaveBeenCalledWith(true);
    expect(mocks.setAutostart.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.updateSettings.mock.invocationCallOrder[0],
    );
  });

  it("toggles the Dock icon for the dock setting", async () => {
    await commitSettingChange(
      setting("control.dockIcon", ["general", "showTaskbarIcon"]),
      false,
    );

    expect(mocks.showTaskbarIcon).toHaveBeenCalledWith(false);
    expect(mocks.setAutostart).not.toHaveBeenCalled();
    expect(mocks.updateSettings).toHaveBeenCalledWith({
      general: { showTaskbarIcon: false },
    });
  });

  it("offers a restart after a language change", async () => {
    await commitSettingChange(
      setting("appearance.language", ["appearance", "language"]),
      "en-US",
    );

    expect(mocks.offerRestartForLanguage).toHaveBeenCalledWith("en-US");
    expect(mocks.updateSettings.mock.invocationCallOrder[0]).toBeLessThan(
      mocks.offerRestartForLanguage.mock.invocationCallOrder[0],
    );
  });
});

describe("settingValuesEqual", () => {
  it("compares primitives by value", () => {
    expect(settingValuesEqual(3, 3)).toBe(true);
    expect(settingValuesEqual("a", "b")).toBe(false);
  });

  it("compares arrays item by item in order", () => {
    expect(settingValuesEqual(["a", "b"], ["a", "b"])).toBe(true);
    expect(settingValuesEqual(["a", "b"], ["b", "a"])).toBe(false);
    expect(settingValuesEqual(["a"], "a")).toBe(false);
  });

  it("compares objects by content", () => {
    expect(
      settingValuesEqual(
        { unit: "days", value: 3 },
        { unit: "days", value: 3 },
      ),
    ).toBe(true);
    expect(
      settingValuesEqual(
        { unit: "days", value: 3 },
        { unit: "weeks", value: 3 },
      ),
    ).toBe(false);
  });
});
