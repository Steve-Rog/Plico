import {
  WINDOW_OPEN_CATEGORY_OPTIONS,
  WINDOW_OPEN_RANGE_OPTIONS,
} from "@/constants/windowOpenSelection";
import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const {
  actions: ACTIONS,
  history: HISTORY,
  interface: INTERFACE,
} = FORMER_PAGE_KEYWORDS;

const CLIPBOARD_SORT_OPTIONS = [
  { value: "createdAtDesc" },
  { value: "updatedAtDesc" },
  { value: "useCountDesc" },
];

/** Preferences tab "shelf": what the clipboard bar shows when it opens and how it lists items. */
export const shelfTab: PreferenceTab = {
  id: "shelf",
  sections: [
    {
      id: "window",
      settings: [
        {
          control: { type: "switch" },
          id: "window.scrollToTopOnOpen",
          keywords: ["window", "scroll", "top", "open", ...INTERFACE],
          path: ["clipboard", "window", "scrollToTopOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.scrollToTopOnOpen;
          },
        },
        {
          control: { options: WINDOW_OPEN_RANGE_OPTIONS, type: "select" },
          id: "window.selectRangeOnOpen",
          keywords: [
            "window",
            "range",
            "all",
            "favorite",
            "open",
            ...INTERFACE,
          ],
          path: ["clipboard", "window", "selectRangeOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.selectRangeOnOpen;
          },
        },
        {
          control: { options: WINDOW_OPEN_CATEGORY_OPTIONS, type: "select" },
          id: "window.selectCategoryOnOpen",
          keywords: ["window", "category", "kind", "all", "open", ...INTERFACE],
          path: ["clipboard", "window", "selectCategoryOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.selectCategoryOnOpen;
          },
        },
        {
          control: { type: "clipboardGroupSelect" },
          id: "window.selectGroupOnOpen",
          keywords: ["window", "group", "folder", "all", "open", ...INTERFACE],
          path: ["clipboard", "window", "selectGroupOnOpen"],
          value: (settings) => {
            return settings.clipboard.window.selectGroupOnOpen;
          },
        },
      ],
    },
    {
      id: "search",
      settings: [
        {
          control: { type: "switch" },
          id: "search.defaultFocus",
          keywords: ["search", "focus", "open", ...HISTORY],
          path: ["clipboard", "search", "defaultFocus"],
          value: (settings) => {
            return settings.clipboard.search.defaultFocus;
          },
        },
        {
          control: { type: "switch" },
          id: "search.clearOnHide",
          keywords: ["search", "clear", "hide", ...HISTORY],
          path: ["clipboard", "search", "clearOnHide"],
          value: (settings) => {
            return settings.clipboard.search.clearOnHide;
          },
        },
      ],
    },
    {
      id: "list",
      settings: [
        {
          control: { options: CLIPBOARD_SORT_OPTIONS, type: "select" },
          id: "search.sort",
          keywords: [
            "sort",
            "frequency",
            "usage",
            "created",
            "updated",
            ...HISTORY,
          ],
          path: ["clipboard", "content", "sort"],
          value: (settings) => {
            return settings.clipboard.content.sort;
          },
        },
        {
          control: { type: "switch" },
          id: "copy.updateOnReuse",
          keywords: ["copy", "paste", "reuse", "sort", "frequency", ...ACTIONS],
          path: ["clipboard", "content", "updateOnReuse"],
          value: (settings) => {
            return settings.clipboard.content.updateOnReuse;
          },
        },
        {
          control: { max: 5, min: 1, suffixKey: "files", type: "number" },
          id: "appearance.fileMaxCount",
          keywords: ["density", "file", "count", "array", ...INTERFACE],
          path: ["clipboard", "display", "fileMaxCount"],
          value: (settings) => {
            return settings.clipboard.display.fileMaxCount;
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
          keywords: ["preview", "hover", ...INTERFACE],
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
          keywords: ["preview", "delay", "hover", ...INTERFACE],
          parentId: "preview.hover",
          path: ["clipboard", "preview", "hoverDelayMs"],
          value: (settings) => {
            return settings.clipboard.preview.hoverDelayMs;
          },
        },
        {
          control: { type: "switch" },
          id: "preview.space",
          keywords: ["space", "preview", "keyboard", ...INTERFACE],
          path: ["clipboard", "preview", "spaceEnabled"],
          value: (settings) => {
            return settings.clipboard.preview.spaceEnabled;
          },
        },
      ],
    },
  ],
};
