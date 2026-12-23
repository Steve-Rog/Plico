import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it, vi } from "vitest";

// Both platforms and a dev build, so every platform- and dev-only row is in the schema.
vi.mock("@/utils/is", () => {
  return { isDev: true, isMac: true, isWin: true };
});

const {
  allPreferenceSettings,
  findPreferenceSectionSettings,
  preferenceTabs,
  requirePreferenceSetting,
} = await import("./preferenceSchema");

/**
 * Every setting id, the old order's 100 plus `about.website`. Ids are a contract: Rust,
 * onboarding and the shelf open settings by id, so a move between tabs must keep each one.
 */
const SETTING_IDS = [
  "about.github",
  "about.website",
  "actions.deleteConfirm",
  "actions.deleteFavoriteConfirm",
  "actions.deleteFavoriteItems",
  "actions.deleteFavoriteItemsOnlyInFavoriteGroup",
  "actions.deletePinnedConfirm",
  "actions.deletePinnedItems",
  "appearance.fileMaxCount",
  "appearance.language",
  "appearance.theme",
  "backup.exportHistory",
  "backup.importHistory",
  "capture.files",
  "capture.html",
  "capture.image",
  "capture.maxImageMb",
  "capture.maxTextMb",
  "capture.order",
  "capture.rtf",
  "capture.text",
  "control.autoStart",
  "control.checkNow",
  "control.checkUpdates",
  "control.dockIcon",
  "control.reopenOnboarding",
  "control.trayIcon",
  "copy.hideWindow",
  "copy.linkPreview",
  "copy.ocr",
  "copy.plainDefault",
  "copy.sound",
  "copy.updateOnReuse",
  "diagnostics.resetPreferences",
  "diagnostics.windowLifecycle",
  "history.cleanupIntervalHours",
  "history.maxCount",
  "history.retention",
  "lan.add",
  "lan.allowSensitive",
  "lan.enable",
  "localData.cleanCache",
  "localData.dataDirectory",
  "localData.logDirectory",
  "organizing.autoFavorite",
  "organizing.automaticPinboards",
  "organizing.customGroups",
  "paste.autoPaste",
  "paste.fileMode",
  "paste.middleClick",
  "paste.plainDefault",
  "permissions.accessibility",
  "permissions.fullDiskAccess",
  "permissions.runAsAdministrator",
  "preview.delay",
  "preview.hover",
  "preview.space",
  "search.clearOnHide",
  "search.defaultFocus",
  "search.sort",
  "sensitive.collectSecrets",
  "sensitive.ignoreConcealed",
  "sensitive.redactSecrets",
  "shelfShortcuts.closePreviewFilterWindow",
  "shelfShortcuts.copySelected",
  "shelfShortcuts.createGroup",
  "shelfShortcuts.deleteSelected",
  "shelfShortcuts.editSelected",
  "shelfShortcuts.favoriteSelected",
  "shelfShortcuts.focusSearch",
  "shelfShortcuts.jumpToEdge",
  "shelfShortcuts.multiSelect",
  "shelfShortcuts.navigateCards",
  "shelfShortcuts.noteSelected",
  "shelfShortcuts.openMenu",
  "shelfShortcuts.openPreference",
  "shelfShortcuts.openSelected",
  "shelfShortcuts.pageCards",
  "shelfShortcuts.pasteAsMenu",
  "shelfShortcuts.pasteNth",
  "shelfShortcuts.pasteSelected",
  "shelfShortcuts.pasteSelectedPlain",
  "shelfShortcuts.pinSelected",
  "shelfShortcuts.pinWindow",
  "shelfShortcuts.previewSelected",
  "shelfShortcuts.selectAll",
  "shelfShortcuts.switchView",
  "shelfShortcuts.toggleOverview",
  "shelfShortcuts.toggleRange",
  "shelfShortcuts.turnCard",
  "shelfShortcuts.undoDelete",
  "shortcuts.openClipboard",
  "shortcuts.openPreference",
  "shortcuts.pasteStack",
  "shortcuts.pasteStackNext",
  "shortcuts.winV",
  "source.excludedApps",
  "tickets.address",
  "window.idleDestroySeconds",
  "window.lightweightMode",
  "window.scrollToTopOnOpen",
  "window.selectCategoryOnOpen",
  "window.selectGroupOnOpen",
  "window.selectRangeOnOpen",
];

/** The setting id Rust opens Preferences on, read from its source. */
function readRustAdminSettingId() {
  const path = fileURLToPath(
    new URL("../../../../src-tauri/src/update_notice/mod.rs", import.meta.url),
  );
  const match = readFileSync(path, "utf8").match(
    /const ADMIN_SETTING_ID: &str = "([^"]+)";/u,
  );

  return match?.[1];
}

describe("preferenceSchema", () => {
  it("lists the 10 tabs in order", () => {
    expect(
      preferenceTabs.map((tab) => {
        return tab.id;
      }),
    ).toEqual([
      "general",
      "shelf",
      "capture",
      "privacy",
      "history",
      "pinboards",
      "paste",
      "shortcuts",
      "devices",
      "data",
    ]);
  });

  it("keeps every setting id, each exactly once", () => {
    const ids = allPreferenceSettings.map(({ setting }) => {
      return setting.id;
    });

    expect(new Set(ids).size).toBe(ids.length);
    expect([...ids].sort()).toEqual([...SETTING_IDS].sort());
  });

  it("has the settings other windows and Rust open by id", () => {
    const rustId = readRustAdminSettingId();

    expect(rustId).toBe("permissions.runAsAdministrator");
    expect(requirePreferenceSetting(rustId ?? "").id).toBe(rustId);
    expect(requirePreferenceSetting("organizing.customGroups").id).toBe(
      "organizing.customGroups",
    );
    expect(requirePreferenceSetting("source.excludedApps").id).toBe(
      "source.excludedApps",
    );
  });

  it("keeps the section ids that code depends on", () => {
    for (const sectionId of [
      "permissions",
      "globalShortcuts",
      "lanSharing",
      "pairedDevices",
      "automaticPinboards",
    ]) {
      expect(findPreferenceSectionSettings(sectionId).length).toBeGreaterThan(
        0,
      );
    }
  });
});
