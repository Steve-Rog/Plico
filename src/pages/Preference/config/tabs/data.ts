import type { PreferenceTab } from "../../types/preferences";

/** Preferences tab "data". */
export const dataTab: PreferenceTab = {
  icon: "i-lucide:database",
  id: "data",
  sections: [
    {
      id: "localData",
      settings: [
        {
          control: { type: "action" },
          id: "localData.dataDirectory",
          keywords: ["database", "sqlite", "local", "cache", "image", "icon"],
        },
        {
          control: { type: "action" },
          id: "localData.logDirectory",
          keywords: ["log", "diagnostic"],
        },
        {
          control: { type: "action" },
          id: "localData.cleanCache",
          keywords: ["cache", "clean", "storage"],
        },
      ],
    },
    {
      id: "backup",
      settings: [
        {
          control: { type: "action" },
          id: "backup.exportHistory",
          keywords: ["export", "backup", "history"],
        },
        {
          control: { type: "action" },
          id: "backup.importHistory",
          keywords: ["import", "backup", "history"],
        },
      ],
    },
    {
      id: "diagnostics",
      settings: [
        {
          control: { type: "action" },
          id: "diagnostics.windowLifecycle",
          keywords: ["window", "lifecycle", "debug", "phase"],
        },
        {
          control: { danger: true, type: "action" },
          id: "diagnostics.resetPreferences",
          keywords: ["reset", "preferences"],
        },
      ],
    },
  ],
};
