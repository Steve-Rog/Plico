import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const CAPTURE = FORMER_PAGE_KEYWORDS.capture;

/** Preferences tab "privacy": sensitive content and the apps never recorded. */
export const privacyTab: PreferenceTab = {
  id: "privacy",
  sections: [
    {
      id: "sensitive",
      settings: [
        {
          control: { type: "switch" },
          id: "sensitive.ignoreConcealed",
          keywords: [
            "password",
            "manager",
            "keepass",
            "1password",
            "bitwarden",
            "privacy",
            ...CAPTURE,
          ],
          path: ["clipboard", "sensitive", "ignoreConcealed"],
          value: (settings) => {
            return settings.clipboard.sensitive.ignoreConcealed;
          },
        },
        {
          control: { type: "switch" },
          id: "sensitive.collectSecrets",
          keywords: ["token", "key", "secret", "code", ...CAPTURE],
          path: ["clipboard", "sensitive", "collectSecrets"],
          value: (settings) => {
            return settings.clipboard.sensitive.collectSecrets;
          },
        },
        {
          control: { type: "switch" },
          id: "sensitive.redactSecrets",
          keywords: ["token", "key", "secret", "redact", "mask", ...CAPTURE],
          path: ["clipboard", "sensitive", "redactSecrets"],
          value: (settings) => {
            return settings.clipboard.sensitive.redactSecrets;
          },
        },
      ],
    },
    {
      id: "source",
      settings: [
        {
          control: { type: "appExclusion" },
          id: "source.excludedApps",
          keywords: ["exclude", "ignore", "app", "source", ...CAPTURE],
          path: ["clipboard", "filters", "excludedAppIds"],
          value: (settings) => {
            return settings.clipboard.filters.excludedAppIds;
          },
        },
      ],
    },
  ],
};
