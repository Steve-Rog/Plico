import { AUTOMATIC_PINBOARDS_SETTING_ID } from "../../constants";
import type { PreferenceTab } from "../../types/preferences";

const CLIPBOARD_SORT_OPTIONS = [
  { value: "createdAtDesc" },
  { value: "updatedAtDesc" },
  { value: "useCountDesc" },
];

/** Preferences tab "organize". */
export const organizeTab: PreferenceTab = {
  icon: "i-lucide:history",
  id: "organize",
  sections: [
    {
      id: "history",
      settings: [
        {
          control: { type: "retention" },
          id: "history.retention",
          keywords: ["retention", "cleanup", "history"],
          path: ["clipboard", "history", "retention"],
          value: (settings) => {
            return settings.clipboard.history.retention;
          },
        },
        {
          control: { min: 0, suffixKey: "items", type: "number" },
          id: "history.maxCount",
          keywords: ["max", "count", "limit"],
          path: ["clipboard", "history", "maxCount"],
          value: (settings) => {
            return settings.clipboard.history.maxCount;
          },
        },
        {
          control: { min: 0, suffixKey: "hours", type: "number" },
          id: "history.cleanupIntervalHours",
          keywords: ["cleanup", "interval", "schedule"],
          path: ["clipboard", "history", "cleanupIntervalHours"],
          value: (settings) => {
            return settings.clipboard.history.cleanupIntervalHours;
          },
        },
      ],
    },
    {
      id: "organizing",
      settings: [
        {
          control: { type: "switch" },
          id: "organizing.autoFavorite",
          keywords: ["note", "favorite", "auto"],
          path: ["clipboard", "content", "autoFavorite"],
          value: (settings) => {
            return settings.clipboard.content.autoFavorite;
          },
        },
      ],
    },
    {
      id: "groups",
      settings: [
        {
          control: { type: "action" },
          id: "organizing.customGroups",
          keywords: ["group", "folder", "organize"],
        },
      ],
    },
    {
      id: "automaticPinboards",
      settings: [
        {
          control: { type: "action" },
          id: AUTOMATIC_PINBOARDS_SETTING_ID,
          keywords: [
            "automatic",
            "pinboard",
            "folder",
            "group",
            "rule",
            "source",
            "app",
          ],
        },
      ],
    },
    {
      id: "search",
      settings: [
        {
          control: { type: "switch" },
          id: "search.defaultFocus",
          keywords: ["search", "focus", "open"],
          path: ["clipboard", "search", "defaultFocus"],
          value: (settings) => {
            return settings.clipboard.search.defaultFocus;
          },
        },
        {
          control: { type: "switch" },
          id: "search.clearOnHide",
          keywords: ["search", "clear", "hide"],
          path: ["clipboard", "search", "clearOnHide"],
          value: (settings) => {
            return settings.clipboard.search.clearOnHide;
          },
        },
        {
          control: { options: CLIPBOARD_SORT_OPTIONS, type: "select" },
          id: "search.sort",
          keywords: ["sort", "frequency", "usage", "created", "updated"],
          path: ["clipboard", "content", "sort"],
          value: (settings) => {
            return settings.clipboard.content.sort;
          },
        },
      ],
    },
  ],
};
