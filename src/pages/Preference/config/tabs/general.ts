import { LANGUAGE_OPTIONS } from "@/constants/languages";
import { isMac, isWin } from "@/utils/is";
import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const INTERFACE = FORMER_PAGE_KEYWORDS.interface;

/** Preferences tab "general": startup, look, updates, permissions, performance, about. */
export const generalTab: PreferenceTab = {
  id: "general",
  sections: [
    {
      id: "startup",
      settings: [
        {
          control: { type: "switch" },
          id: "control.autoStart",
          keywords: ["startup", "login", "autostart", ...INTERFACE],
          path: ["general", "autoStart"],
          value: (settings) => {
            return settings.general.autoStart;
          },
        },
        {
          control: { type: "switch" },
          id: "control.trayIcon",
          keywords: ["tray", "menu bar", "system", ...INTERFACE],
          path: ["general", "trayIcon"],
          value: (settings) => {
            return settings.general.trayIcon;
          },
        },
        {
          control: { type: "switch" },
          id: "control.dockIcon",
          keywords: ["dock", "taskbar", "icon", ...INTERFACE],
          path: ["general", "dockIcon"],
          value: (settings) => {
            return settings.general.dockIcon;
          },
        },
      ],
    },
    {
      id: "appearance",
      settings: [
        {
          control: {
            options: [{ value: "light" }, { value: "dark" }, { value: "auto" }],
            type: "theme",
          },
          id: "appearance.theme",
          keywords: ["theme", "dark", "light", ...INTERFACE],
          path: ["appearance", "theme"],
          value: (settings) => {
            return settings.appearance.theme;
          },
        },
        {
          control: {
            options: LANGUAGE_OPTIONS,
            type: "segmented",
          },
          id: "appearance.language",
          keywords: ["language", "locale", "english", ...INTERFACE],
          path: ["appearance", "language"],
          value: (settings) => {
            return settings.appearance.language;
          },
        },
      ],
    },
    {
      id: "updates",
      settings: [
        {
          control: { type: "switch" },
          id: "control.checkUpdates",
          keywords: [
            "update",
            "version",
            "release",
            "github",
            "network",
            ...INTERFACE,
          ],
          path: ["general", "checkUpdates"],
          value: (settings) => {
            return settings.general.checkUpdates;
          },
        },
        {
          control: { type: "action" },
          disabledWhen: (settings) => {
            return !settings.general.checkUpdates;
          },
          id: "control.checkNow",
          keywords: [
            "update",
            "version",
            "release",
            "github",
            "check",
            ...INTERFACE,
          ],
          parentId: "control.checkUpdates",
        },
      ],
    },
    ...(isMac || isWin
      ? [
          {
            id: "permissions",
            settings: [
              ...(isMac
                ? [
                    {
                      control: {
                        kind: "accessibility",
                        type: "permission",
                      } as const,
                      id: "permissions.accessibility",
                      keywords: [
                        "accessibility",
                        "permission",
                        "paste",
                        "macos",
                        ...INTERFACE,
                      ],
                    },
                    {
                      control: {
                        kind: "fullDiskAccess",
                        type: "permission",
                      } as const,
                      id: "permissions.fullDiskAccess",
                      keywords: [
                        "full disk",
                        "permission",
                        "privacy",
                        "macos",
                        ...INTERFACE,
                      ],
                    },
                  ]
                : []),
              ...(isWin
                ? [
                    {
                      control: {
                        kind: "runAsAdministrator",
                        type: "permission",
                      } as const,
                      id: "permissions.runAsAdministrator",
                      keywords: [
                        "administrator",
                        "admin",
                        "permission",
                        "windows",
                        "uac",
                        ...INTERFACE,
                      ],
                    },
                  ]
                : []),
            ],
          },
        ]
      : []),
    {
      id: "about",
      settings: [
        {
          control: { type: "action" },
          id: "about.github",
          keywords: ["github", "source", "repository", "info", "about"],
        },
        {
          control: { type: "action" },
          id: "about.website",
          keywords: ["website", "site", "web", "sito", "info", "about"],
        },
        {
          control: { type: "action" },
          id: "control.reopenOnboarding",
          keywords: ["onboarding", "guide", "welcome", "help", ...INTERFACE],
        },
      ],
    },
    {
      advanced: true,
      id: "performance",
      settings: [
        {
          control: { type: "switch" },
          id: "window.lightweightMode",
          keywords: [
            "system",
            "performance",
            "prestazioni",
            "性能",
            "memory",
            "idle",
            ...INTERFACE,
          ],
          path: ["clipboard", "window", "lightweightMode"],
          value: (settings) => {
            return settings.clipboard.window.lightweightMode;
          },
        },
        {
          control: {
            max: 86400,
            min: 5,
            suffixKey: "seconds",
            type: "number",
          },
          disabledWhen: (settings) => {
            return !settings.clipboard.window.lightweightMode;
          },
          id: "window.idleDestroySeconds",
          keywords: ["system", "idle", "destroy", "seconds", ...INTERFACE],
          parentId: "window.lightweightMode",
          path: ["clipboard", "window", "idleDestroySeconds"],
          value: (settings) => {
            return settings.clipboard.window.idleDestroySeconds;
          },
        },
      ],
    },
  ],
};
