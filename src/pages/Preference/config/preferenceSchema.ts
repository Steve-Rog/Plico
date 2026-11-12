import { isDev } from "@/utils/is";
import type { PreferenceSetting, PreferenceTab } from "../types/preferences";
import { aboutTab } from "./tabs/about";
import { dataTab } from "./tabs/data";
import { organizeTab } from "./tabs/organize";
import { recordTab } from "./tabs/record";
import { reuseTab } from "./tabs/reuse";
import { shortcutsTab } from "./tabs/shortcuts";
import { workflowTab } from "./tabs/workflow";

/** The Preferences tabs in sidebar order; each tab lives in `./tabs/`. */
const PREFERENCE_TABS: PreferenceTab[] = [
  recordTab,
  organizeTab,
  reuseTab,
  workflowTab,
  shortcutsTab,
  dataTab,
  aboutTab,
];

/**
 * Hidden for now: Plico has no update channel yet (the inherited updater points to an expired
 * upstream domain) and its repository is private, so the GitHub link would show a 404. The window
 * lifecycle table is a developer tool, shown in dev builds only.
 */
const HIDDEN_SECTIONS = new Set(["updates"]);
const HIDDEN_SETTINGS = new Set([
  "about.checkUpdates",
  "about.github",
  ...(isDev ? [] : ["diagnostics.windowLifecycle"]),
]);

/** Sections and tabs left with no setting are dropped too (the About tab, for now). */
export const preferenceTabs: PreferenceTab[] = PREFERENCE_TABS.map((tab) => {
  const sections = tab.sections
    .filter((section) => {
      return !HIDDEN_SECTIONS.has(section.id);
    })
    .map((section) => {
      const settings = section.settings.filter((setting) => {
        return !HIDDEN_SETTINGS.has(setting.id);
      });

      return { ...section, settings };
    })
    .filter((section) => {
      return section.settings.length > 0;
    });

  return { ...tab, sections };
}).filter((tab) => {
  return tab.sections.length > 0;
});

/**
 * Finds a preference setting by its stable id, so other windows can reuse the schema.
 */
export function findPreferenceSetting(
  settingId: string,
): PreferenceSetting | null {
  for (const tab of preferenceTabs) {
    for (const section of tab.sections) {
      const setting = section.settings.find((item) => {
        return item.id === settingId;
      });

      if (setting) return setting;
    }
  }

  return null;
}

/**
 * The settings of a section by its stable id; platform conditions are handled by the schema.
 */
export function findPreferenceSectionSettings(
  sectionId: string,
): PreferenceSetting[] {
  for (const tab of preferenceTabs) {
    const section = tab.sections.find((item) => {
      return item.id === sectionId;
    });

    if (section) return section.settings;
  }

  return [];
}

/**
 * A missing required setting is a schema mistake; callers need no silent fallback.
 */
export function requirePreferenceSetting(settingId: string): PreferenceSetting {
  const setting = findPreferenceSetting(settingId);
  if (!setting) {
    throw new Error(`Preference setting not found: ${settingId}`);
  }

  return setting;
}

export const allPreferenceSettings = preferenceTabs.flatMap((tab) => {
  return tab.sections.flatMap((section) => {
    return section.settings.map((setting) => {
      return { section, setting, tab };
    });
  });
});
