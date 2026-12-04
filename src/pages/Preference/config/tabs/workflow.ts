import { LANGUAGE_OPTIONS } from "@/constants/languages";
import {
  WINDOW_OPEN_CATEGORY_OPTIONS,
  WINDOW_OPEN_RANGE_OPTIONS,
} from "@/constants/windowOpenSelection";
import { isMac, isWin } from "@/utils/is";
import type { PreferenceTab } from "../../types/preferences";
import { isShelfLayout } from "./shared";

/** Preferences tab "workflow". */
export const workflowTab: PreferenceTab = {
  icon: "i-lucide:panel-top",
  id: "workflow",
  sections: [
    {
      id: "window",
      settings: [
        {
          control: {
            options: [
              { value: "bottom" },
              { value: "followCursor" },
              { value: "center" },
              { value: "remember" },
            ],
            type: "segmented",
          },
          id: "window.position",
          keywords: ["window", "position", "cursor"],
          path: ["clipboard", "window", "position"],
          value: (settings) => {
            return settings.clipboard.window.position;
          },
        },
        {
          control: { type: "switch" },
          id: "window.scrollToTopOnOpen",
          keywords: ["window", "scroll", "top", "open"],
          path: ["clipboard", "window", "scrollToTopOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.scrollToTopOnOpen;
          },
        },
        {
          control: { options: WINDOW_OPEN_RANGE_OPTIONS, type: "select" },
          id: "window.selectRangeOnOpen",
          keywords: ["window", "range", "all", "favorite", "open"],
          path: ["clipboard", "window", "selectRangeOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.selectRangeOnOpen;
          },
        },
        {
          control: { options: WINDOW_OPEN_CATEGORY_OPTIONS, type: "select" },
          id: "window.selectCategoryOnOpen",
          keywords: ["window", "category", "kind", "all", "open"],
          path: ["clipboard", "window", "selectCategoryOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.selectCategoryOnOpen;
          },
        },
        {
          control: { type: "clipboardGroupSelect" },
          id: "window.selectGroupOnOpen",
          keywords: ["window", "group", "folder", "all", "open"],
          path: ["clipboard", "window", "selectGroupOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.selectGroupOnOpen;
          },
        },
      ],
    },
    {
      id: "preview",
      settings: [
        {
          control: { type: "switch" },
          id: "preview.hover",
          keywords: ["preview", "hover"],
          path: ["clipboard", "preview", "hoverEnabled"],
          value: (settings) => {
            return settings.clipboard.preview.hoverEnabled;
          },
        },
        {
          control: {
            options: [
              { value: "ms300" },
              { value: "ms500" },
              { value: "ms1000" },
            ],
            type: "segmented",
          },
          disabledWhen: (settings) => {
            return !settings.clipboard.preview.hoverEnabled;
          },
          id: "preview.delay",
          keywords: ["preview", "delay", "hover"],
          parentId: "preview.hover",
          path: ["clipboard", "preview", "hoverDelayMs"],
          value: (settings) => {
            return settings.clipboard.preview.hoverDelayMs;
          },
        },
        {
          control: { type: "switch" },
          id: "preview.space",
          keywords: ["space", "preview", "keyboard"],
          path: ["clipboard", "preview", "spaceEnabled"],
          value: (settings) => {
            return settings.clipboard.preview.spaceEnabled;
          },
        },
      ],
    },
    {
      id: "appearance",
      settings: [
        {
          control: {
            options: [{ value: "auto" }, { value: "light" }, { value: "dark" }],
            type: "segmented",
          },
          id: "appearance.theme",
          keywords: ["theme", "dark", "light"],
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
          keywords: ["language", "locale", "english"],
          path: ["appearance", "language"],
          value: (settings) => {
            return settings.appearance.language;
          },
        },
        {
          control: { max: 5, min: 1, suffixKey: "lines", type: "number" },
          disabledWhen: isShelfLayout,
          id: "appearance.textMaxLines",
          keywords: ["density", "text", "line", "compact"],
          path: ["clipboard", "display", "textMaxLines"],
          value: (settings) => {
            return settings.clipboard.display.textMaxLines;
          },
        },
        {
          control: { max: 100, min: 20, suffixKey: "px", type: "number" },
          disabledWhen: isShelfLayout,
          id: "appearance.imageMaxHeight",
          keywords: ["density", "image", "height", "thumbnail"],
          path: ["clipboard", "display", "imageMaxHeight"],
          value: (settings) => {
            return settings.clipboard.display.imageMaxHeight;
          },
        },
        {
          control: { max: 5, min: 1, suffixKey: "files", type: "number" },
          id: "appearance.fileMaxCount",
          keywords: ["density", "file", "count", "array"],
          path: ["clipboard", "display", "fileMaxCount"],
          value: (settings) => {
            return settings.clipboard.display.fileMaxCount;
          },
        },
        {
          control: { type: "switch" },
          disabledWhen: isShelfLayout,
          id: "appearance.showOriginalPreview",
          keywords: ["note", "hover", "original", "preview"],
          path: ["clipboard", "content", "showOriginalPreview"],
          value: (settings) => {
            return settings.clipboard.content.showOriginalPreview;
          },
        },
      ],
    },
    {
      id: "control",
      settings: [
        {
          control: { type: "switch" },
          id: "control.autoStart",
          keywords: ["startup", "login", "autostart"],
          path: ["general", "autoStart"],
          value: (settings) => {
            return settings.general.autoStart;
          },
        },
        {
          control: { type: "switch" },
          id: "window.lightweightMode",
          keywords: ["system", "performance", "memory", "idle"],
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
          keywords: ["system", "idle", "destroy", "seconds"],
          parentId: "window.lightweightMode",
          path: ["clipboard", "window", "idleDestroySeconds"],
          value: (settings) => {
            return settings.clipboard.window.idleDestroySeconds;
          },
        },
        {
          control: { type: "switch" },
          id: "control.trayIcon",
          keywords: ["tray", "menu bar", "system"],
          path: ["general", "trayIcon"],
          value: (settings) => {
            return settings.general.trayIcon;
          },
        },
        {
          control: { type: "switch" },
          id: "control.dockIcon",
          keywords: ["dock", "taskbar", "icon"],
          path: ["general", "dockIcon"],
          value: (settings) => {
            return settings.general.dockIcon;
          },
        },
        {
          control: { type: "switch" },
          id: "control.checkUpdates",
          keywords: ["update", "version", "release", "github", "network"],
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
          keywords: ["update", "version", "release", "github", "check"],
          parentId: "control.checkUpdates",
        },
        {
          control: { type: "action" },
          id: "control.reopenOnboarding",
          keywords: ["onboarding", "guide", "welcome", "help"],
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
                      ],
                    },
                    {
                      control: {
                        kind: "fullDiskAccess",
                        type: "permission",
                      } as const,
                      id: "permissions.fullDiskAccess",
                      keywords: ["full disk", "permission", "privacy", "macos"],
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
                      ],
                    },
                  ]
                : []),
            ],
          },
        ]
      : []),
  ],
};
