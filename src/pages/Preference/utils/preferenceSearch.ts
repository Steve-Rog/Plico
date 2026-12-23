import { allPreferenceSettings } from "../config/preferenceSchema";
import type { PreferenceSetting } from "../types/preferences";
import {
  translatePreferenceOption,
  translatePreferenceSection,
  translatePreferenceSetting,
  translatePreferenceTab,
} from "./preferenceI18n";

export type PreferenceSearchResult = (typeof allPreferenceSettings)[number];
export type PreferenceSearchTranslator = Parameters<
  typeof translatePreferenceTab
>[0];

/**
 * Light local search over the full settings schema; returns at most 8 results to jump to.
 */
export function searchPreferenceSettings(
  query: string,
  t: PreferenceSearchTranslator,
): PreferenceSearchResult[] {
  const normalized = query.trim().toLowerCase();
  if (!normalized) return [];

  return allPreferenceSettings
    .filter(({ section, setting, tab }) => {
      // Its row is another setting's, which is found with the same words.
      if (setting.mergedInto) return false;

      const haystack = [
        translatePreferenceTab(t, tab),
        translatePreferenceSection(t, section, "title"),
        translatePreferenceSetting(t, setting, "title"),
        translatePreferenceSetting(t, setting, "description"),
        // Option labels are translated, so "scuro" finds Tema and "clic" the mouse buttons.
        ...settingOptionLabels(t, setting),
        ...(setting.keywords ?? []),
      ]
        .join(" ")
        .toLowerCase();

      return haystack.includes(normalized);
    })
    .slice(0, 8);
}

/**
 * The translated labels of a choice setting's options; empty for other controls.
 */
function settingOptionLabels(
  t: PreferenceSearchTranslator,
  setting: PreferenceSetting,
) {
  const { control } = setting;
  if (!("options" in control)) return [];

  return control.options.map((option) => {
    return String(translatePreferenceOption(t, setting, option).label);
  });
}
