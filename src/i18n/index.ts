import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import clipboardEnUS from "@/locales/en-US/clipboard.json";
import commandsEnUS from "@/locales/en-US/commands.json";
import commonEnUS from "@/locales/en-US/common.json";
import onboardingEnUS from "@/locales/en-US/onboarding.json";
import preferencesEnUS from "@/locales/en-US/preferences.json";
import previewEnUS from "@/locales/en-US/preview.json";
import updateEnUS from "@/locales/en-US/update.json";
import clipboardItIT from "@/locales/it-IT/clipboard.json";
import commandsItIT from "@/locales/it-IT/commands.json";
import commonItIT from "@/locales/it-IT/common.json";
import onboardingItIT from "@/locales/it-IT/onboarding.json";
import preferencesItIT from "@/locales/it-IT/preferences.json";
import previewItIT from "@/locales/it-IT/preview.json";
import updateItIT from "@/locales/it-IT/update.json";
import clipboardZhCN from "@/locales/zh-CN/clipboard.json";
import commandsZhCN from "@/locales/zh-CN/commands.json";
import commonZhCN from "@/locales/zh-CN/common.json";
import onboardingZhCN from "@/locales/zh-CN/onboarding.json";
import preferencesZhCN from "@/locales/zh-CN/preferences.json";
import previewZhCN from "@/locales/zh-CN/preview.json";
import updateZhCN from "@/locales/zh-CN/update.json";
import type { Language } from "@/types/settings";

export const DEFAULT_LANGUAGE: Language = "it-IT";
export const I18N_NAMESPACES = [
  "common",
  "commands",
  "clipboard",
  "onboarding",
  "preferences",
  "preview",
  "update",
] as const;

/**
 * react-i18next setup; resources come from JSON, keys are stable semantic paths.
 */
void i18n.use(initReactI18next).init({
  defaultNS: "common",
  fallbackLng: DEFAULT_LANGUAGE,
  interpolation: {
    escapeValue: false,
  },
  lng: DEFAULT_LANGUAGE,
  ns: I18N_NAMESPACES,
  resources: {
    "en-US": {
      clipboard: clipboardEnUS,
      commands: commandsEnUS,
      common: commonEnUS,
      onboarding: onboardingEnUS,
      preferences: preferencesEnUS,
      preview: previewEnUS,
      update: updateEnUS,
    },
    "it-IT": {
      clipboard: clipboardItIT,
      commands: commandsItIT,
      common: commonItIT,
      onboarding: onboardingItIT,
      preferences: preferencesItIT,
      preview: previewItIT,
      update: updateItIT,
    },
    "zh-CN": {
      clipboard: clipboardZhCN,
      commands: commandsZhCN,
      common: commonZhCN,
      onboarding: onboardingZhCN,
      preferences: preferencesZhCN,
      preview: previewZhCN,
      update: updateZhCN,
    },
  },
});

export default i18n;
