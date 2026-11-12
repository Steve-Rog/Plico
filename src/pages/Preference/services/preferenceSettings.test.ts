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
const setting = (
  id: string,
  path: string[] | undefined,
  control: Record<string, unknown> = { type: "switch" },
) => {
  return { control, id, path } as unknown as PreferenceSetting;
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

  it("saves selection and order of a sortable checkbox tree in one merged patch", async () => {
    await commitSettingChange(
      setting("capture.order", ["clipboard", "capture", "kinds"], {
        orderPath: ["clipboard", "capture", "order"],
        type: "sortableCheckboxTree",
      }),
      { order: ["image", "text"], selected: ["text"] },
    );

    expect(mocks.updateSettings).toHaveBeenCalledWith({
      clipboard: { capture: { kinds: ["text"], order: ["image", "text"] } },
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
        { order: ["a"], selected: ["a"] },
        { order: ["a"], selected: ["a"] },
      ),
    ).toBe(true);
    expect(
      settingValuesEqual(
        { order: ["a"], selected: [] },
        { order: ["a"], selected: ["a"] },
      ),
    ).toBe(false);
  });
});
